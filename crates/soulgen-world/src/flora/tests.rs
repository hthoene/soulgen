use std::collections::BTreeSet;

use soulgen_config::{Options, Problems, Schema};
use soulgen_core::headless::Names;
use soulgen_core::object::Extent;
use soulgen_core::testing::FieldHash;
use soulgen_core::tree::STRUCTURE_MARGIN;

use super::plot::{Ground, Plot, SURFACE};
use super::*;

const SEED: WorldSeed = WorldSeed::new(2026);
/// Plots are `PLOT × PLOT` chunks.
const PLOT: i32 = 8;

fn plot(config: &TreesConfig, biome: &str, ground: Ground) -> Plot {
    Plot::new(config, SEED, (PLOT, biome), ground).unwrap()
}

impl Plot {
    /// The names (without properties) of every block in the plot.
    fn blocks(&self) -> BTreeSet<String> {
        let ids: BTreeSet<u32> = self
            .chunks
            .values()
            .flat_map(|c| c.blocks.iter().copied())
            .collect();
        ids.into_iter()
            .filter_map(|id| self.names.block_name(id))
            .map(|n| {
                n.trim_start_matches("minecraft:")
                    .split('[')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }

    fn hash(&self) -> u64 {
        let mut hash = FieldHash::new();
        for chunk in self.chunks.values() {
            for &b in &chunk.blocks {
                hash.add_u32(b);
            }
        }
        hash.finish()
    }
}

/// The default configuration with only `name` enabled, at four times the density.
fn only(name: &str) -> TreesConfig {
    let mut config = TreesConfig {
        density: 4.0,
        ..TreesConfig::default()
    };
    assert!(config.only(name));
    config
}

/// Each species on a plot of a biome it grows in, with the blocks of its Vanilla counterpart.
const CASES: [(&str, &str, Ground, &[&str]); 14] = [
    (
        "oak",
        "wooded_badlands",
        Ground::Grass,
        &["oak_log", "oak_leaves", "leaf_litter", "vine"],
    ),
    (
        "oak",
        "forest",
        Ground::Grass,
        &[
            "oak_log",
            "oak_leaves",
            "leaf_litter",
            "bee_nest",
            "red_mushroom",
            "brown_mushroom",
        ],
    ),
    (
        "oak",
        "swamp",
        Ground::Grass,
        &["oak_log", "oak_leaves", "vine"],
    ),
    (
        "birch",
        "birch_forest",
        Ground::Grass,
        &["birch_log", "birch_leaves", "bee_nest"],
    ),
    (
        "spruce",
        "old_growth_spruce_taiga",
        Ground::Grass,
        &["spruce_log", "spruce_leaves", "podzol"],
    ),
    (
        "jungle",
        "jungle",
        Ground::Grass,
        &["jungle_log", "jungle_leaves", "oak_leaves", "cocoa", "vine"],
    ),
    (
        "acacia",
        "savanna",
        Ground::Grass,
        &["acacia_log", "acacia_leaves"],
    ),
    (
        "dark_oak",
        "dark_forest",
        Ground::Grass,
        &["dark_oak_log", "dark_oak_leaves", "leaf_litter"],
    ),
    (
        "huge_mushroom",
        "dark_forest",
        Ground::Grass,
        &[
            "mushroom_stem",
            "red_mushroom_block",
            "brown_mushroom_block",
        ],
    ),
    (
        "mangrove",
        "mangrove_swamp",
        Ground::Swamp,
        &[
            "mangrove_log",
            "mangrove_leaves",
            "mangrove_roots",
            "muddy_mangrove_roots",
            "mangrove_propagule",
            "moss_carpet",
            "vine",
        ],
    ),
    (
        "cherry",
        "cherry_grove",
        Ground::Grass,
        &["cherry_log", "cherry_leaves", "bee_nest"],
    ),
    (
        "pale_oak",
        "pale_garden",
        Ground::Grass,
        &[
            "pale_oak_log",
            "pale_oak_leaves",
            "pale_hanging_moss",
            "pale_moss_carpet",
            "creaking_heart",
        ],
    ),
    (
        "azalea",
        "meadow",
        Ground::LushCave,
        &[
            "oak_log",
            "azalea_leaves",
            "flowering_azalea_leaves",
            "rooted_dirt",
            "hanging_roots",
        ],
    ),
    (
        "poplar",
        "dappled_forest",
        Ground::Grass,
        &[
            "poplar_log",
            "yellow_poplar_leaves",
            "orange_poplar_leaves",
            "red_poplar_leaves",
            "shelf_mushroom",
            "leaf_litter",
        ],
    ),
];

#[test]
fn every_species_places_the_blocks_of_its_vanilla_counterpart() {
    for (species, biome, terrain, required) in CASES {
        let blocks = plot(&only(species), biome, terrain).blocks();
        for block in required {
            assert!(
                blocks.contains(*block),
                "{species} in {biome}: no {block} in {blocks:?}"
            );
        }
    }
}

#[test]
fn trees_do_not_depend_on_the_order_chunks_are_populated() {
    let config = TreesConfig {
        density: 2.0,
        ..TreesConfig::default()
    };
    for biome in ["jungle", "dark_forest", "old_growth_pine_taiga"] {
        let forward = plot(&config, biome, Ground::Grass);
        let mut backward = Plot::bare(PLOT, biome, Ground::Grass);
        let pipeline = backward.pipeline(&config, SEED).unwrap();
        backward.populate(&pipeline, backward.inner().into_iter().rev());
        assert_eq!(forward.hash(), backward.hash(), "{biome}");
    }
}

#[test]
fn no_trees_where_none_grow_or_when_switched_off() {
    let blocks = plot(&TreesConfig::default(), "desert", Ground::Grass).blocks();
    assert!(!blocks.iter().any(|b| b.ends_with("_log")), "{blocks:?}");
    let off = TreesConfig {
        enabled: false,
        ..TreesConfig::default()
    };
    assert!(
        build(&off, SEED, &Names::default(), None, None)
            .unwrap()
            .is_none()
    );
}

#[test]
fn options_are_validated_with_their_paths() {
    let mut config = TreesConfig::default();
    let mut problems = Problems::new();
    config.check(TreesConfig::NAME, &mut problems);
    config.rules(&mut problems);
    assert!(problems.is_empty(), "{:?}", problems.into_result());

    config.oak.min_height = 20;
    config.birch.biomes[0].biome = "forest".to_owned();
    config.spruce.biomes[0].trees_per_chunk = 40.0;
    let mut problems = Problems::new();
    config.check(TreesConfig::NAME, &mut problems);
    config.rules(&mut problems);
    let message = problems.into_result().unwrap_err().to_string();
    assert!(
        message.contains("trees.oak: min_height 20 is above max_height 14"),
        "{message}"
    );
    assert!(message.contains("trees.birch.biomes[0].biome"), "{message}");
    assert!(
        message.contains("trees.spruce.biomes[0].trees_per_chunk"),
        "{message}"
    );

    let schema = Schema::new().section::<TreesConfig>();
    let file = "[trees.oak]\nbiomes = [{ biome = \"minecraft:plains\", trees_per_chunk = 2.0 }]\n";
    let loaded = schema.load("test.toml", file).unwrap();
    let trees = loaded.section::<TreesConfig>().unwrap();
    assert_eq!(trees.oak.biomes.len(), 1);
    assert_eq!(trees.birch, TreesConfig::default().birch);
}

/// What a block is to [`Plot::floating`]: part of a tree's body (what must hang together from
/// the ground up), free space, or anything else (ground, decorations).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Body,
    Open,
    Other,
}

fn part(name: &str) -> Part {
    let name = name.trim_start_matches("minecraft:");
    let name = name.split('[').next().unwrap();
    if name.ends_with("_log")
        || name.ends_with("_wood")
        || name.ends_with("_leaves")
        || name.ends_with("_mushroom_block")
        || matches!(name, "mushroom_stem" | "mangrove_roots" | "creaking_heart")
    {
        Part::Body
    } else if matches!(name, "air" | "cave_air" | "water") {
        Part::Open
    } else {
        Part::Other
    }
}

impl Plot {
    /// Tree body blocks not connected (across faces, edges and corners) to a body block resting
    /// on the ground, or reaching into it, at the plot's surface.
    fn floating(&self) -> Vec<[usize; 3]> {
        let parts: Vec<Part> = (0..)
            .map_while(|id| self.names.block_name(id))
            .map(|n| part(&n))
            .collect();
        let span = usize::try_from(self.size).unwrap() * 16;
        let h = plot::HEIGHT as usize;
        let index = |[x, y, z]: [usize; 3]| (y * span + z) * span + x;
        let mut grid = vec![Part::Open; span * span * h];
        for (pos, chunk) in &self.chunks {
            let (x0, z0) = (
                usize::try_from(pos.x).unwrap() * 16,
                usize::try_from(pos.z).unwrap() * 16,
            );
            for (i, &b) in chunk.blocks.iter().enumerate() {
                let p = [x0 + i % 16, i / 256, z0 + i / 16 % 16];
                grid[index(p)] = parts[b as usize];
            }
        }
        let at = |[x, y, z]: [usize; 3], [dx, dy, dz]: [isize; 3]| -> Option<[usize; 3]> {
            let q = [
                x.checked_add_signed(dx)?,
                y.checked_add_signed(dy)?,
                z.checked_add_signed(dz)?,
            ];
            (q[0] < span && q[1] < h && q[2] < span).then_some(q)
        };
        let surface = usize::try_from(plot::SURFACE).unwrap();
        let mut seen = vec![false; grid.len()];
        let mut stack = Vec::new();
        for y in 0..=surface + 1 {
            for z in 0..span {
                for x in 0..span {
                    let p = [x, y, z];
                    let resting = [[0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                        .into_iter()
                        .any(|d| at(p, d).is_some_and(|q| grid[index(q)] == Part::Other));
                    if grid[index(p)] == Part::Body && resting {
                        seen[index(p)] = true;
                        stack.push(p);
                    }
                }
            }
        }
        while let Some(p) = stack.pop() {
            for d in (0..27).map(|i: isize| [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1]) {
                if let Some(q) = at(p, d)
                    && grid[index(q)] == Part::Body
                    && !seen[index(q)]
                {
                    seen[index(q)] = true;
                    stack.push(q);
                }
            }
        }
        (0..grid.len())
            .filter(|&i| grid[i] == Part::Body && !seen[i])
            .map(|i| [i % span, i / (span * span), i / span % span])
            .collect()
    }
}

#[test]
fn no_tree_part_floats() {
    let mut cases: Vec<(&str, TreesConfig, &str, Ground)> = CASES
        .iter()
        .map(|&(species, biome, ground, _)| (species, only(species), biome, ground))
        .collect();
    for biome in ["dark_forest", "jungle"] {
        cases.push(("all", TreesConfig::default(), biome, Ground::Grass));
    }
    let mut problems = Vec::new();
    for (species, config, biome, ground) in &cases {
        let floating = plot(config, biome, *ground).floating();
        if !floating.is_empty() {
            problems.push(format!(
                "{species} in {biome}: {} floating blocks, e.g. {:?}",
                floating.len(),
                &floating[..floating.len().min(4)]
            ));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Clearings, groves, autumn patches and thickets packed close: trees stay whole, each patch
/// shows its blocks, and the order chunks are populated in does not matter.
#[test]
fn forest_patches_keep_trees_whole_in_any_order() {
    let forest = |chance| {
        vec![PatchBiome {
            biome: "minecraft:forest".into(),
            chance,
        }]
    };
    let mut config = TreesConfig::default();
    config.clearings.spacing = 48;
    config.clearings.min_radius = 4;
    config.clearings.max_radius = 8;
    config.clearings.biomes = forest(0.5);
    config.clearings.flowers = 0.5;
    config.groves.spacing = 48;
    config.groves.min_radius = 6;
    config.groves.max_radius = 12;
    config.groves.kinds = vec![GroveKind {
        species: "spruce".into(),
        biomes: vec!["minecraft:forest".into()],
        chance: 0.6,
        trees_per_chunk: 8.0,
    }];
    config.autumn.spacing = 64;
    config.autumn.min_radius = 10;
    config.autumn.max_radius = 18;
    config.autumn.biomes = forest(1.0);
    config.autumn.pumpkins = 0.02;
    config.thickets.biomes = forest(0.2);
    let mut problems = Problems::new();
    config.rules(&mut problems);
    assert!(problems.is_empty(), "{:?}", problems.into_result());
    let forward = plot(&config, "forest", Ground::Grass);
    let blocks = forward.blocks();
    for block in [
        "spruce_log",
        "yellow_poplar_leaves",
        "orange_poplar_leaves",
        "red_poplar_leaves",
        "bamboo",
        "pumpkin",
        "leaf_litter",
    ] {
        assert!(blocks.contains(block), "no {block} in {blocks:?}");
    }
    let floating = forward.floating();
    assert!(
        floating.is_empty(),
        "{} floating, e.g. {:?}",
        floating.len(),
        &floating[..floating.len().min(4)]
    );
    let mut backward = Plot::bare(PLOT, "forest", Ground::Grass);
    let pipeline = backward.pipeline(&config, SEED).unwrap();
    backward.populate(&pipeline, backward.inner().into_iter().rev());
    assert_eq!(forward.hash(), backward.hash());
}

/// Jungle paths get their tread, cut free to head height in any order of chunks.
#[test]
fn jungle_paths_stay_free_to_head_height() {
    let config = TreesConfig::default();
    let jungle = plot(&config, "jungle", Ground::Grass);
    let tread: Vec<u32> = ["coarse_dirt", "rooted_dirt", "moss_block", "gravel"]
        .iter()
        .map(|b| jungle.names.block_id(&format!("minecraft:{b}")).0)
        .collect();
    let air = jungle.names.block_id("minecraft:air").0;
    let surface = usize::try_from(plot::SURFACE).unwrap();
    let mut paths = 0;
    for pos in jungle.inner() {
        let blocks = &jungle.chunks[&pos].blocks;
        for column in 0..256 {
            if !tread.contains(&blocks[surface * 256 + column]) {
                continue;
            }
            paths += 1;
            for y in surface + 1..=surface + 3 {
                assert_eq!(
                    blocks[y * 256 + column],
                    air,
                    "{pos:?} column {column} y {y}"
                );
            }
        }
    }
    assert!(paths > 200, "only {paths} path columns");
}

/// Nothing grows in or next to a structure piece, also where the host places the piece later
/// (a huge mushroom grew through an outpost's tent); trees still grow around the pieces.
#[test]
fn trees_keep_out_of_structure_pieces() {
    let mut plot = Plot::bare(PLOT, "dark_forest", Ground::Grass);
    let bare = plot.chunks.clone();
    plot.structures = (1..PLOT - 1)
        .flat_map(|cz| (1..PLOT - 1).map(move |cx| (cx * 16, cz * 16)))
        .map(|(x, z)| Extent {
            min: [x + 2, SURFACE + 1, z + 2],
            max: [x + 6, SURFACE + 5, z + 6],
        })
        .collect();
    let pipeline = plot.pipeline(&only("huge_mushroom"), SEED).unwrap();
    let inner = plot.inner();
    plot.populate(&pipeline, inner);
    let m = STRUCTURE_MARGIN;
    let near = |[x, y, z]: [i32; 3]| {
        plot.structures
            .iter()
            .any(|b| (0..3).all(|a| (b.min[a] - m..=b.max[a] + m).contains(&[x, y, z][a])))
    };
    let (mut inside, mut outside) = (0, 0);
    for (pos, chunk) in &plot.chunks {
        for (i, (new, old)) in chunk.blocks.iter().zip(&bare[pos].blocks).enumerate() {
            if new == old {
                continue;
            }
            let i = i32::try_from(i).unwrap();
            let at = [pos.x * 16 + i % 16, i / 256, pos.z * 16 + i / 16 % 16];
            if near(at) {
                inside += 1;
            } else {
                outside += 1;
            }
        }
    }
    assert_eq!(inside, 0);
    assert!(outside > 1000, "{outside} blocks grown");
}
