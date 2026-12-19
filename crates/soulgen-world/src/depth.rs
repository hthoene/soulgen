//! The biome table's depth input: from which level it counts down to its cave biomes.
//!
//! Vanilla counts the depth from its `offset`, a smooth estimate of the ground that leaves out
//! the jagged peaks and strays from the ground by many blocks either way. Its cave biomes fill
//! the depths 0.1 to 0.95 (13 to 122 blocks below that level), the surface biome or the deep
//! dark the rest down to bedrock. Counted from SoulGen's ground, with about twice Vanilla's
//! relief, the far-inland cave biomes (dripstone, sulfur) and the mountain biomes never reached
//! bedrock or the deep iron veins. The level here follows only part of the relief above sea
//! level and sways with a broad noise, as Vanilla's offset does: some columns reach bedrock in
//! a cave biome, others keep their surface biome or the deep dark down there. It rises above
//! the ground only where the sway is highest, so cave biomes come up to the surface in rare
//! spots, as in Vanilla (the grass of sulfur caves, the clay under their water); everywhere
//! else the biomes at the surface stay as they are.

use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::mix64;
use soulgen_noise::{Fractal, FractalParams};

/// Blocks per unit of depth: Vanilla's depth rises by 1 every 128 blocks downwards.
pub const DEPTH_BLOCKS: f32 = 128.0;
/// The share of the relief above sea level the level follows.
const RELIEF: f32 = 0.5;
/// Blocks the level sways per unit of noise (about 30 blocks either way at the extremes):
/// a few percent of the dripstone and sulfur caves reach bedrock.
const SWAY_BLOCKS: f32 = 70.0;
/// Wavelength of the sway's largest octave, in blocks.
const SWAY_WAVELENGTH: f64 = 2048.0;
/// Octaves of the sway.
const SWAY_OCTAVES: u8 = 3;
/// Blocks of sway the level keeps below the ground: only the sway beyond lifts it above.
/// Cave biomes reach the surface where it lies 13 blocks above (about 2 % of the land).
const SURFACING_SWAY: f32 = 15.0;

/// The level from which the depth input counts, per column.
#[derive(Debug)]
pub(crate) struct CaveDepth {
    sea_level: f32,
    sway: Fractal,
}

impl CaveDepth {
    pub(crate) fn new(seed: WorldSeed, sea_level: i32) -> Self {
        let params = FractalParams {
            octaves: SWAY_OCTAVES,
            frequency: 1.0 / SWAY_WAVELENGTH,
            ..FractalParams::default()
        };
        Self {
            sea_level: crate::as_f32(sea_level),
            sway: Fractal::new(mix64(seed.derive("cave-depth")), params),
        }
    }

    /// The level of the column at `(x, z)` whose ground lies at `height`.
    pub(crate) fn level(&self, x: f64, z: f64, height: f32) -> f32 {
        let sway = crate::to_f32(self.sway.sample2(x, z)) * SWAY_BLOCKS;
        let ceiling = height + (sway - SURFACING_SWAY).max(0.0);
        (self.sea_level + (height - self.sea_level) * RELIEF + sway).min(ceiling)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level follows part of the relief, sways both ways and rises above the ground only
    /// by the sway beyond [`SURFACING_SWAY`].
    #[test]
    fn level_follows_part_of_the_relief_and_sways() {
        let depth = CaveDepth::new(WorldSeed::new(3), 63);
        let (mut below, mut above) = (0, 0);
        for i in 0..400 {
            let (x, z) = (f64::from(i) * 397.0, f64::from(i) * -211.0);
            let high = depth.level(x, z, 200.0);
            assert!(high < 180.0, "{high}");
            let low = depth.level(x, z, 70.0);
            assert!(low <= 70.0 + SWAY_BLOCKS - SURFACING_SWAY);
            below += i32::from(low < 63.0);
            above += i32::from(depth.level(x, z, 40.0) >= 40.0);
        }
        assert!(below > 20 && above > 20, "{below} {above}");
    }
}
