use std::collections::BTreeMap;

use super::*;
use crate::block::BlockId;
use crate::headless::{OwnedChunk, populate};
use crate::pipeline::Pipeline;
use crate::pos::ChunkPos;
use crate::testing::{Toadstool, assert_order_independent};
use crate::tree::Spot;

const AIR: BlockId = BlockId(0);
const STONE: BlockId = BlockId(1);
const STEM: BlockId = BlockId(2);
const CAP: BlockId = BlockId(3);
const MIN_Y: i32 = 0;
const HEIGHT: u32 = 160;
/// Chunks of the test world: `-WORLD..=WORLD` on both axes; the inner ones are populated.
const WORLD: i32 = 3;

/// Ground sloping up to the east and south, so the stems' feet differ column by column.
#[derive(Debug)]
struct Slope;

impl Slope {
    fn height(x: i32, z: i32) -> f32 {
        let at = |v: i32| f32::from(i16::try_from(v).unwrap_or(0));
        60.0 + 0.25 * at(x) + 0.125 * at(z)
    }
}

impl WorldModel for Slope {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for (o, &[x, z]) in out.iter_mut().zip(positions) {
            o.height = Self::height(x, z);
            o.water_level = 63.0;
        }
    }
}

fn spots() -> Kinds {
    let mut kinds = Kinds::default();
    kinds.add(AIR, Spot::Air, 0);
    kinds.add(STONE, Spot::Rock, 0);
    kinds.add(STEM, Spot::Log, 0);
    kinds.add(CAP, Spot::Log, 0);
    kinds
}

fn objects() -> Objects {
    let toadstools = Toadstool {
        at: vec![[4, -3], [30, 20]],
        radius: 14,
        stem: STEM,
        cap: CAP,
    };
    Objects::new(vec![Box::new(toadstools)], spots(), Arc::new(Slope))
}

/// The terrain before populating: stone up to the slope.
fn terrain(x: i32, y: i32, z: i32) -> u32 {
    if f32::from(i16::try_from(y).unwrap_or(0)) < Slope::height(x, z) {
        STONE.0
    } else {
        AIR.0
    }
}

fn chunk(pos: ChunkPos) -> OwnedChunk {
    let mut c = OwnedChunk::new(pos, MIN_Y, HEIGHT, AIR.0, 0);
    for (i, b) in c.blocks.iter_mut().enumerate() {
        let i = i32::try_from(i).unwrap_or(0);
        *b = terrain(
            pos.x * 16 + i % 16,
            MIN_Y + i / 256,
            pos.z * 16 + i / 16 % 16,
        );
    }
    c
}

fn world(around: ChunkPos, r: i32) -> BTreeMap<ChunkPos, OwnedChunk> {
    let range = |c: i32| c - r..=c + r;
    range(around.z)
        .flat_map(|z| range(around.x).map(move |x| ChunkPos { x, z }))
        .map(|p| (p, chunk(p)))
        .collect()
}

fn inner() -> Vec<ChunkPos> {
    let r = WORLD - 1;
    (-r..=r)
        .flat_map(|z| (-r..=r).map(move |x| ChunkPos { x, z }))
        .collect()
}

/// Every object drawn at once on one canvas over the whole world, unclipped: the blocks of
/// each chunk, cut out of it.
fn drawn_at_once() -> BTreeMap<ChunkPos, Vec<u32>> {
    let w = 16 * (2 * WORLD + 1);
    let (wu, h) = (usize::try_from(w).unwrap_or(0), HEIGHT as usize);
    let mut blocks = vec![0; wu * wu * h];
    let x0 = -16 * WORLD;
    for (i, b) in blocks.iter_mut().enumerate() {
        let i = i32::try_from(i).unwrap_or(0);
        *b = terrain(x0 + i % w, MIN_Y + i / (w * w), x0 + i / w % w);
    }
    let (mut biomes, mut marks) = (vec![0; wu * wu * h / 64], Vec::new());
    let mut area = ChunkData {
        pos: ChunkPos { x: 0, z: 0 },
        radius: WORLD.unsigned_abs(),
        min_y: MIN_Y,
        height: HEIGHT,
        blocks: &mut blocks,
        biomes: &mut biomes,
        marks: &mut marks,
        structures: &[],
    };
    let spots = spots();
    objects().draw(&mut Canvas::new(&mut area, &spots));
    inner()
        .into_iter()
        .map(|p| {
            let mut out = Vec::with_capacity(256 * h);
            for y in 0..h {
                for z in 0..16 {
                    let row = (y * wu + usize::try_from((p.z + WORLD) * 16).unwrap_or(0) + z) * wu;
                    let from = row + usize::try_from((p.x + WORLD) * 16).unwrap_or(0);
                    out.extend_from_slice(&blocks[from..from + 16]);
                }
            }
            (p, out)
        })
        .collect()
}

fn pipeline() -> Pipeline {
    let mut pipeline = Pipeline::default();
    pipeline.add_hook(Box::new(objects()));
    pipeline
}

#[test]
fn objects_meet_without_seams_in_any_chunk_order() {
    let expected = drawn_at_once();
    let reaching = expected
        .values()
        .filter(|b| b.iter().any(|&b| b == STEM.0 || b == CAP.0))
        .count();
    assert!(reaching >= 9, "the toadstools reach only {reaching} chunks");

    let pipeline = pipeline();
    let mut forward = inner();
    let mut orders = vec![forward.clone()];
    forward.reverse();
    orders.push(forward);
    for order in orders {
        let mut chunks = world(ChunkPos { x: 0, z: 0 }, WORLD);
        for &pos in &order {
            populate(&pipeline, &mut chunks, pos, &[]);
        }
        for (pos, blocks) in &expected {
            assert!(
                chunks.get(pos).is_some_and(|c| &c.blocks == blocks),
                "chunk {pos:?} differs from the objects drawn at once"
            );
        }
    }

    // Each chunk alone, with only its neighbours' terrain, on four threads.
    let alone = |pos: ChunkPos| {
        let mut chunks = world(pos, 1);
        populate(&pipeline, &mut chunks, pos, &[]);
        chunks.remove(&pos).map(|c| c.blocks)
    };
    assert_order_independent(&inner(), alone);
    for (pos, blocks) in &expected {
        assert_eq!(alone(*pos).as_ref(), Some(blocks), "chunk {pos:?} alone");
    }
}

#[test]
fn chunks_no_object_reaches_stay() {
    let pipeline = pipeline();
    let far = ChunkPos { x: 40, z: -40 };
    let mut chunks = world(far, 1);
    let before = chunks.get(&far).map(|c| c.blocks.clone());
    populate(&pipeline, &mut chunks, far, &[]);
    assert_eq!(chunks.get(&far).map(|c| c.blocks.clone()), before);
}

#[test]
fn extents_meet_areas() {
    let e = Extent {
        min: [-4, 0, 10],
        max: [20, 9, 12],
    };
    assert_eq!(e.columns(), [-4, 10, 20, 12]);
    assert!(e.overlaps([20, 12, 30, 30]));
    assert!(!e.overlaps([21, 0, 30, 30]));
    assert_eq!(e.within([0, 0, 15, 15]), Some([0, 10, 15, 12]));
    assert_eq!(e.within([0, 13, 15, 28]), None);
}
