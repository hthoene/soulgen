use std::collections::BTreeSet;

use soulgen_config::{Options, Problems, Schema};
use soulgen_core::headless::Names;
use soulgen_core::testing::FieldHash;

use super::plot::{Ground, Plot};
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
const CASES: [(&str, &str, Ground, &[&str]); 13] = [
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
