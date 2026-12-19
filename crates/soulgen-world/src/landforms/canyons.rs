//! Canyons: raised land cut by deep, winding gorges with stepped walls and side canyons, like
//! the Grand Canyon, in warm, dry land (Vanilla's deserts, savannas and badlands) of middle
//! erosion. The canyon floors lie at the height of the land around the raised table, where the
//! rivers will run.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::{Fractal, Warp};

use super::{
    Build, EROSION, LandformsConfig, Member, Site, WARM, above, below, between, rhythm, smoothstep,
    stretched, terrace,
};

soulgen_config::options! {
    /// Canyons.
    pub struct CanyonsOptions {
        /// Whether canyons grow.
        pub enabled: bool = true;
        /// How much ground canyons claim from their neighbours, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Depth of the main canyons below the table they cut, in blocks.
        pub depth_blocks: f64 = 80.0, 8.0..=160.0;
        /// Width of the main canyons at the top, in blocks.
        pub width_blocks: f64 = 90.0, 16.0..=400.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.canyons;
    let width = options.width_blocks;
    Member::new(options.enabled, options.share, || Canyons {
        main: at.fractal("landform.canyons", 4, width * 9.0),
        side: at.fractal("landform.canyons.side", 4, width * 3.5),
        table: at.fractal("landform.canyons.table", 3, width * 4.0),
        warp: at.warp("landform.canyons.warp", width * 6.0, 0.35),
        rhythm: at.fractal("landform.canyons.rhythm", 1, width * 12.0),
        depth: options.depth_blocks,
    })
}

#[derive(Debug)]
struct Canyons {
    /// The main canyons follow where this crosses 0.
    main: Fractal,
    /// Side canyons, narrower and shallower.
    side: Fractal,
    /// Gentle relief of the table.
    table: Fractal,
    warp: Warp,
    /// Varies the heights of the wall's steps.
    rhythm: Fractal,
    depth: f64,
}

/// Half the width of a main canyon at the top, in units of the noise it follows.
const MAIN_WIDTH: f64 = 0.16;

impl Landform for Canyons {
    fn name(&self) -> &'static str {
        "canyons"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let warm = above(site.temperature, WARM, 0.12);
        let dry = below(site.humidity, 0.0, 0.15);
        let middle = between(site.erosion, EROSION[2], EROSION[4], 0.1);
        crate::to_f32(warm * dry * middle * site.land)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let main = stretched(&self.main, x, z).abs();
        // A flat floor in the inner part of the width, steep walls outside it.
        let gorge = 1.0 - smoothstep(MAIN_WIDTH * 0.4, MAIN_WIDTH, main);
        let side = 1.0
            - smoothstep(
                MAIN_WIDTH * 0.2,
                MAIN_WIDTH * 0.6,
                stretched(&self.side, x, z).abs(),
            );
        // Side canyons are shallower and only branch off near the main ones.
        let near_main = 1.0 - smoothstep(MAIN_WIDTH, MAIN_WIDTH * 4.0, main);
        let cut = gorge.max(0.65 * side * near_main);
        let phase = rhythm(&self.rhythm, at.x, at.z);
        let walls = terrace(self.depth * (1.0 - cut), self.depth / 4.0, 0.4, phase);
        let table = 4.0 * stretched(&self.table, at.x, at.z);
        crate::to_f32((walls + table) * (0.4 + 0.6 * site.inland))
    }
}
