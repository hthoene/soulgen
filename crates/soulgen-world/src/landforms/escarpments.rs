//! Escarpments: long cliff steps where the flat land of high erosion meets hill country
//! (around Vanilla's erosion level border E3/E4), like the scarps of the Côte d'Or or the
//! Drakensberg. The land climbs in a few steps: a steep scarp, then a gentle rise behind it to
//! the foot of the next. The edge between two landforms becomes a sight instead of a seam.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::{Fractal, Warp};

use super::{Build, EROSION, LandformsConfig, Member, Site, above, between, smoothstep, stretched};

soulgen_config::options! {
    /// Escarpments.
    pub struct EscarpmentsOptions {
        /// Whether escarpments grow.
        pub enabled: bool = true;
        /// How much ground escarpments claim from plains and hills, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of one step (a scarp and the rise behind it), in blocks.
        pub step_blocks: f64 = 40.0, 8.0..=96.0;
        /// Share of a step that is the steep scarp; the rest rises gently behind it.
        pub scarp: f64 = 0.7, 0.2..=1.0;
        /// Distance between neighbouring scarps, in blocks.
        pub size_blocks: f64 = 1400.0, 256.0..=4096.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.escarpments;
    let size = options.size_blocks;
    Member::new(options.enabled, options.share, || Escarpments {
        tilt: at.fractal("landform.escarpments", 3, size),
        edges: at.fractal("landform.escarpments.edges", 3, size / 10.0),
        occurrence: at.fractal("landform.escarpments.occurrence", 3, size * 3.0),
        surface: at.fractal("landform.escarpments.surface", 3, size / 6.0),
        warp: at.warp("landform.escarpments.warp", size / 2.0, 0.3),
        step: options.step_blocks,
        scarp: options.scarp,
    })
}

#[derive(Debug)]
struct Escarpments {
    /// The tilt of the rock layers: scarps follow its contour lines.
    tilt: Fractal,
    /// Bays and spurs along the scarps.
    edges: Fractal,
    /// Which edges between flat land and hills have escarpments: long stretches, not all.
    occurrence: Fractal,
    /// Gentle relief on the treads.
    surface: Fractal,
    warp: Warp,
    step: f64,
    scarp: f64,
}

/// Steps over the tilt's range of about `-0.6..=0.6`.
const LEVEL_STEP: f64 = 0.4;
/// The lowest level that still steps down; below it the floor is flat.
const LEVEL_FLOOR: f64 = 0.5;
/// Share of a step's tilt range in which its scarp rises: steep, a few dozen blocks wide.
const SCARP_WIDTH: f64 = 0.05;

impl Landform for Escarpments {
    fn name(&self) -> &'static str {
        "escarpments"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        // Around the border between flat land (plains) and hill country.
        let edge = between(site.erosion, EROSION[2] + 0.05, EROSION[4] - 0.1, 0.1);
        let occurs = above(stretched(&self.occurrence, at.x, at.z), -0.05, 0.3);
        let inland = above(site.inland, 0.3, 0.15);
        crate::to_f32(1.3 * edge * occurs * inland * site.land)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let level = stretched(&self.tilt, x, z) + 0.06 * stretched(&self.edges, x, z);
        // Monotonic in the level: steps up, never a rim around a hollow; a flat floor at the
        // foot of the lowest scarp.
        let t = ((level + LEVEL_FLOOR) / LEVEL_STEP).max(0.0);
        let steps = t.floor();
        let within = t - steps;
        let scarp = smoothstep(1.0 - SCARP_WIDTH / LEVEL_STEP, 1.0, within);
        // The middle of the steps at the height of the land around.
        let rise =
            steps + self.scarp * scarp + (1.0 - self.scarp) * within - LEVEL_FLOOR / LEVEL_STEP;
        let surface = 3.0 * stretched(&self.surface, at.x, at.z);
        crate::to_f32((self.step * rise + surface) * (0.5 + 0.5 * site.inland))
    }
}
