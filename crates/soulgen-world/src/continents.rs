//! Continents and ocean basins: where land is, how high it rises at large scale, coasts,
//! shelves and deep ocean. Finite continents give every river a coast to drain to.
//!
//! [`NoiseContinents`] is a placeholder until the continent cells of ROADMAP W1: warped fractal
//! noise for continentalness and a fixed profile from it to the base height, enough for field
//! previews.

use soulgen_core::role::{ContinentSample, Continents};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::{Fractal, FractalParams, Warp};

/// Base height above (or below) sea level by continentalness: deep ocean floor, ocean, the
/// shelf rising to the coast, lowlands, highlands.
const PROFILE: [(f32, f32); 7] = [
    (-1.0, -45.0),
    (-0.45, -38.0),
    (-0.19, -14.0),
    (-0.11, 1.0),
    (0.03, 4.0),
    (0.3, 18.0),
    (1.0, 56.0),
];

/// Placeholder continents: warped fractal continentalness.
#[derive(Debug)]
pub(crate) struct NoiseContinents {
    shape: Fractal,
    warp: Warp,
    sea_level: f32,
}

impl NoiseContinents {
    pub(crate) fn new(seed: WorldSeed, sea_level: i32) -> Self {
        let seed = seed.derive("continents");
        let shape = FractalParams {
            octaves: 7,
            frequency: 1.0 / 3072.0,
            ..FractalParams::default()
        };
        let warp = FractalParams {
            octaves: 3,
            frequency: 1.0 / 1536.0,
            ..FractalParams::default()
        };
        Self {
            shape: Fractal::new(seed, shape),
            warp: Warp::new(seed ^ 1, warp, 384.0),
            sea_level: crate::as_f32(sea_level),
        }
    }
}

impl Continents for NoiseContinents {
    fn sample(&self, x: f64, z: f64) -> ContinentSample {
        let (wx, wz) = self.warp.warp2(x, z);
        let c = crate::to_f32(self.shape.sample2(wx, wz) * 2.4 + 0.05).clamp(-1.0, 1.0);
        ContinentSample {
            continentalness: c,
            base_height: self.sea_level + profile(c),
        }
    }
}

/// [`PROFILE`] at continentalness `c`, linear between its points.
fn profile(c: f32) -> f32 {
    let i = PROFILE
        .iter()
        .position(|(at, _)| *at > c)
        .unwrap_or(PROFILE.len() - 1)
        .max(1);
    let ((c0, h0), (c1, h1)) = (PROFILE[i - 1], PROFILE[i]);
    h0 + (h1 - h0) * ((c - c0) / (c1 - c0)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_puts_oceans_below_and_inland_above_sea_level() {
        assert!(profile(-0.5) < -30.0);
        assert!(profile(-0.15) < 0.0);
        assert!(profile(0.0) > 0.0);
        assert_eq!(profile(1.0), 56.0);
        assert_eq!(profile(-2.0), -45.0);
    }
}
