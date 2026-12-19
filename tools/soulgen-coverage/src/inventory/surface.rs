//! The blocks the Overworld's material rules (Vanilla's surface rules) can place, per biome.
//!
//! The rules are a tree of sequences (first match wins), conditions and block results. Only
//! biome conditions are evaluated: every other condition (height, noise, depth, water) may
//! hold somewhere, so a block behind it counts as possible. A sequence entry that always
//! places a block for some biomes hides the later entries from those biomes.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::placed::Blocks;
use crate::error::{Error, Result};
use crate::pack::Pack;

/// A set of biome keys.
type Biomes = BTreeSet<String>;

/// The terracotta colours of the badlands bands (`bandlands` rule; Vanilla's code fixes them).
const BAND_BLOCKS: &[&str] = &[
    "minecraft:brown_terracotta",
    "minecraft:light_gray_terracotta",
    "minecraft:orange_terracotta",
    "minecraft:red_terracotta",
    "minecraft:terracotta",
    "minecraft:white_terracotta",
    "minecraft:yellow_terracotta",
];

/// A noise-shaped ore vein of the material rules.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct OreVein {
    /// The rule that places it, e.g. `minecraft:overworld/copper_ore_vein`.
    pub(crate) rule: String,
    /// The ore inside the vein.
    pub(crate) ore_block: String,
    /// The raw ore block that sometimes replaces the ore.
    pub(crate) raw_ore_block: String,
    /// The chance of the raw ore block per ore block.
    pub(crate) raw_ore_chance: f64,
    /// The stone that fills the vein around the ores.
    pub(crate) filler_block: String,
}

/// What the material rules can place.
#[derive(Debug, Default)]
pub(crate) struct Surface {
    /// Per biome, the blocks.
    pub(crate) blocks: BTreeMap<String, Blocks>,
    /// The ore veins.
    pub(crate) veins: Vec<OreVein>,
}

/// Evaluates the Overworld's material rules for `biomes`.
pub(crate) fn overworld(pack: &Pack, biomes: &Biomes) -> Result<Surface> {
    let settings = pack.json("worldgen/noise_settings", "minecraft:overworld")?;
    let root = settings["material_rule"].clone();
    let mut walk = Walk {
        pack,
        all: biomes,
        surface: Surface::default(),
    };
    walk.rule(&root, "minecraft:overworld", biomes)?;
    Ok(walk.surface)
}

/// The outcome of a condition for the walk.
enum Condition {
    /// True exactly in these biomes.
    Biomes(Biomes),
    /// Depends on more than the biome: may hold anywhere.
    Other,
}

struct Walk<'a> {
    pack: &'a Pack,
    all: &'a Biomes,
    surface: Surface,
}

impl Walk<'_> {
    /// Adds what `rule` places in `biomes`; returns the biomes for which it always places a
    /// block. `name` is the rule's reference, if it has one, for errors and veins.
    fn rule(&mut self, rule: &Value, name: &str, biomes: &Biomes) -> Result<Biomes> {
        if biomes.is_empty() {
            return Ok(Biomes::new());
        }
        if let Some(reference) = rule.as_str() {
            let rule = self.pack.json("worldgen/material_rule", reference)?;
            return self.rule(&rule, reference, biomes);
        }
        match rule["type"].as_str().unwrap_or_default() {
            "minecraft:block" => {
                let block = state_name(&rule["result_state"])
                    .ok_or_else(|| Error::new(format!("material rule {name}: no result state")))?;
                self.add(biomes, &[block]);
                Ok(biomes.clone())
            }
            "minecraft:bandlands" => {
                self.add(biomes, BAND_BLOCKS);
                Ok(biomes.clone())
            }
            "minecraft:ore_vein" => {
                let vein = ore_vein(rule, name)?;
                let blocks = [&vein.ore_block, &vein.raw_ore_block, &vein.filler_block];
                self.add(biomes, &blocks.map(String::as_str));
                self.surface.veins.push(vein);
                Ok(Biomes::new())
            }
            "minecraft:sequence" => {
                let mut remaining = biomes.clone();
                let mut covered = Biomes::new();
                for entry in rule["sequence"].as_array().into_iter().flatten() {
                    let always = self.rule(entry, name, &remaining)?;
                    remaining.retain(|biome| !always.contains(biome));
                    covered.extend(always);
                }
                Ok(covered)
            }
            "minecraft:condition" => match self.condition(&rule["if_true"])? {
                Condition::Biomes(only) => {
                    let inside = biomes.intersection(&only).cloned().collect();
                    self.rule(&rule["then_run"], name, &inside)
                }
                Condition::Other => {
                    self.rule(&rule["then_run"], name, biomes)?;
                    Ok(Biomes::new())
                }
            },
            other => Err(Error::new(format!(
                "material rule {name}: unknown type {other:?}"
            ))),
        }
    }

    fn condition(&self, condition: &Value) -> Result<Condition> {
        if let Some(reference) = condition.as_str() {
            let condition = self.pack.json("worldgen/material_condition", reference)?;
            return self.condition(&condition);
        }
        match condition["type"].as_str().unwrap_or_default() {
            "minecraft:biome" => {
                let mut biomes = Biomes::new();
                let entries = match &condition["biome_is"] {
                    Value::Array(entries) => entries.iter().collect(),
                    single => vec![single],
                };
                for entry in entries.into_iter().filter_map(Value::as_str) {
                    match entry.strip_prefix('#') {
                        Some(tag) => biomes.extend(self.pack.biome_tag(tag)?),
                        None => {
                            biomes.insert(entry.to_owned());
                        }
                    }
                }
                Ok(Condition::Biomes(biomes))
            }
            "minecraft:not" => Ok(match self.condition(&condition["invert"])? {
                Condition::Biomes(inner) => {
                    Condition::Biomes(self.all.difference(&inner).cloned().collect())
                }
                Condition::Other => Condition::Other,
            }),
            _ => Ok(Condition::Other),
        }
    }

    fn add(&mut self, biomes: &Biomes, blocks: &[&str]) {
        for biome in biomes {
            let set = self.surface.blocks.entry(biome.clone()).or_default();
            set.extend(blocks.iter().map(|&block| block.to_owned()));
        }
    }
}

/// The block of a state: a key, `{"id": key, ...}` or `{"Name": key, ...}`.
fn state_name(state: &Value) -> Option<&str> {
    state
        .as_str()
        .or_else(|| state["id"].as_str())
        .or_else(|| state["Name"].as_str())
}

fn ore_vein(rule: &Value, name: &str) -> Result<OreVein> {
    let block = |key: &str| {
        state_name(&rule[key])
            .map(str::to_owned)
            .ok_or_else(|| Error::new(format!("ore vein {name}: no {key:?}")))
    };
    Ok(OreVein {
        rule: name.to_owned(),
        ore_block: block("ore_block")?,
        raw_ore_block: block("raw_ore_block")?,
        raw_ore_chance: rule["raw_ore_chance"].as_f64().unwrap_or_default(),
        filler_block: block("filler_block")?,
    })
}
