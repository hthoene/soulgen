//! The blocks Vanilla's structures place.
//!
//! Jigsaw structures are read from their template pools and templates; template structures
//! without pools (igloo, shipwreck, ruins, portals, mansion) from all templates of their folder.
//! Structures built by Vanilla's code alone have no data: [`code_blocks`] lists their blocks by
//! hand (approximate; marked as such in the inventory document).

use std::collections::BTreeSet;
use std::fs;

use serde_json::Value;

use super::placed::{Blocks, Walker};
use crate::error::{Error, Result};

/// A structure's blocks and whether part of them come from the hand-written lists.
#[derive(Debug, Default)]
pub(crate) struct StructureBlocks {
    /// The blocks.
    pub(crate) blocks: Blocks,
    /// Whether [`code_blocks`] contributed.
    pub(crate) hand_written: bool,
}

/// The template folders of structure types that place templates without pools.
fn template_folder(kind: &str) -> Option<&'static str> {
    match kind {
        "minecraft:igloo" => Some("igloo"),
        "minecraft:ocean_ruin" => Some("underwater_ruin"),
        "minecraft:ruined_portal" => Some("ruined_portal"),
        "minecraft:shipwreck" => Some("shipwreck"),
        "minecraft:woodland_mansion" => Some("woodland_mansion"),
        _ => None,
    }
}

/// The blocks ruined portals add to their templates (aged with the block age processor,
/// overgrown, lava and netherrack around them).
const RUINED_PORTAL: &[&str] = &[
    "minecraft:crying_obsidian",
    "minecraft:jungle_leaves",
    "minecraft:lava",
    "minecraft:magma_block",
    "minecraft:mossy_stone_brick_slab",
    "minecraft:mossy_stone_brick_stairs",
    "minecraft:mossy_stone_brick_wall",
    "minecraft:mossy_stone_bricks",
    "minecraft:netherrack",
    "minecraft:obsidian",
    "minecraft:vine",
];

/// The blocks of the desert pyramid.
const DESERT_PYRAMID: &[&str] = &[
    "minecraft:blue_terracotta",
    "minecraft:chest",
    "minecraft:chiseled_sandstone",
    "minecraft:cut_sandstone",
    "minecraft:orange_terracotta",
    "minecraft:sandstone",
    "minecraft:sandstone_slab",
    "minecraft:sandstone_stairs",
    "minecraft:stone_pressure_plate",
    "minecraft:suspicious_sand",
    "minecraft:tnt",
];

/// The blocks of the jungle temple.
const JUNGLE_TEMPLE: &[&str] = &[
    "minecraft:chest",
    "minecraft:chiseled_stone_bricks",
    "minecraft:cobblestone",
    "minecraft:cobblestone_stairs",
    "minecraft:dispenser",
    "minecraft:lever",
    "minecraft:mossy_cobblestone",
    "minecraft:redstone_wire",
    "minecraft:repeater",
    "minecraft:sticky_piston",
    "minecraft:tripwire",
    "minecraft:tripwire_hook",
    "minecraft:vine",
];

/// The blocks of the stronghold.
const STRONGHOLD: &[&str] = &[
    "minecraft:bookshelf",
    "minecraft:chest",
    "minecraft:cobblestone",
    "minecraft:cracked_stone_bricks",
    "minecraft:end_portal_frame",
    "minecraft:infested_cracked_stone_bricks",
    "minecraft:infested_mossy_stone_bricks",
    "minecraft:infested_stone_bricks",
    "minecraft:iron_bars",
    "minecraft:iron_door",
    "minecraft:ladder",
    "minecraft:lava",
    "minecraft:mossy_stone_bricks",
    "minecraft:oak_door",
    "minecraft:oak_fence",
    "minecraft:oak_planks",
    "minecraft:smooth_stone_slab",
    "minecraft:spawner",
    "minecraft:stone_brick_stairs",
    "minecraft:stone_bricks",
    "minecraft:stone_button",
    "minecraft:torch",
    "minecraft:wall_torch",
    "minecraft:water",
];

/// The blocks of structure types whose pieces Vanilla's code builds (or changes) block by block.
fn code_blocks(kind: &str, structure: &Value) -> &'static [&'static str] {
    match kind {
        "minecraft:buried_treasure" => &["minecraft:chest"],
        "minecraft:desert_pyramid" => DESERT_PYRAMID,
        "minecraft:jungle_temple" => JUNGLE_TEMPLE,
        "minecraft:mineshaft" if structure["mineshaft_type"] == "mesa" => &[
            "minecraft:cobweb",
            "minecraft:dark_oak_fence",
            "minecraft:dark_oak_log",
            "minecraft:dark_oak_planks",
            "minecraft:rail",
            "minecraft:spawner",
            "minecraft:wall_torch",
        ],
        "minecraft:mineshaft" => &[
            "minecraft:cobweb",
            "minecraft:oak_fence",
            "minecraft:oak_log",
            "minecraft:oak_planks",
            "minecraft:rail",
            "minecraft:spawner",
            "minecraft:wall_torch",
        ],
        "minecraft:ocean_monument" => &[
            "minecraft:dark_prismarine",
            "minecraft:gold_block",
            "minecraft:prismarine",
            "minecraft:prismarine_bricks",
            "minecraft:sea_lantern",
            "minecraft:wet_sponge",
        ],
        "minecraft:ocean_ruin" => &["minecraft:suspicious_gravel", "minecraft:suspicious_sand"],
        "minecraft:ruined_portal" => RUINED_PORTAL,
        "minecraft:stronghold" => STRONGHOLD,
        "minecraft:swamp_hut" => &[
            "minecraft:cauldron",
            "minecraft:crafting_table",
            "minecraft:oak_fence",
            "minecraft:oak_log",
            "minecraft:potted_red_mushroom",
            "minecraft:spruce_planks",
            "minecraft:spruce_stairs",
        ],
        _ => &[],
    }
}

/// The blocks of the structure `structure` (its JSON).
pub(crate) fn blocks(placed: &mut Walker<'_>, structure: &Value) -> Result<StructureBlocks> {
    let kind = structure["type"].as_str().unwrap_or_default();
    let mut out = StructureBlocks::default();
    if kind == "minecraft:jigsaw" {
        let start = structure["start_pool"]
            .as_str()
            .ok_or_else(|| Error::new("jigsaw structure without start pool"))?;
        // Jigsaw blocks may name aliases the structure binds to pools.
        let mut starts = vec![start.to_owned()];
        aliased_pools(&structure["pool_aliases"], &mut starts);
        jigsaw(placed, starts, &mut out.blocks)?;
    }
    if let Some(folder) = template_folder(kind) {
        for id in template_ids(placed, folder)? {
            out.blocks
                .extend(placed.template(&id)?.blocks.iter().cloned());
        }
    }
    let hand = code_blocks(kind, structure);
    out.hand_written = !hand.is_empty();
    out.blocks
        .extend(hand.iter().map(|&block| block.to_owned()));
    Ok(out)
}

/// Adds every pool id among the strings of a structure's `pool_aliases`.
fn aliased_pools(aliases: &Value, out: &mut Vec<String>) {
    match aliases {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| aliased_pools(item, out)),
        Value::Object(object) => object.values().for_each(|item| aliased_pools(item, out)),
        _ => {}
    }
}

/// Adds the blocks of every template, processor and feature the pools reachable from `starts`
/// place. Names that are no pool (alias names, the aliases' types) are skipped.
fn jigsaw(placed: &mut Walker<'_>, starts: Vec<String>, out: &mut Blocks) -> Result<()> {
    let mut pending = starts;
    let mut seen = BTreeSet::new();
    while let Some(pool) = pending.pop() {
        if !seen.insert(pool.clone())
            || pool == "minecraft:empty"
            || !placed.pack().has("worldgen/template_pool", &pool)
        {
            continue;
        }
        let json = placed.pack().json("worldgen/template_pool", &pool)?;
        if let Some(fallback) = json["fallback"].as_str() {
            pending.push(fallback.to_owned());
        }
        for entry in json["elements"].as_array().into_iter().flatten() {
            element(placed, &entry["element"], out, &mut pending)?;
        }
    }
    Ok(())
}

/// Adds the blocks of a pool element; queues the pools its templates continue with.
fn element(
    placed: &mut Walker<'_>,
    element: &Value,
    out: &mut Blocks,
    pending: &mut Vec<String>,
) -> Result<()> {
    match element["element_type"].as_str().unwrap_or_default() {
        "minecraft:single_pool_element" | "minecraft:legacy_single_pool_element" => {
            if let Some(location) = element["location"].as_str() {
                let template = placed.template(location)?;
                out.extend(template.blocks.iter().cloned());
                pending.extend(template.pools.iter().cloned());
            }
            match &element["processors"] {
                Value::String(id) => out.extend(placed.processor_list(id)?.iter().cloned()),
                inline => placed.walk(inline, None, &serde_json::Map::new(), out)?,
            }
        }
        "minecraft:list_pool_element" => {
            for nested in element["elements"].as_array().into_iter().flatten() {
                self::element(placed, nested, out, pending)?;
            }
        }
        "minecraft:feature_pool_element" => {
            if let Some(feature) = element["feature"].as_str() {
                out.extend(placed.placed_feature(feature)?.iter().cloned());
            }
        }
        _ => {}
    }
    Ok(())
}

/// The ids of every template in the structure folder `folder`.
fn template_ids(placed: &Walker<'_>, folder: &str) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(relative) = pending.pop() {
        let dir = placed.pack().structure_dir().join(&relative);
        for entry in fs::read_dir(&dir).map_err(|e| Error::at(&dir, e))? {
            let path = entry.map_err(|e| Error::at(&dir, e))?.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if path.is_dir() {
                pending.push(format!("{relative}/{name}"));
            } else if let Some(stem) = name.strip_suffix(".nbt") {
                ids.push(format!("minecraft:{relative}/{stem}"));
            }
        }
    }
    ids.sort();
    Ok(ids)
}
