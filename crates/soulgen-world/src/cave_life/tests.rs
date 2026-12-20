use std::collections::BTreeSet;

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
    let hook = dressing(&options(), SEED, &plot.names, Arc::new(Wet), None).unwrap();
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
fn blocks(plot: &Plot) -> Vec<([i32; 3], String)> {
    let mut out = Vec::new();
    for (pos, chunk) in &plot.chunks {
        for (i, &b) in chunk.blocks.iter().enumerate() {
            let (y, z, x) = (i / 256, (i / 16) % 16, i % 16);
            let at = [
                pos.x * 16 + i32::try_from(x).unwrap(),
                i32::try_from(y).unwrap(),
                pos.z * 16 + i32::try_from(z).unwrap(),
            ];
            out.push((at, plot.names.block_name(b).unwrap()));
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
    let before: BTreeSet<String> = blocks(&plot()).into_iter().map(|(_, n)| n).collect();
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
        if block != name(&bare, p) && p[0] < structure.min[0] - margin {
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
        dressing(&off, SEED, &names, Arc::new(Wet), None)
            .unwrap()
            .is_none()
    );
    let defaults = DressingOptions::default();
    assert!(defaults.enabled && defaults.puddles && defaults.root_ceilings);
    assert!((defaults.density - 1.0).abs() < 1e-9);
}
