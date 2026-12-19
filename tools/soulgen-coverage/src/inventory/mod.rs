//! The Vanilla inventory: per Overworld biome, the blocks its generation places naturally and
//! the blocks only its structures add, plus the ore baselines.
//!
//! Derived from Vanilla's data (see [`crate::pack`]) by `soulgen-coverage inventory`; the result
//! is committed as `data/vanilla/inventory.toml` and `docs/vanilla-inventory.md`.

mod ores;
mod placed;
mod structures;
mod surface;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::pack::Pack;
pub(crate) use ores::OreFeature;
use placed::Walker;
pub(crate) use surface::OreVein;

/// The feature steps of a biome's `features` lists, in order.
const STEPS: &[&str] = &[
    "raw_generation",
    "lakes",
    "local_modifications",
    "underground_structures",
    "surface_structures",
    "strongholds",
    "underground_ores",
    "underground_decoration",
    "fluid_springs",
    "vegetal_decoration",
    "top_layer_modification",
];

/// The source of the blocks of the material rules (surface rules).
pub(crate) const SOURCE_SURFACE: &str = "surface";
/// The source of the fluids the noise step's aquifers place in every biome.
pub(crate) const SOURCE_AQUIFER: &str = "aquifer";
/// The fluids of the aquifers: water near the surface, lava deep down.
const AQUIFER_FLUIDS: &[&str] = &["minecraft:lava", "minecraft:water"];

/// The feature that covers cold places with snow and ice.
const FREEZE_FEATURE: &str = "minecraft:freeze_top_layer";
/// Snow falls below this temperature (Vanilla's `Biome.coldEnoughToSnow`).
const SNOW_TEMPERATURE: f64 = 0.15;
/// The temperature drop per block above y 80 (Vanilla's `Biome.getHeightAdjustedTemperature`).
const TEMPERATURE_DROP_PER_BLOCK: f64 = 0.05 / 40.0;
/// The highest terrain the Overworld's terrain shaper builds, about.
const HIGHEST_TERRAIN: f64 = 260.0;

/// The Vanilla inventory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Inventory {
    /// The Minecraft release it was derived from.
    pub(crate) minecraft: String,
    /// The ore features of the Overworld.
    pub(crate) ores: Vec<OreFeature>,
    /// The ore veins of the Overworld's material rules (every biome).
    pub(crate) ore_veins: Vec<OreVein>,
    /// Per Overworld biome.
    pub(crate) biomes: BTreeMap<String, BiomeInventory>,
}

/// One biome's blocks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct BiomeInventory {
    /// The structures that can start in it.
    pub(crate) structures: Vec<String>,
    /// The blocks its terrain, fluids and features place, with their sources (`surface`,
    /// `aquifer` or `<feature step>/<placed feature>`).
    pub(crate) natural: BTreeMap<String, Vec<String>>,
    /// The blocks only its structures add, with those structures.
    pub(crate) structure_only: BTreeMap<String, Vec<String>>,
    /// Structures whose blocks are partly hand-written (built by Vanilla's code, no data).
    pub(crate) hand_written_structures: Vec<String>,
}

/// Derives the inventory from Vanilla's data.
pub(crate) fn build(pack: &Pack) -> Result<Inventory> {
    let biomes = pack.overworld_biomes()?;
    let (bottom, height) = pack.overworld_height()?;
    let height = ores::Height {
        bottom,
        top: bottom + height - 1,
    };
    let surface = surface::overworld(pack, &biomes)?;
    let mut placed = Walker::new(pack);
    let mut inventory = Inventory {
        minecraft: pack.version().to_owned(),
        ores: Vec::new(),
        ore_veins: surface.veins.clone(),
        biomes: BTreeMap::new(),
    };
    let mut feature_biomes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for biome in &biomes {
        let json = pack.json("worldgen/biome", biome)?;
        let mut natural: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut add = |block: &str, source: &str| {
            natural
                .entry(block.to_owned())
                .or_default()
                .insert(source.to_owned());
        };
        for block in surface.blocks.get(biome).into_iter().flatten() {
            add(block, SOURCE_SURFACE);
        }
        for block in AQUIFER_FLUIDS {
            add(block, SOURCE_AQUIFER);
        }
        for (step, id) in features(&json)? {
            let source = format!("{step}/{}", short(id));
            for block in placed.placed_feature(id)?.iter() {
                add(block, &source);
            }
            if id == FREEZE_FEATURE {
                for block in frozen_blocks(&json) {
                    add(block, &source);
                }
            }
            feature_biomes
                .entry(id.to_owned())
                .or_default()
                .insert(biome.clone());
        }
        let natural = natural
            .into_iter()
            .map(|(block, sources)| (block, sources.into_iter().collect()))
            .collect();
        inventory.biomes.insert(
            biome.clone(),
            BiomeInventory {
                natural,
                ..BiomeInventory::default()
            },
        );
    }
    add_structures(&mut placed, &biomes, &mut inventory)?;
    for (id, in_biomes) in &feature_biomes {
        let start = inventory.ores.len();
        ores::collect(pack, id, height, &mut inventory.ores)?;
        if in_biomes.len() < biomes.len() {
            for ore in &mut inventory.ores[start..] {
                ore.biomes = in_biomes.iter().cloned().collect();
            }
        }
    }
    Ok(inventory)
}

/// The placed features of a biome with their step names.
fn features(biome: &Value) -> Result<Vec<(&'static str, &str)>> {
    let mut out = Vec::new();
    let steps = biome["features"].as_array().into_iter().flatten();
    for (n, list) in steps.enumerate() {
        let step = STEPS
            .get(n)
            .ok_or_else(|| Error::new(format!("biome has {} feature steps", n + 1)))?;
        out.extend(
            list.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|id| (*step, id)),
        );
    }
    Ok(out)
}

/// The blocks [`FREEZE_FEATURE`] places in a biome: snow where it can get cold enough (high
/// up at most [`HIGHEST_TERRAIN`]), ice where water freezes at sea level.
fn frozen_blocks(biome: &Value) -> Vec<&'static str> {
    let frozen = biome["temperature_modifier"] == "frozen";
    let temperature = biome["temperature"].as_f64().unwrap_or(1.0);
    let coldest = temperature - (HIGHEST_TERRAIN - 80.0) * TEMPERATURE_DROP_PER_BLOCK;
    let mut blocks = Vec::new();
    if frozen || coldest < SNOW_TEMPERATURE {
        blocks.push("minecraft:snow");
    }
    if frozen || temperature < SNOW_TEMPERATURE {
        blocks.push("minecraft:ice");
    }
    blocks
}

/// Adds every structure to the biomes it can start in.
fn add_structures(
    placed: &mut Walker<'_>,
    biomes: &BTreeSet<String>,
    inventory: &mut Inventory,
) -> Result<()> {
    let pack = placed.pack();
    for id in pack.ids("worldgen/structure")? {
        let json = pack.json("worldgen/structure", &id)?;
        let in_biomes: BTreeSet<String> = match &json["biomes"] {
            Value::String(tag) if tag.starts_with('#') => pack.biome_tag(tag)?,
            Value::String(biome) => BTreeSet::from([biome.clone()]),
            list => list
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        };
        if in_biomes.is_disjoint(biomes) {
            continue;
        }
        let blocks = structures::blocks(placed, &json)?;
        let name = short(&id).to_owned();
        for biome in in_biomes.intersection(biomes) {
            let Some(entry) = inventory.biomes.get_mut(biome) else {
                continue;
            };
            entry.structures.push(name.clone());
            if blocks.hand_written {
                entry.hand_written_structures.push(name.clone());
            }
            for block in &blocks.blocks {
                if !entry.natural.contains_key(block) {
                    entry
                        .structure_only
                        .entry(block.clone())
                        .or_default()
                        .push(name.clone());
                }
            }
        }
    }
    Ok(())
}

/// A key without the `minecraft:` namespace.
pub(crate) fn short(key: &str) -> &str {
    key.strip_prefix("minecraft:").unwrap_or(key)
}
