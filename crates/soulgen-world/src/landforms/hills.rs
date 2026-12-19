//! Hills: rolling hill country with rounded tops and broad valleys, between the flat land of
//! high erosion and the mountains of low erosion (Vanilla's erosion levels E2–E3), and the
//! rougher windswept hills of level E5.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::{Fractal, Warp};

use super::{Build, EROSION, LandformsConfig, Member, Site, between, stretched};

soulgen_config::options! {
    /// Hills.
    pub struct HillsOptions {
        /// Whether hills grow.
        pub enabled: bool = true;
        /// How much ground hills claim from their neighbours, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of the highest hills above their valleys, in blocks.
        pub height_blocks: f64 = 100.0, 4.0..=160.0;
        /// Distance between neighbouring hilltops, in blocks.
        pub size_blocks: f64 = 240.0, 64.0..=2048.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.hills;
    let size = options.size_blocks;
    Member::new(options.enabled, options.share, || Hills {
        rolls: at.fractal("landform.hills", 5, size),
        range: at.fractal("landform.hills.range", 2, size * 6.0),
        warp: at.warp("landform.hills.warp", size, 0.4),
        height: options.height_blocks,
    })
}

#[derive(Debug)]
struct Hills {
    rolls: Fractal,
    /// Where hills are higher or lower.
    range: Fractal,
    warp: Warp,
    height: f64,
}

impl Landform for Hills {
    fn name(&self) -> &'static str {
        "hills"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let rolling = between(site.erosion, EROSION[1], EROSION[3], 0.12);
        let windswept = between(site.erosion, EROSION[4], EROSION[5], 0.06);
        crate::to_f32(rolling.max(windswept) * site.land)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let rise = (0.5 + 0.6 * stretched(&self.rolls, x, z)).clamp(0.0, 1.0);
        let range = 0.65 + 0.35 * stretched(&self.range, at.x, at.z);
        let shape = 0.08 + 0.92 * rise * rise;
        crate::to_f32(self.height * shape * range * (0.4 + 0.6 * site.inland))
    }
}
