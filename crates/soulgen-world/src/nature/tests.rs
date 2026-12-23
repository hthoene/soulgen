use std::collections::{BTreeMap, BTreeSet, VecDeque};

use soulgen_config::{Options, Problems, Schema};
use soulgen_core::field::{ClimateSample, ColumnSample, FieldSet};
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;
use soulgen_core::testing::FieldHash;

use super::*;
use crate::flora::TreesConfig;
use crate::flora::plot::{Ground, HEIGHT, Plot, SURFACE};

const SEED: WorldSeed = WorldSeed::new(2026);
/// Plots are `PLOT × PLOT` chunks: 3 × 3 cells and more.
const PLOT: i32 = 10;

/// A world model of one landform, flat and dry.
#[derive(Debug)]
struct Stub(&'static str);

impl WorldModel for Stub {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, index: u16) -> Option<&str> {
        (index == 0).then_some(self.0)
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for o in out.iter_mut().take(positions.len()) {
            *o = ColumnSample {
                height: 70.0,
                // A savanna's climate: warm and dry (only termite mounds ask).
                climate: ClimateSample {
                    temperature: 0.3,
                    humidity: -0.5,
                    ..ClimateSample::default()
                },
                ..ColumnSample::default()
            };
        }
    }
}

/// The default configuration with only `kind`, as often as it can be.
fn only(kind: Kind) -> NatureConfig {
    let mut config = NatureConfig::default();
    config.only(kind);
    for (_, options) in [
        (0, &mut config.boulders),
        (1, &mut config.erratics),
        (2, &mut config.tors),
        (3, &mut config.spires),
        (4, &mut config.arches),
        (5, &mut config.scree),
        (6, &mut config.mounds),
    ] {
        options.frequency = 11.0;
    }
    config
}

/// The populate pipeline of `config` on `plot`'s ids for landform `landform`, with trees.
fn pipeline(plot: &Plot, config: &NatureConfig, landform: &'static str, trees: bool) -> Pipeline {
    let mut pipeline = Pipeline::default();
    let (hook, clearings) =
        build(config, SEED, &plot.names, Arc::new(Stub(landform)), None).unwrap();
    pipeline.add_hook(hook.unwrap());
    if trees {
        let trees = TreesConfig::default();
        let hook = crate::flora::build(&trees, SEED, &plot.names, clearings, None).unwrap();
        pipeline.add_hook(hook.unwrap().0);
    }
    pipeline
}

/// A plot of `biome`; `terraces`: the ground steps up 7 blocks every 10 blocks along X and
/// back down, with cliffs between.
fn bare(biome: &str, terraces: bool) -> Plot {
    let mut plot = Plot::bare(PLOT, biome, Ground::Grass);
    if terraces {
        let stone = plot.names.block_id("minecraft:stone").0;
        let grass = plot.names.block_id("minecraft:grass_block[snowy=false]").0;
        for chunk in plot.chunks.values_mut() {
            for x in 0..16 {
                if (chunk.pos.x * 16 + x).div_euclid(10) % 2 == 0 {
                    continue;
                }
                for z in 0..16_usize {
                    for y in SURFACE..SURFACE + 8 {
                        let i = (usize::try_from(y).unwrap() * 16 + z) * 16
                            + usize::try_from(x).unwrap();
                        chunk.blocks[i] = if y == SURFACE + 7 { grass } else { stone };
                    }
                }
            }
        }
    }
    plot
}

/// Blocks that differ between two plots, by position.
fn changes(before: &Plot, after: &Plot) -> BTreeMap<[i32; 3], u32> {
    let mut out = BTreeMap::new();
    for (pos, chunk) in &after.chunks {
        let old = &before.chunks[pos];
        for (i, (&b, &a)) in chunk.blocks.iter().zip(&old.blocks).enumerate() {
            if a != b {
                let i = i32::try_from(i).unwrap();
                let p = [pos.x * 16 + i % 16, i / 256, pos.z * 16 + i / 16 % 16];
                out.insert(p, b);
            }
        }
    }
    out
}

fn hash(plot: &Plot) -> u64 {
    let mut hash = FieldHash::new();
    for chunk in plot.chunks.values() {
        for &b in &chunk.blocks {
            hash.add_u32(b);
        }
    }
    hash.finish()
}

/// Each kind on a landform and biome it suits: `(kind, landform, biome, terraces)`.
const CASES: [(Kind, &str, &str, bool); 8] = [
    (
        Kind::Boulders,
        "mountains",
        "old_growth_spruce_taiga",
        false,
    ),
    (Kind::Erratic, "plains", "plains", false),
    (Kind::Tor, "hills", "windswept_hills", false),
    (Kind::Spire, "karst", "stony_peaks", false),
    (Kind::Spire, "mesas", "badlands", false),
    (Kind::Arch, "mesas", "desert", false),
    (Kind::Scree, "mountains", "snowy_slopes", true),
    (Kind::Mounds, "plains", "savanna", false),
];

#[test]
fn every_feature_grows_resting_on_the_ground() {
    for (kind, landform, biome, terraces) in CASES {
        let before = bare(biome, terraces);
        let mut after = bare(biome, terraces);
        let pipeline = pipeline(&after, &only(kind), landform, false);
        let inner = after.inner();
        after.populate(&pipeline, inner);
        let air = after.names.block_id("minecraft:air").0;
        let changed = changes(&before, &after);
        let solid: BTreeSet<[i32; 3]> = changed
            .iter()
            .filter(|&(_, &b)| b != air)
            .map(|(&p, _)| p)
            .collect();
        assert!(
            solid.len() > 20,
            "{kind:?} in {biome}: {} blocks",
            solid.len()
        );
        // Every placed block is connected to the ground through placed blocks.
        let ground = |p: &[i32; 3]| {
            let surface = if terraces && p[0].div_euclid(10) % 2 == 1 {
                SURFACE + 7
            } else {
                SURFACE
            };
            p[1] <= surface + 1
        };
        let mut seen: BTreeSet<[i32; 3]> = solid.iter().copied().filter(ground).collect();
        let mut queue: VecDeque<[i32; 3]> = seen.iter().copied().collect();
        while let Some([x, y, z]) = queue.pop_front() {
            for d in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let n = [x + d[0], y + d[1], z + d[2]];
                if solid.contains(&n) && seen.insert(n) {
                    queue.push_back(n);
                }
            }
        }
        let floating: Vec<_> = solid.difference(&seen).take(5).collect();
        assert!(
            floating.is_empty(),
            "{kind:?} in {biome} floats at {floating:?}"
        );
        assert!(solid.iter().all(|p| p[1] < i32::try_from(HEIGHT).unwrap()));
    }
}

#[test]
fn rocks_and_trees_meet_the_same_way_in_any_order() {
    // The jungle's terraces have cliffs, all of them hanging gardens.
    for (landform, biome, terraces) in [
        ("hills", "old_growth_spruce_taiga", false),
        ("mountains", "dark_forest", false),
        ("hills", "jungle", true),
    ] {
        let mut config = NatureConfig::default();
        for options in [&mut config.boulders, &mut config.tors, &mut config.erratics] {
            options.frequency = 11.0;
        }
        config.cliffs.hanging_gardens = 1.0;
        let mut forward = bare(biome, terraces);
        let mut backward = bare(biome, terraces);
        let pipeline = pipeline(&forward, &config, landform, true);
        let inner = forward.inner();
        forward.populate(&pipeline, inner.iter().copied());
        backward.populate(&pipeline, inner.iter().rev().copied());
        let mut columns = inner.clone();
        columns.sort_by_key(|p| (p.z, std::cmp::Reverse(p.x)));
        let mut sideways = bare(biome, terraces);
        sideways.populate(&pipeline, columns);
        assert_eq!(hash(&forward), hash(&backward), "{biome}");
        assert_eq!(hash(&forward), hash(&sideways), "{biome}");
        assert_ne!(hash(&forward), hash(&bare(biome, terraces)));
    }
}

#[test]
fn no_rock_grows_in_water_or_on_structures() {
    // Half the swamp plot lies under water; cobblestone marks a structure.
    let structure = ChunkPos { x: 6, z: 6 };
    let plot = || {
        let mut plot = Plot::bare(PLOT, "swamp", Ground::Swamp);
        let cobble = plot.names.block_id("minecraft:cobblestone").0;
        let chunk = plot.chunks.get_mut(&structure).unwrap();
        for i in 0..256 {
            chunk.blocks[usize::try_from(SURFACE + 1).unwrap() * 256 + i] = cobble;
        }
        plot
    };
    let before = plot();
    let mut after = plot();
    let pipeline = pipeline(&after, &only(Kind::Boulders), "mountains", false);
    let inner = after.inner();
    after.populate(&pipeline, inner);
    for ([x, _, z], _) in changes(&before, &after) {
        let pos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        // The western half is water, the structure's chunk stays untouched.
        assert!(pos.x >= PLOT / 2, "rock in the water at {x}, {z}");
        assert_ne!(pos, structure);
    }
}

#[test]
fn rock_grows_among_vanilla_vegetation_and_every_kind_gets_its_share() {
    // Wildflowers, bamboo and bared coal ore all over the ground: natural, not a structure.
    let plot = || {
        let mut plot = bare("bamboo_jungle", false);
        let flowers = plot
            .names
            .block_id("minecraft:wildflowers[facing=north,flower_amount=3]")
            .0;
        let bamboo = plot
            .names
            .block_id("minecraft:bamboo[age=1,leaves=large,stage=0]")
            .0;
        let ore = plot.names.block_id("minecraft:coal_ore").0;
        let surface = usize::try_from(SURFACE).unwrap();
        for chunk in plot.chunks.values_mut() {
            for i in (0..256).step_by(3) {
                chunk.blocks[(surface + 1) * 256 + i] = flowers;
            }
            for i in (1..256).step_by(7) {
                chunk.blocks[surface * 256 + i] = ore;
                chunk.blocks[(surface + 1) * 256 + i] = 0;
            }
            for i in (2..256).step_by(11) {
                for y in 1..=6 {
                    chunk.blocks[(surface + y) * 256 + i] = bamboo;
                }
            }
        }
        plot
    };
    let before = plot();
    let mut after = plot();
    let pipeline = pipeline(&after, &only(Kind::Boulders), "mountains", false);
    let inner = after.inner();
    after.populate(&pipeline, inner);
    let bamboo = after
        .names
        .block_id("minecraft:bamboo[age=1,leaves=large,stage=0]")
        .0;
    let changed = changes(&before, &after);
    let rock: BTreeSet<[i32; 3]> = changed
        .iter()
        .filter(|&(_, &b)| {
            after
                .names
                .block_name(b)
                .is_some_and(|n| n.contains("stone"))
        })
        .map(|(&p, _)| p)
        .collect();
    assert!(rock.len() > 100, "{} rock blocks", rock.len());
    // No bamboo is left standing on the rock.
    for [x, y, z] in &rock {
        let chunk = &after.chunks[&ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        }];
        let i = (usize::try_from(y + 1).unwrap() * 16 + usize::try_from(z.rem_euclid(16)).unwrap())
            * 16
            + usize::try_from(x.rem_euclid(16)).unwrap();
        assert_ne!(chunk.blocks[i], bamboo, "bamboo on rock at {x} {y} {z}");
    }

    // Every rock feature at its highest frequency: the kinds that come last are drawn too.
    let mut config = NatureConfig::default();
    for (_, options) in config.features() {
        assert!(options.enabled);
    }
    for options in [
        &mut config.boulders,
        &mut config.erratics,
        &mut config.tors,
        &mut config.spires,
        &mut config.arches,
        &mut config.scree,
    ] {
        options.frequency = 11.0;
    }
    let sites = Sites::new(&config, 9, Arc::new(Stub("mesas")));
    let kinds: BTreeSet<&str> = (-10..10)
        .flat_map(|gz| (-10..10).map(move |gx| (gx, gz)))
        .filter_map(|(gx, gz)| sites.site(gx, gz))
        .map(|s| s.kind.name())
        .collect();
    for kind in ["boulders", "spires", "arches", "scree"] {
        assert!(kinds.contains(kind), "{kind} missing in {kinds:?}");
    }
}

#[test]
fn sites_are_inside_their_cells_and_pure() {
    let sites = Sites::new(&only(Kind::Boulders), 9, Arc::new(Stub("mountains")));
    let mut count = 0;
    for gz in -4..4 {
        for gx in -4..4 {
            if let Some(site) = sites.site(gx, gz) {
                count += 1;
                assert_eq!(Some(site), sites.site(gx, gz));
                assert!(site.x - site.r - 1 > gx * sites::CELL);
                assert!(site.x + site.r + 1 < (gx + 1) * sites::CELL);
                assert!(site.z - site.r - 1 > gz * sites::CELL);
                assert!(site.z + site.r + 1 < (gz + 1) * sites::CELL);
            }
        }
    }
    assert!(count > 40, "{count} sites");
    // The plains have no spires.
    let plains = Sites::new(&only(Kind::Spire), 9, Arc::new(Stub("plains")));
    assert!(!plains.any());
}

#[test]
fn forest_floor_has_stumps_and_moss() {
    let mut config = NatureConfig::default();
    config.only(Kind::Boulders);
    config.boulders.enabled = false;
    config.forest_floor = ForestFloorOptions {
        enabled: true,
        stumps: 2.0,
        moss: 2.0,
    };
    let before = bare("old_growth_spruce_taiga", false);
    let mut after = bare("old_growth_spruce_taiga", false);
    let pipeline = pipeline(&after, &config, "hills", false);
    let inner = after.inner();
    after.populate(&pipeline, inner);
    let names: BTreeSet<String> = changes(&before, &after)
        .values()
        .filter_map(|&b| after.names.block_name(b))
        .map(|n| n.split('[').next().unwrap().to_owned())
        .collect();
    for name in ["minecraft:spruce_log", "minecraft:moss_carpet"] {
        assert!(names.contains(name), "{name} missing in {names:?}");
    }
}

#[test]
fn defaults_are_valid_and_bad_sizes_are_reported() {
    let schema = Schema::new()
        .section::<NatureConfig>()
        .preset(soulgen_config::DEFAULT_PRESET, "");
    schema
        .resolve(soulgen_config::DEFAULT_PRESET, None)
        .unwrap();
    let mut config = NatureConfig::default();
    config.arches.min_size = 12;
    config.arches.max_size = 11;
    config.spires.max_size = 24;
    config.tors.max_size = 20;
    let mut problems = Problems::default();
    config.check("nature", &mut problems);
    config.rules(&mut problems);
    let text = problems.into_result().unwrap_err().to_string();
    assert!(
        text.contains("nature.arches: min_size 12 is above max_size 11"),
        "{text}"
    );
    assert!(
        text.contains("nature.tors: sizes must lie in 3..=14"),
        "{text}"
    );
    assert!(!text.contains("nature.spires"), "{text}");
}

#[test]
fn gardens_crowd_members_that_never_touch() {
    let mut config = NatureConfig::default();
    config.gardens.chance = 1.0;
    let sites = Sites::new(&config, 9, Arc::new(Stub("mesas")));
    let all: Vec<Site> = sites.around([-3000, -3000, 3000, 3000]).collect();
    let members: Vec<&Site> = all
        .iter()
        .filter(|s| s.kind == Kind::DeadTree || s.slender || s.r <= 7)
        .collect();
    assert!(members.len() > 200, "{} members", members.len());
    for (i, a) in all.iter().enumerate() {
        for b in all.iter().skip(i + 1) {
            let (dx, dz) = (a.x - b.x, a.z - b.z);
            assert!(
                dx * dx + dz * dz >= (a.r + b.r) * (a.r + b.r),
                "{a:?} touches {b:?}"
            );
        }
        // Pure: the chunk of a site names it.
        assert_eq!(
            sites.of_chunk(a.x.div_euclid(16), a.z.div_euclid(16)),
            Some(*a)
        );
    }
    let kinds: BTreeSet<&str> = all.iter().map(|s| s.kind.name()).collect();
    for kind in ["spires", "arches", "dead_trees"] {
        assert!(kinds.contains(kind), "{kind} missing in {kinds:?}");
    }
}
