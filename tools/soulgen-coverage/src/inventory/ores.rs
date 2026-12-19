//! Vanilla's ore features as numbers: how often per chunk, how large, at which heights.
//!
//! These are the baselines SoulGen's ore settings are measured against (diamonds rarer than
//! Vanilla by default); the measured counts of a scanned world complete them.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::pack::Pack;

/// One ore feature of the Overworld's biomes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct OreFeature {
    /// The placed feature (`#<n>` marks the n-th ore of a sequence).
    pub(crate) feature: String,
    /// `ore` (blobs) or `scattered_ore` (single blocks around a point).
    pub(crate) kind: String,
    /// The blocks it places (stone and deepslate variants).
    pub(crate) blocks: Vec<String>,
    /// Blocks per attempt at most.
    pub(crate) size: u32,
    /// The chance that a block touching air is not placed.
    pub(crate) discard_on_air_exposure: f64,
    /// Attempts per chunk on average (counts times rarity).
    pub(crate) attempts_per_chunk: f64,
    /// The share of the attempts inside the world's height (the rest is lost).
    pub(crate) in_world: f64,
    /// The height distribution: `uniform` or `trapezoid` (peak in the middle).
    pub(crate) distribution: String,
    /// The lowest y of an attempt.
    pub(crate) min_y: i32,
    /// The highest y of an attempt.
    pub(crate) max_y: i32,
    /// The biomes that have it; empty when every Overworld biome has it.
    pub(crate) biomes: Vec<String>,
}

/// The Overworld's lowest y and the highest y (inclusive), the anchors' reference points.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Height {
    /// The lowest block row.
    pub(crate) bottom: i32,
    /// The highest block row.
    pub(crate) top: i32,
}

/// Adds the ore features the placed feature `id` contains to `out`.
pub(crate) fn collect(
    pack: &Pack,
    id: &str,
    height: Height,
    out: &mut Vec<OreFeature>,
) -> Result<()> {
    let placed = pack.json("worldgen/placed_feature", id)?;
    let mut found = Vec::new();
    walk(pack, &placed, &[], height, &mut found)?;
    let numbered = found.len() > 1;
    for (n, mut ore) in found.into_iter().enumerate() {
        ore.feature = if numbered {
            format!("{id}#{n}")
        } else {
            id.to_owned()
        };
        out.push(ore);
    }
    Ok(())
}

/// Walks a placed feature (`{"feature": ..., "placement": [...]}`) below `outer` placements.
fn walk(
    pack: &Pack,
    placed: &Value,
    outer: &[Value],
    height: Height,
    out: &mut Vec<OreFeature>,
) -> Result<()> {
    let mut placement = outer.to_vec();
    placement.extend(
        placed["placement"]
            .as_array()
            .into_iter()
            .flatten()
            .cloned(),
    );
    let feature = match &placed["feature"] {
        Value::String(id) => pack.json("worldgen/feature", id)?,
        inline => inline.clone(),
    };
    match feature["type"].as_str().unwrap_or_default() {
        kind @ ("minecraft:ore" | "minecraft:scattered_ore") => {
            out.push(ore(kind, &feature, &placement, height)?);
        }
        "minecraft:sequence" => {
            for entry in feature["features"].as_array().into_iter().flatten() {
                match entry {
                    Value::String(id) => {
                        let nested = pack.json("worldgen/placed_feature", id)?;
                        walk(pack, &nested, &placement, height, out)?;
                    }
                    nested => walk(pack, nested, &placement, height, out)?,
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn ore(kind: &str, feature: &Value, placement: &[Value], height: Height) -> Result<OreFeature> {
    let mut blocks: Vec<String> = feature["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|target| {
            let state = &target["state"];
            state.as_str().or_else(|| state["id"].as_str())
        })
        .map(str::to_owned)
        .collect();
    blocks.sort();
    blocks.dedup();
    let mut ore = OreFeature {
        feature: String::new(),
        kind: kind.trim_start_matches("minecraft:").to_owned(),
        blocks,
        size: feature["size"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or_default(),
        discard_on_air_exposure: feature["discard_chance_on_air_exposure"]
            .as_f64()
            .unwrap_or_default(),
        attempts_per_chunk: 1.0,
        in_world: 1.0,
        distribution: String::from("none"),
        min_y: height.bottom,
        max_y: height.top,
        biomes: Vec::new(),
    };
    for modifier in placement {
        match modifier["type"].as_str().unwrap_or_default() {
            "minecraft:count" => ore.attempts_per_chunk *= expected(&modifier["count"]),
            "minecraft:rarity_filter" => {
                let chance = modifier["chance"].as_f64().unwrap_or(1.0);
                ore.attempts_per_chunk /= chance.max(1.0);
            }
            "minecraft:height_range" => {
                let range = &modifier["height"];
                range["type"]
                    .as_str()
                    .unwrap_or("minecraft:uniform")
                    .trim_start_matches("minecraft:")
                    .clone_into(&mut ore.distribution);
                ore.min_y = anchor(&range["min_inclusive"], height)?;
                ore.max_y = anchor(&range["max_inclusive"], height)?;
                let plateau = range["plateau"].as_i64().unwrap_or_default();
                let trapezoid = ore.distribution == "trapezoid";
                ore.in_world = in_world(ore.min_y, ore.max_y, trapezoid.then_some(plateau), height);
            }
            _ => {}
        }
    }
    Ok(ore)
}

/// The share of heights in `min..=max` inside the world. `plateau` is given for a trapezoid
/// distribution: Vanilla's `TrapezoidHeight` adds two uniform numbers, `0..=range - slope` and
/// `0..=slope` with `slope = (range - plateau) / 2`; otherwise the heights are uniform.
fn in_world(min: i32, max: i32, plateau: Option<i64>, height: Height) -> f64 {
    let (min, max) = (i64::from(min), i64::from(max));
    let (bottom, top) = (i64::from(height.bottom), i64::from(height.top));
    let range = max - min;
    if range < 0 {
        return f64::from(u8::from((bottom..=top).contains(&min)));
    }
    // Uniform: one part `0..=range`, nothing added.
    let (first, slope) = match plateau {
        Some(plateau) if plateau < range => {
            let slope = (range - plateau) / 2;
            (range - slope, slope)
        }
        _ => (range, 0),
    };
    let mut inside = 0i64;
    for a in 0..=first {
        // The `b` in `0..=slope` with `min + a + b` in `bottom..=top`.
        let low = (bottom - min - a).max(0);
        let high = (top - min - a).min(slope);
        inside += (high - low + 1).max(0);
    }
    share(inside, (first + 1) * (slope + 1))
}

/// `part / whole` of two small counts.
#[expect(
    clippy::cast_precision_loss,
    reason = "height counts stay far below 2^52"
)]
fn share(part: i64, whole: i64) -> f64 {
    part as f64 / whole.max(1) as f64
}

/// The expected value of an int provider (a number or `{"type": ..., ...}`).
fn expected(provider: &Value) -> f64 {
    if let Some(n) = provider.as_f64() {
        return n;
    }
    let field = |key: &str| provider[key].as_f64();
    match provider["type"].as_str().unwrap_or_default() {
        "minecraft:constant" => field("value").unwrap_or_default(),
        "minecraft:weighted_list" => {
            let entries = provider["distribution"].as_array().into_iter().flatten();
            let (sum, weights) = entries.fold((0.0, 0.0), |(sum, weights), entry| {
                let weight = entry["weight"].as_f64().unwrap_or_default();
                (sum + weight * expected(&entry["data"]), weights + weight)
            });
            if weights > 0.0 { sum / weights } else { 0.0 }
        }
        // Uniform and every other bounded provider: the middle of its range.
        _ => match (field("min_inclusive"), field("max_inclusive")) {
            (Some(min), Some(max)) => f64::midpoint(min, max),
            _ => expected(&provider["source"]),
        },
    }
}

/// The y of a vertical anchor.
fn anchor(anchor: &Value, height: Height) -> Result<i32> {
    let object: &Map<String, Value> = anchor
        .as_object()
        .ok_or_else(|| Error::new(format!("vertical anchor {anchor}")))?;
    let (kind, offset) = object
        .iter()
        .next()
        .ok_or_else(|| Error::new("empty vertical anchor"))?;
    let offset = offset
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| Error::new(format!("vertical anchor {anchor}")))?;
    match kind.as_str() {
        "absolute" => Ok(offset),
        "above_bottom" => Ok(height.bottom + offset),
        "below_top" => Ok(height.top - offset),
        other => Err(Error::new(format!("vertical anchor kind {other:?}"))),
    }
}
