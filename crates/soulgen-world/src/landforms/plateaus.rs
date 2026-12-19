//! Plateaus: tablelands with flat tops broken off in cliffs, in one or more steps with talus at
//! their feet, like the Colorado Plateau or the tepuis of Venezuela. They take regions of the
//! low-erosion land around the peaks (Vanilla's E1) from the mountains, in climates not hot
//! enough for mesas.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::{Fractal, Warp};

use super::{
    Build, EROSION, HOT, LandformsConfig, Member, Site, above, below, between, rhythm, smoothstep,
    stretched, uneven,
};

soulgen_config::options! {
    /// Plateaus.
    pub struct PlateausOptions {
        /// Whether plateaus grow.
        pub enabled: bool = true;
        /// How much ground plateaus claim from their neighbours, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of the highest tableland above the land around it, in blocks.
        pub height_blocks: f64 = 96.0, 8.0..=180.0;
        /// Cliff steps from the lowland to the highest tableland.
        pub steps: u32 = 2, 1..=6;
        /// Width of a tableland, in blocks.
        pub size_blocks: f64 = 900.0, 128.0..=4096.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.plateaus;
    let size = options.size_blocks;
    Member::new(options.enabled, options.share, || Plateaus {
        tables: at.fractal("landform.plateaus", 4, size),
        occurrence: at.fractal("landform.plateaus.occurrence", 3, size * 4.0),
        edges: at.fractal("landform.plateaus.edges", 3, size / 8.0),
        surface: at.fractal("landform.plateaus.surface", 4, size / 4.0),
        warp: at.warp("landform.plateaus.warp", size, 0.25),
        rhythm: at.fractal("landform.plateaus.rhythm", 1, size * 3.0),
        height: options.height_blocks,
        steps: f64::from(options.steps),
    })
}

#[derive(Debug)]
struct Plateaus {
    /// Where the land is raised, and how many steps.
    tables: Fractal,
    /// Which low-erosion land is tableland rather than mountains: whole regions, not strips.
    occurrence: Fractal,
    /// Notches and spurs along the cliff edges.
    edges: Fractal,
    /// Gentle relief on the tops and in the lowland.
    surface: Fractal,
    warp: Warp,
    /// Varies the heights of the steps.
    rhythm: Fractal,
    height: f64,
    steps: f64,
}

impl Landform for Plateaus {
    fn name(&self) -> &'static str {
        "plateaus"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let rugged = between(site.erosion, EROSION[0], EROSION[1], 0.1);
        let occurs = above(stretched(&self.occurrence, at.x, at.z), 0.0, 0.3);
        let not_hot = below(site.temperature, HOT, 0.1);
        crate::to_f32(1.5 * rugged * occurs * not_hot * site.land)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let level = stretched(&self.tables, x, z) + 0.12 * stretched(&self.edges, x, z);
        // Step k rises at level -0.15 + k * 0.3 / steps: cliffs with a talus slope below.
        let mut lift = 0.0;
        let mut k = 0.0;
        while k < self.steps {
            let edge = -0.15 + k * 0.3 / self.steps;
            lift += 0.85 * smoothstep(edge, edge + 0.035, level)
                + 0.15 * smoothstep(edge - 0.12, edge + 0.035, level);
            k += 1.0;
        }
        let surface = 4.0 * stretched(&self.surface, at.x, at.z);
        let rise = 0.4 + 0.6 * site.inland;
        let lift = uneven(lift, rhythm(&self.rhythm, at.x, at.z));
        crate::to_f32((self.height * lift / self.steps + surface) * rise)
    }
}
