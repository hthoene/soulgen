//! Dune seas: the sand seas of the Sahara and the Rub' al Khali. Long dune ridges stand across
//! one wind direction in the flat land of hot deserts (Vanilla's deserts, erosion above level
//! E3, where badlands' mesas do not grow): a gentle windward slope, a sharp crest and a steep
//! slip face, crests bending and breaking into segments, flat corridors between.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::hash::unit;
use soulgen_noise::{Fractal, Warp};

use super::{Build, EROSION, HOT, LandformsConfig, Member, Site, above, smoothstep, stretched};

soulgen_config::options! {
    /// Dune seas.
    pub struct DunesOptions {
        /// Whether dune seas grow.
        pub enabled: bool = true;
        /// How much ground dune seas claim from the plains of hot deserts, as a factor on their
        /// weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of the tallest dunes above the corridors between them, in blocks.
        pub height_blocks: f64 = 30.0, 4.0..=64.0;
        /// Distance between neighbouring dune crests, in blocks.
        pub spacing_blocks: f64 = 150.0, 32.0..=1024.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.dunes;
    let spacing = options.spacing_blocks;
    let wind = unit(at.seed.derive("landform.dunes.wind")) * std::f64::consts::TAU;
    Member::new(options.enabled, options.share, || Dunes {
        crests: at.fractal("landform.dunes.crests", 3, spacing * 3.0),
        heights: at.fractal("landform.dunes.heights", 3, spacing * 2.5),
        occurrence: at.fractal("landform.dunes.occurrence", 3, 4000.0),
        warp: at.warp("landform.dunes.warp", spacing * 5.0, 0.35),
        wind: (wind.cos(), wind.sin()),
        spacing: at.blocks(spacing),
        height: options.height_blocks,
    })
}

#[derive(Debug)]
struct Dunes {
    /// Bends and offsets along the crests.
    crests: Fractal,
    /// Where crests are tall or break off.
    heights: Fractal,
    /// Which hot flat land is a dune sea: the big deserts, not every patch of sand.
    occurrence: Fractal,
    /// Bends whole dune fields.
    warp: Warp,
    /// The wind's direction, one per world: crests stand across it.
    wind: (f64, f64),
    spacing: f64,
    height: f64,
}

/// Share of a dune's width that is its steep slip face.
const SLIP_FACE: f64 = 0.24;

impl Dunes {
    /// How fully the column belongs to a dune sea, `0..=1`.
    fn presence(&self, at: &ColumnContext, site: &Site) -> f64 {
        let hot = above(site.temperature, HOT, 0.1);
        let flat = above(site.erosion, EROSION[3], 0.12);
        let occurs = above(stretched(&self.occurrence, at.x, at.z), -0.3, 0.3);
        let inland = above(site.inland, 0.2, 0.1);
        hot * flat * occurs * inland * site.land
    }
}

impl Landform for Dunes {
    fn name(&self) -> &'static str {
        "dunes"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        crate::to_f32(2.0 * self.presence(at, &Site::of(at)))
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let along_wind = x * self.wind.0 + z * self.wind.1;
        let phase = along_wind / self.spacing + 0.6 * stretched(&self.crests, x, z);
        let t = phase - phase.floor();
        // Rising gently to a sharp crest, then the slip face down to the corridor.
        let dune = if t < 1.0 - SLIP_FACE {
            let w = t / (1.0 - SLIP_FACE);
            w * w * (2.0 - w) * 0.5 + 0.5 * w
        } else {
            1.0 - smoothstep(1.0 - SLIP_FACE, 1.0, t)
        };
        let tall = (0.55 + 0.7 * stretched(&self.heights, at.x, at.z)).clamp(0.15, 1.0);
        // Smaller towards the edge of the sea: no wall where the weight changes.
        let height = self.height * tall * smoothstep(0.0, 0.5, self.presence(at, &site));
        crate::to_f32(height * dune)
    }
}
