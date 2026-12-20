use std::collections::BTreeSet;
use std::rc::Rc;

use soulgen_core::field::{ColumnSample, FieldSet};
use soulgen_core::object::Extent;
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;

use super::*;
use crate::flora::plot::{Ground, HEIGHT, Plot};

const SEED: WorldSeed = WorldSeed::new(2026);
/// Plots are `PLOT × PLOT` chunks.
const PLOT: i32 = 6;

/// A flat world model, wet in the east and dry in the west.
#[derive(Debug)]
struct Wet;

impl WorldModel for Wet {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for (o, [x, _]) in out.iter_mut().zip(positions) {
            o.height = 64.0;
            o.climate.humidity = crate::as_f32(*x) / 48.0 - 1.0;
        }
    }
}

/// Whether the plot has a cave at `(x, y, z)`: blobs and tunnels from y 8 up to 7 blocks
/// below the ground.
fn cave(x: i32, y: i32, z: i32) -> bool {
    let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
    (8.0..=56.0).contains(&y) && (x / 9.0).sin() + (z / 7.0).cos() + (y / 5.0).sin() > 0.9
}

/// A forest plot with caves; dripstone caves under its eastern third, lush caves under its
/// southern third.
fn plot() -> Plot {
    let mut plot = Plot::bare(PLOT, "forest", Ground::Grass);
    let air = plot.names.block_id("minecraft:air").0;
    let drip = plot.names.biome_id("minecraft:dripstone_caves").0;
    let lush = plot.names.biome_id("minecraft:lush_caves").0;
    for chunk in plot.chunks.values_mut() {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        for (i, block) in chunk.blocks.iter_mut().enumerate() {
            let (y, z, x) = (i / 256, (i / 16) % 16, i % 16);
            let at = [x, y, z].map(|v| i32::try_from(v).unwrap());
            if cave(x0 + at[0], at[1], z0 + at[2]) {
                *block = air;
            }
        }
        for (i, biome) in chunk.biomes.iter_mut().enumerate() {
            let qy = i / 16;
            if qy < 10 && chunk.pos.x >= 4 {
                *biome = drip;
            } else if qy < 10 && chunk.pos.z >= 4 {
                *biome = lush;
            }
        }
    }
    plot
}

fn options() -> DressingOptions {
    DressingOptions {
        density: 2.0,
        ..DressingOptions::default()
    }
}

fn pipeline(plot: &Plot) -> Pipeline {
    let mut pipeline = Pipeline::default();
    let hook = dressing(
        &options(),
        SEED,
        &plot.names,
        Arc::new(Wet),
        Sources::default(),
    )
    .unwrap();
    pipeline.add_hook(hook.unwrap());
    pipeline
}

/// The plot dressed in its inner chunks, in reverse order if `reverse`, with `structures`.
fn dressed(reverse: bool, structures: Vec<Extent>) -> Plot {
    let mut plot = plot();
    plot.structures = structures;
    let pipeline = pipeline(&plot);
    let mut order = plot.inner();
    if reverse {
        order.reverse();
    }
    plot.populate(&pipeline, order);
    plot
}

/// The name of the block at `(x, y, z)` of `plot`.
fn name(plot: &Plot, [x, y, z]: [i32; 3]) -> String {
    let pos = ChunkPos {
        x: x.div_euclid(16),
        z: z.div_euclid(16),
    };
    let Some(chunk) = plot.chunks.get(&pos) else {
        return "outside".into();
    };
    if !(0..i32::try_from(HEIGHT).unwrap()).contains(&y) {
        return "outside".into();
    }
    let i = usize::try_from((y * 16 + z.rem_euclid(16)) * 16 + x.rem_euclid(16)).unwrap();
    plot.names.block_name(chunk.blocks[i]).unwrap()
}

/// Every block of `plot` with its position.
fn blocks(plot: &Plot) -> Vec<([i32; 3], Rc<str>)> {
    let table: Vec<Rc<str>> = (0..)
        .map_while(|id| plot.names.block_name(id))
        .map(Rc::from)
        .collect();
    let mut out = Vec::new();
    for (pos, chunk) in &plot.chunks {
        for (i, &b) in chunk.blocks.iter().enumerate() {
            let (y, z, x) = (i / 256, (i / 16) % 16, i % 16);
            let at = [
                pos.x * 16 + i32::try_from(x).unwrap(),
                i32::try_from(y).unwrap(),
                pos.z * 16 + i32::try_from(z).unwrap(),
            ];
            out.push((at, Rc::clone(&table[usize::try_from(b).unwrap()])));
        }
    }
    out
}

fn solid(name: &str) -> bool {
    [
        "stone",
        "dirt",
        "grass_block",
        "moss_block",
        "clay",
        "gravel",
        "calcite",
        "dripstone_block",
        "rooted_dirt",
    ]
    .iter()
    .any(|s| name.starts_with(&format!("minecraft:{s}")))
}

#[test]
fn dressing_meets_across_chunks_in_any_order() {
    let forwards = blocks(&dressed(false, Vec::new()));
    let backwards = blocks(&dressed(true, Vec::new()));
    assert!(
        forwards == backwards,
        "dressing depends on the populate order"
    );
    let count = |prefix: &str| {
        forwards
            .iter()
            .filter(|(_, n)| n.starts_with(&format!("minecraft:{prefix}")))
            .count()
    };
    for (block, least) in [
        ("moss_block", 20),
        ("calcite", 10),
        ("glow_lichen", 5),
        ("pointed_dripstone", 10),
        ("dripstone_block", 10),
        ("rooted_dirt", 5),
        ("hanging_roots", 2),
        ("cave_vines", 2),
        ("water", 1),
    ] {
        assert!(
            count(block) >= least,
            "{block}: {} below {least}",
            count(block)
        );
    }
    assert!(count("clay") + count("gravel") >= 10);
}

#[test]
fn dressing_places_only_cave_blocks_and_nothing_floats_or_spills() {
    let before: BTreeSet<Rc<str>> = blocks(&plot()).into_iter().map(|(_, n)| n).collect();
    let plot = dressed(false, Vec::new());
    let allowed = [
        "moss_block",
        "moss_carpet",
        "clay",
        "gravel",
        "calcite",
        "dripstone_block",
        "pointed_dripstone",
        "glow_lichen",
        "rooted_dirt",
        "hanging_roots",
        "cave_vines",
        "cave_vines_plant",
        "spore_blossom",
        "cobweb",
        "water",
    ];
    let at = |p: [i32; 3], d: [i32; 3]| name(&plot, [p[0] + d[0], p[1] + d[1], p[2] + d[2]]);
    for (p, block) in blocks(&plot) {
        if before.contains(&block) {
            continue;
        }
        let base = block
            .trim_start_matches("minecraft:")
            .split('[')
            .next()
            .unwrap();
        assert!(allowed.contains(&base), "{block} placed at {p:?}");
        let above = at(p, [0, 1, 0]);
        let below = at(p, [0, -1, 0]);
        let hangs = |part: &str| above.starts_with(part) || solid(&above);
        match base {
            "water" => {
                assert!(solid(&below), "water over {below} at {p:?}");
                for d in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
                    let side = at(p, d);
                    assert!(
                        solid(&side) || side.starts_with("minecraft:water"),
                        "water beside {side} at {p:?}"
                    );
                }
            }
            "moss_carpet" => {
                assert!(solid(&below), "{block} over {below} at {p:?}");
            }
            "pointed_dripstone" if block.contains("direction=up") => {
                assert!(
                    solid(&below) || below.contains("direction=up"),
                    "{block} over {below} at {p:?}"
                );
            }
            "pointed_dripstone" => assert!(hangs("minecraft:pointed_dripstone"), "{p:?}"),
            "cave_vines" | "cave_vines_plant" => {
                assert!(hangs("minecraft:cave_vines_plant"), "{block} at {p:?}");
            }
            "hanging_roots" | "spore_blossom" => assert!(solid(&above), "{block} at {p:?}"),
            "glow_lichen" if block.contains("up=true") => assert!(solid(&above), "{p:?}"),
            _ => {}
        }
    }
}

#[test]
fn dressing_keeps_out_of_structures() {
    let structure = Extent {
        min: [30, 10, 30],
        max: [60, 50, 60],
    };
    let bare = plot();
    let plot = dressed(false, vec![structure]);
    let margin = soulgen_core::tree::STRUCTURE_MARGIN;
    let mut dressed_nearby = 0;
    for x in structure.min[0] - margin..=structure.max[0] + margin {
        for z in structure.min[2] - margin..=structure.max[2] + margin {
            for y in structure.min[1] - margin..=structure.max[1] + margin {
                assert_eq!(name(&plot, [x, y, z]), name(&bare, [x, y, z]));
            }
        }
    }
    for (p, block) in blocks(&plot) {
        if *block != *name(&bare, p) && p[0] < structure.min[0] - margin {
            dressed_nearby += 1;
        }
    }
    assert!(dressed_nearby > 0, "nothing dressed beside the structure");
}

#[test]
fn no_density_builds_no_hook() {
    let names = soulgen_core::headless::Names::default();
    let off = DressingOptions {
        density: 0.0,
        ..DressingOptions::default()
    };
    assert!(
        dressing(&off, SEED, &names, Arc::new(Wet), Sources::default())
            .unwrap()
            .is_none()
    );
    let defaults = DressingOptions::default();
    assert!(defaults.enabled && defaults.puddles && defaults.root_ceilings);
    assert!((defaults.density - 1.0).abs() < 1e-9);
}

mod caverns {
    #![expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "test shapes of small block coordinates"
    )]

    use std::collections::{BTreeMap, BTreeSet, VecDeque};

    use soulgen_core::cave::{CaveLayer, CaveTier, Cavern, CavernShape, Character, Opening};
    use soulgen_core::headless::OwnedChunk;
    use soulgen_core::object::Objects;

    use super::*;
    use crate::cave_life::caverns::{Caverns, Life, column_radius, spike_radius};
    use crate::caves::Sited;

    /// A ragged ellipsoid hall: a cavern shape for the tests.
    #[derive(Debug)]
    struct Hall {
        centre: [f64; 3],
        radius: f64,
        half: f64,
    }

    impl Hall {
        /// How far `(x, z)` lies from the axis, as a share of the radius.
        fn reach(&self, x: f64, z: f64) -> f64 {
            let wobble = 1.0 + 0.12 * (x / 5.0).sin() * (z / 7.0).cos();
            (x - self.centre[0]).hypot(z - self.centre[2]) / (self.radius * wobble)
        }
    }

    impl CavernShape for Hall {
        fn bounds(&self) -> [i32; 6] {
            let [x, y, z] = self.centre.map(|v| v as i32);
            let r = (self.radius * 1.2) as i32 + 1;
            let h = self.half as i32 + 1;
            [x - r, y - h, z - r, x + r, y + h, z + r]
        }

        fn span(&self, x: f64, z: f64) -> Option<(f32, f32)> {
            let d = self.reach(x, z);
            (d < 1.0).then(|| {
                let h = self.half * (1.0 - d * d).sqrt();
                (
                    (self.centre[1] - 0.4 * h) as f32,
                    (self.centre[1] + h) as f32,
                )
            })
        }

        /// A light shaft over its middle.
        fn openings(&self, out: &mut Vec<Opening>) {
            out.push(Opening {
                x: self.centre[0] as i32 + 3,
                z: self.centre[2] as i32 - 2,
                radius: 4,
                y: 64,
            });
        }
    }

    #[derive(Debug)]
    struct Fixed(Vec<Sited>);

    impl Caverns for Fixed {
        fn caverns(&self, _: &dyn WorldModel, area: [i32; 4], out: &mut Vec<Sited>) {
            out.extend(self.0.iter().filter(|s| s.reaches(area)).cloned());
        }
    }

    const MUSHROOMS: u16 = 0;
    const CATHEDRAL: u16 = 1;
    const ROOTS: u16 = 2;

    fn sited(kind: u16, centre: [f64; 3]) -> Sited {
        let hall = Hall {
            centre,
            radius: 20.0,
            half: 26.0,
        };
        Sited {
            cavern: Cavern {
                kind,
                tier: CaveTier::Highlight,
                x: centre[0] as i32,
                y: centre[1] as i32,
                z: centre[2] as i32,
                size: 40,
                radius: 20,
                half_height: 26,
                angle: 0.0,
                layer: CaveLayer::Deep,
                character: Character::Caverns,
                seed: 7 + u64::from(kind),
            },
            shape: Arc::new(hall),
        }
    }

    /// A plot of 9 × 9 chunks with a mushroom cavern, a dripstone cathedral and a root
    /// cathedral carved into it, each with a lush garden under a light shaft, and their life
    /// drawn in its inner chunks in `order` (reversed if `reverse`); with the chunks as carved.
    fn drawn(reverse: bool, structures: Vec<Extent>) -> (Plot, BTreeMap<ChunkPos, OwnedChunk>) {
        let caverns = vec![
            sited(MUSHROOMS, [42.0, 34.0, 42.0]),
            sited(CATHEDRAL, [95.0, 34.0, 95.0]),
            sited(ROOTS, [42.0, 34.0, 100.0]),
        ];
        let mut plot = Plot::bare(9, "forest", Ground::Grass);
        let air = plot.names.block_id("minecraft:air").0;
        for chunk in plot.chunks.values_mut() {
            let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
            for (i, block) in chunk.blocks.iter_mut().enumerate() {
                let (y, z, x) = (i / 256, (i / 16) % 16, i % 16);
                let (x, z) = (f64::from(x0) + x as f64, f64::from(z0) + z as f64);
                let inside = caverns.iter().any(|s| {
                    s.shape.span(x, z).is_some_and(|(lo, hi)| {
                        (f64::from(lo)..f64::from(hi)).contains(&(y as f64))
                    })
                });
                if inside {
                    *block = air;
                }
            }
        }
        let bare = plot.chunks.clone();
        plot.structures = structures;
        let model: Arc<dyn WorldModel> = Arc::new(Wet);
        let life = Life::new(
            Arc::new(Fixed(caverns)),
            model.clone(),
            &plot.names,
            [Some(MUSHROOMS), Some(CATHEDRAL), Some(ROOTS)],
            true,
        )
        .unwrap();
        let mut kinds = crate::flora::blocks::kinds(&plot.names).unwrap();
        life.add_kinds(&mut kinds);
        let mut pipeline = Pipeline::default();
        pipeline.add_hook(Box::new(Objects::new(vec![Box::new(life)], kinds, model)));
        let mut order = plot.inner();
        if reverse {
            order.reverse();
        }
        plot.populate(&pipeline, order);
        (plot, bare)
    }

    #[test]
    fn columns_are_waisted_and_spikes_taper() {
        assert!((column_radius(3.0, 0.0) - 3.0).abs() < 1e-9);
        assert!((column_radius(3.0, 1.0) - 3.0).abs() < 1e-9);
        assert!((column_radius(3.0, 0.5) - 1.5).abs() < 1e-9);
        assert!((spike_radius(3.0, 0.0) - 3.0).abs() < 1e-9);
        assert!(spike_radius(3.0, 1.0).abs() < 1e-9);
        let mut last = f64::INFINITY;
        for i in 0..=10 {
            let r = spike_radius(3.0, f64::from(i) / 10.0);
            assert!(r <= last);
            last = r;
        }
    }

    #[test]
    fn cavern_life_meets_across_chunks_in_any_order_and_nothing_floats() {
        let (plot, before) = drawn(false, Vec::new());
        let (backwards, _) = drawn(true, Vec::new());
        let forwards = blocks(&plot);
        assert!(
            forwards == blocks(&backwards),
            "cavern life depends on the order"
        );
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut placed = BTreeSet::new();
        // The same names number the plot as carved and drawn: a block changed where its id did.
        let ids = |chunks: &BTreeMap<ChunkPos, OwnedChunk>| {
            chunks
                .values()
                .flat_map(|c| c.blocks.iter().copied())
                .collect::<Vec<_>>()
        };
        let (was, now) = (ids(&before), ids(&plot.chunks));
        for ((p, block), (a, b)) in forwards.iter().zip(was.into_iter().zip(now)) {
            if a != b {
                let base = block.split('[').next().unwrap().to_owned();
                *counts.entry(base).or_default() += 1;
                placed.insert(*p);
            }
        }
        for (block, least) in [
            ("minecraft:mushroom_stem", 30),
            ("minecraft:mycelium", 100),
            ("minecraft:dripstone_block", 150),
            ("minecraft:pointed_dripstone", 2),
            ("minecraft:oak_log", 8),
            ("minecraft:azalea_leaves", 30),
            ("minecraft:moss_block", 60),
            ("minecraft:cave_vines", 5),
            ("minecraft:rooted_dirt", 100),
            ("minecraft:hanging_roots", 20),
        ] {
            let n = counts.get(block).copied().unwrap_or(0);
            assert!(n >= least, "{block}: {n} below {least} in {counts:?}");
        }
        let caps = counts
            .get("minecraft:red_mushroom_block")
            .copied()
            .unwrap_or(0)
            + counts
                .get("minecraft:brown_mushroom_block")
                .copied()
                .unwrap_or(0);
        assert!(caps > 30, "{counts:?}");
        // Every piece of placed rock and mushroom hangs together with the plot's rock.
        let solid = |name: &str| {
            !name.contains("air")
                && !name.contains("water")
                && !name.contains("pointed")
                && !name.ends_with("_mushroom")
                && !name.contains("carpet")
        };
        let mut seen = BTreeSet::new();
        for &start in &placed {
            if seen.contains(&start) || !solid(&name(&plot, start)) {
                continue;
            }
            let mut queue = VecDeque::from([start]);
            seen.insert(start);
            let mut anchored = false;
            while let Some(p) = queue.pop_front() {
                // Touching by an edge or corner counts (a mushroom cap's drooping rim).
                for i in 0..27 {
                    let d = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
                    let n = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                    let block = name(&plot, n);
                    if !solid(&block) || block == "outside" {
                        continue;
                    }
                    if !placed.contains(&n) {
                        anchored = true;
                    } else if seen.insert(n) {
                        queue.push_back(n);
                    }
                }
            }
            assert!(anchored, "floating {} at {start:?}", name(&plot, start));
        }
    }

    #[test]
    fn cavern_life_keeps_out_of_structures() {
        let structure = Extent {
            min: [85, 0, 85],
            max: [105, 100, 105],
        };
        let (plot, bare) = drawn(false, vec![structure]);
        let m = soulgen_core::tree::STRUCTURE_MARGIN;
        for x in structure.min[0] - m..=structure.max[0] + m {
            for z in structure.min[2] - m..=structure.max[2] + m {
                for y in 0..100 {
                    let i = usize::try_from((y * 16 + z.rem_euclid(16)) * 16 + x.rem_euclid(16))
                        .unwrap();
                    let pos = ChunkPos {
                        x: x.div_euclid(16),
                        z: z.div_euclid(16),
                    };
                    let was = plot.names.block_name(bare[&pos].blocks[i]).unwrap();
                    assert_eq!(name(&plot, [x, y, z]), was);
                }
            }
        }
    }
}
