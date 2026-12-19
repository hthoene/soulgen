//! Landforms: the shapes of land (plains, hills, mountains, plateaus, canyons, ...) as
//! pluggable modules blended by weight.
//!
//! [`Plains`] and [`Mountains`] are placeholders until ROADMAP W3, chosen by erosion like
//! Vanilla's terrain: enough for field previews.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::{Fractal, FractalParams};

/// How far inland a column is, `0..=1`: 0 at the coast and in the ocean, 1 well inland.
fn inland(at: &ColumnContext) -> f32 {
    ((at.continent.continentalness + 0.11) / 0.4).clamp(0.0, 1.0)
}

/// Gentle rolling land; under the sea, an uneven floor.
#[derive(Debug)]
pub(crate) struct Plains {
    roll: Fractal,
}

impl Plains {
    pub(crate) fn new(seed: WorldSeed) -> Self {
        let params = FractalParams {
            octaves: 5,
            frequency: 1.0 / 320.0,
            ..FractalParams::default()
        };
        Self {
            roll: Fractal::new(seed.derive("landform.plains"), params),
        }
    }
}

impl Landform for Plains {
    fn name(&self) -> &'static str {
        "plains"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        smoothstep(-0.4, 0.3, at.climate.erosion)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        crate::to_f32(self.roll.sample2(at.x, at.z)) * (6.0 + 10.0 * inland(at))
    }
}

/// Ridged mountains where erosion is low, rising with distance from the coast.
#[derive(Debug)]
pub(crate) struct Mountains {
    ridges: Fractal,
}

impl Mountains {
    pub(crate) fn new(seed: WorldSeed) -> Self {
        let params = FractalParams {
            octaves: 6,
            frequency: 1.0 / 640.0,
            ..FractalParams::default()
        };
        Self {
            ridges: Fractal::new(seed.derive("landform.mountains"), params),
        }
    }
}

impl Landform for Mountains {
    fn name(&self) -> &'static str {
        "mountains"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        1.0 - smoothstep(-0.4, 0.3, at.climate.erosion)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let ridge = crate::to_f32(self.ridges.ridged2(at.x, at.z));
        ridge * ridge * 170.0 * inland(at)
    }
}

/// 0 below `edge0`, 1 above `edge1`, smooth between.
fn smoothstep(edge0: f32, edge1: f32, v: f32) -> f32 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
