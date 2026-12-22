use std::collections::BTreeMap;

use soulgen_core::cave::{CaveLayer, CaveTier, Cavern, Character};
use soulgen_core::field::{ColumnSample, FieldSet, WorldModel};
use soulgen_core::headless::{Names, OwnedChunk};
use soulgen_core::pos::ChunkPos;

use super::*;

/// Chunks along each side of the test world.
const SIZE: i32 = 22;
const MIN_Y: i32 = -64;
const HEIGHT: u32 = 176;
/// The middle of the test world.
const CENTRE: i32 = SIZE * 8;

/// Flat dry ground at Y 100 over a sea at 63.
#[derive(Debug)]
struct Flat;

impl WorldModel for Flat {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for o in out.iter_mut().take(positions.len()) {
            *o = ColumnSample {
                height: 100.5,
                water_level: 0.0,
                ..ColumnSample::default()
            };
        }
    }
}

/// The first cavern of kind `name` with room at `(x, y, z)`.
fn sited(name: &str, [x, y, z]: [i32; 3], size: i32) -> Sited {
    let kind = CavePlan::kind_index(name).unwrap();
    (0..40)
        .find_map(|k| {
            let cavern = Cavern {
                kind,
                tier: CaveTier::Highlight,
                x,
                y,
                z,
                size,
                radius: size / 2,
                half_height: 10,
                angle: 0.3,
                layer: CaveLayer::Upper,
                character: Character::Drowned,
                seed: 0x5eed_0c10 + k,
            };
            let shape = CavePlan::kind(kind).unwrap().build(&cavern, &Flat)?;
            Some(Sited { cavern, shape })
        })
        .unwrap()
}

fn block_index(x: i32, y: i32, z: i32) -> usize {
    usize::try_from(((y - MIN_Y) * 16 + z) * 16 + x).unwrap()
}

/// Stone with the air of `caverns` carved, poured in every chunk but the outer ring.
fn poured(caverns: &[Sited]) -> (Names, BTreeMap<ChunkPos, OwnedChunk>) {
    let names = Names::default();
    let id = |s: &str| names.block_id(s).0;
    let (stone, air) = (id("minecraft:stone"), id("minecraft:air"));
    let water = Water {
        blocks: Blocks::new(&names).unwrap(),
        seed: 7,
    };
    let mut chunks = BTreeMap::new();
    for cz in 0..SIZE {
        for cx in 0..SIZE {
            let pos = ChunkPos { x: cx, z: cz };
            let mut chunk = OwnedChunk::new(pos, MIN_Y, HEIGHT, stone, 0);
            for s in caverns {
                let [bx0, by0, bz0, bx1, by1, bz1] = s.shape.bounds();
                for lz in 0..16 {
                    for lx in 0..16 {
                        let (x, z) = (cx * 16 + lx, cz * 16 + lz);
                        if !(bx0..=bx1).contains(&x) || !(bz0..=bz1).contains(&z) {
                            continue;
                        }
                        for y in by0.max(MIN_Y + 1)..=by1.min(MIN_Y + 175) {
                            let (fx, fy, fz) = (f64::from(x), f64::from(y), f64::from(z));
                            if s.shape.carve(fx, fy, fz) < 0.0 {
                                chunk.blocks[block_index(lx, y, lz)] = air;
                            }
                        }
                    }
                }
            }
            chunks.insert(pos, chunk);
        }
    }
    let mut falls = Vec::new();
    for cz in 1..SIZE - 1 {
        for cx in 1..SIZE - 1 {
            let chunk = chunks.get_mut(&ChunkPos { x: cx, z: cz }).unwrap();
            water.pour(&mut chunk.data(), caverns, &mut falls);
        }
    }
    (names, chunks)
}

/// A lake and a river: their water fills their pools, falls pour from the roof and down the
/// river's steps, and no still water lies beside or above open air anywhere.
#[test]
fn pools_fill_fall_and_never_spill() {
    let caverns = [
        sited("underground_rivers", [CENTRE, 30, CENTRE], 220),
        sited("underground_lakes", [CENTRE + 40, 0, CENTRE - 60], 40),
    ];
    let (names, chunks) = poured(&caverns);
    let table: Vec<String> = (0..).map_while(|id| names.block_name(id)).collect();
    let name = |x: i32, y: i32, z: i32| {
        let pos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let id = chunks[&pos].blocks[block_index(x.rem_euclid(16), y, z.rem_euclid(16))];
        usize::try_from(id)
            .ok()
            .and_then(|i| table.get(i))
            .map_or("", String::as_str)
    };
    let (mut still, mut flowing) = (0, 0);
    // One block in from the poured chunks: their edge borders unpoured ones.
    for z in 17..(SIZE - 1) * 16 - 1 {
        for x in 17..(SIZE - 1) * 16 - 1 {
            for y in MIN_Y + 1..MIN_Y + 170 {
                let n = name(x, y, z);
                if !n.starts_with("minecraft:water") {
                    continue;
                }
                if n != "minecraft:water[level=0]" {
                    flowing += 1;
                    continue;
                }
                still += 1;
                for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
                    let next = name(x + dx, y + dy, z + dz);
                    assert!(
                        next != "minecraft:air",
                        "water at {x} {y} {z} spills to {dx} {dy} {dz}"
                    );
                }
            }
        }
    }
    assert!(still > 1000, "{still}");
    assert!(flowing > 0, "{flowing}");
}

/// A river stepping down a block: the seal leaves the air above the lower water open so the
/// upper surface flows over its lip, also under lily pads and onto seagrass
/// and ice, but still closes air beside water with no water below.
#[test]
fn seal_keeps_river_steps_open() {
    let names = Names::default();
    let id = |s: &str| names.block_id(s).0;
    let (stone, air, water) = (
        id("minecraft:stone"),
        id("minecraft:air"),
        id("minecraft:water[level=0]"),
    );
    let (min_y, height) = (0, 32_u32);
    let at = |x: usize, y: i32, z: usize| (usize::try_from(y).unwrap() * 48 + z) * 48 + x;
    let mut blocks = vec![air; 48 * 48 * 32];
    for z in 0..48 {
        for x in 0..48 {
            let top = if z < 24 { 12 } else { 11 };
            for y in 0..=top {
                blocks[at(x, y, z)] = if y < 10 { stone } else { water };
            }
        }
    }
    for x in (16..32).step_by(3) {
        blocks[at(x, 13, 23)] = id("minecraft:lily_pad");
        blocks[at(x + 1, 11, 24)] = id("minecraft:seagrass");
        blocks[at(x + 2, 11, 24)] = id("minecraft:ice");
    }
    // A dry shaft beside the upper water, down to rock.
    for y in 4..=12 {
        blocks[at(20, y, 18)] = air;
    }
    let (mut biomes, mut marks) = (vec![0; 12 * 12 * 8], Vec::new());
    let mut chunk = ChunkData {
        pos: ChunkPos { x: 0, z: 0 },
        radius: 1,
        min_y,
        height,
        blocks: &mut blocks,
        biomes: &mut biomes,
        marks: &mut marks,
        structures: &[],
    };
    SpillSeal::new(&names).unwrap().run(&mut chunk);
    for x in 16..32 {
        assert_eq!(blocks[at(x, 12, 24)], air, "step at {x} sealed");
    }
    assert_ne!(blocks[at(20, 12, 18)], air, "shaft left open");
}
