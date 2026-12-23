//! The biomes of lowlands: what Vanilla's biome table chooses on flat, dry, inland ground.
//!
//! Only the host knows a column's biome while it generates; the spawn finder needs to know
//! before any chunk exists which trees will grow. This reads the grassland and forest cells
//! off the table's inland levels. Slopes, peaks, shores, swamps, badlands and jungles are not
//! known here.

use soulgen_core::field::ClimateSample;

use super::glades::{
    CONTINENTALNESS_LEVELS, EROSION_LEVELS, HUMIDITY_LEVELS, TEMPERATURE_LEVELS, level,
};

/// The biomes [`lowland`] knows: the first [`OPEN`] are open land with hardly any trees.
pub(crate) const LOWLANDS: [&str; 16] = [
    "minecraft:snowy_plains",
    "minecraft:plains",
    "minecraft:sunflower_plains",
    "minecraft:savanna",
    "minecraft:desert",
    "minecraft:meadow",
    "minecraft:snowy_taiga",
    "minecraft:taiga",
    "minecraft:old_growth_spruce_taiga",
    "minecraft:old_growth_pine_taiga",
    "minecraft:dappled_forest",
    "minecraft:forest",
    "minecraft:flower_forest",
    "minecraft:birch_forest",
    "minecraft:old_growth_birch_forest",
    "minecraft:dark_forest",
];
/// How many of [`LOWLANDS`] are open land.
pub(crate) const OPEN: usize = 6;

/// Borders of the zones of the ridges input's magnitude, and the slice of Vanilla's table each
/// uses: low 0, mid 1, high 2, peaks 3. Beyond the peaks the land falls again.
const RIDGES: [f32; 5] = [0.2666, 0.4, 0.5666, 0.7666, 0.9333];
const SLICES: [usize; 6] = [0, 1, 2, 3, 2, 1];

/// The lowland biome, as an index into [`LOWLANDS`], Vanilla's table chooses on the ground at
/// climate `c`; `None` for every other biome.
pub(crate) fn lowland(c: &ClimateSample) -> Option<usize> {
    let temperature = level(c.temperature, &TEMPERATURE_LEVELS);
    let humidity = level(c.humidity, &HUMIDITY_LEVELS);
    let inland = level(c.continentalness, &CONTINENTALNESS_LEVELS);
    let ridges = *SLICES.get(level(c.ridges.abs(), &RIDGES))?;
    let variant = c.ridges >= 0.0;
    if inland == 0 {
        return None;
    }
    let erosion = level(c.erosion, &EROSION_LEVELS);
    let plateau = match erosion {
        2 => inland > 1 && inland + ridges > 3,
        3 => inland == 3 && ridges > 1,
        4 => false,
        5 if inland == 1 && ridges < 3 && !(variant && temperature > 1) => false,
        5 if inland > 1 && ridges == 0 => false,
        6 if temperature == 0 || ridges > 1 => false,
        _ => return None,
    };
    let biome = if plateau {
        match (temperature, humidity, variant) {
            (0, 1 | 2, _) | (0, 0, false) => "snowy_plains",
            (0, 3 | 4, _) => "snowy_taiga",
            (1, 0, false) | (1, 1, _) | (2, 0..=3, false) => "meadow",
            _ => return None,
        }
    } else {
        match (temperature, humidity, variant) {
            (0, 1, _) | (0, 0 | 2, false) => "snowy_plains",
            (0, 2, true) | (0, 3, _) => "snowy_taiga",
            (0, 4, _) | (1, 3, _) => "taiga",
            (1, 0, true) => "dappled_forest",
            (1, 0, false) | (1 | 2, 1, _) | (3, 2, true) => "plains",
            (1 | 2, 2, _) | (3, 2, false) => "forest",
            (1, 4, false) => "old_growth_spruce_taiga",
            (1, 4, true) => "old_growth_pine_taiga",
            (2, 0, false) => "flower_forest",
            (2, 0, true) => "sunflower_plains",
            (2, 3, false) => "birch_forest",
            (2, 3, true) => "old_growth_birch_forest",
            (2, 4, _) => "dark_forest",
            (3, 0 | 1, _) => "savanna",
            (4, ..) if erosion > 3 => "desert",
            _ => return None,
        }
    };
    LOWLANDS
        .iter()
        .position(|l| l.strip_prefix("minecraft:") == Some(biome))
}
