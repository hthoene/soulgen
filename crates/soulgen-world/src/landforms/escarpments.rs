//! Escarpments: long cliff steps where the flat land of high erosion meets hill country
//! (around Vanilla's erosion level border E3/E4), like the scarps of the Côte d'Or or the
//! Drakensberg. The land climbs in a few steps: a steep scarp, then a gentle rise behind it to
//! the foot of the next. The edge between two landforms becomes a sight instead of a seam.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::{Fractal, Warp};

use super::{
    Build, EROSION, LandformsConfig, Member, Site, above, between, rhythm, smoothstep, stretched,
    uneven,
};

soulgen_config::options! {
    /// Escarpments.
    pub struct EscarpmentsOptions {
        /// Whether escarpments grow.
        pub enabled: bool = true;
        /// How much ground escarpments claim from plains and hills, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of one step (a scarp and the rise behind it), in blocks.
        pub step_blocks: f64 = 48.0, 8.0..=96.0;
        /// Share of a step that is the steep scarp; the rest rises gently behind it.
        pub scarp: f64 = 0.75, 0.2..=1.0;
        /// Width of a scarp, in blocks: narrow ones are cliff bands of bare rock, wide ones
        /// grassy slopes.
        pub scarp_blocks: f64 = 10.0, 4.0..=64.0;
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
        rhythm: at.fractal("landform.escarpments.rhythm", 1, size * 2.0),
        step: options.step_blocks,
        scarp: options.scarp,
        scarp_blocks: options.scarp_blocks,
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
    /// Varies the heights of the steps.
    rhythm: Fractal,
    step: f64,
    scarp: f64,
    scarp_blocks: f64,
}

/// Steps over the tilt's range of about `-0.6..=0.6`.
const LEVEL_STEP: f64 = 0.4;
/// The lowest level that still steps down; below it the floor is flat.
const LEVEL_FLOOR: f64 = 0.5;
/// The largest share of a step's level range its scarp rises in.
const MAX_SCARP: f64 = 0.5;
/// Distance of the samples that measure how fast the level climbs, in blocks.
const GRADIENT_BLOCKS: f64 = 4.0;

impl Escarpments {
    /// The level of the rock layers at `(x, z)`: scarps follow its contour lines.
    fn level(&self, x: f64, z: f64) -> f64 {
        let (x, z) = self.warp.warp2(x, z);
        stretched(&self.tilt, x, z) + 0.06 * stretched(&self.edges, x, z)
    }
}

impl Landform for Escarpments {
    fn name(&self) -> &'static str {
        "escarpments"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        // Around the border between flat land (plains) and hill country, outweighing both
        // where they occur so the plains and hills around do not flatten their scarps.
        let edge = between(site.erosion, EROSION[2] + 0.05, EROSION[4] - 0.1, 0.1);
        let occurs = above(stretched(&self.occurrence, at.x, at.z), -0.05, 0.3);
        let inland = above(site.inland, 0.3, 0.15);
        crate::to_f32(4.0 * edge * occurs * inland * site.land)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let level = self.level(at.x, at.z);
        // Monotonic in the level: steps up, never a rim around a hollow; a flat floor at the
        // foot of the lowest scarp.
        let t = ((level + LEVEL_FLOOR) / LEVEL_STEP).max(0.0);
        let steps = t.floor();
        let within = t - steps;
        // The scarp rises over the last `scarp_blocks` before the next step, however fast the
        // level climbs there: an even cliff band instead of slopes as wide as the tilt is slow.
        // Scarps take at most the upper half of a step: below it no need to measure the climb.
        let scarp = if within > 1.0 - MAX_SCARP {
            let climb = (self.level(at.x + GRADIENT_BLOCKS, at.z) - level)
                .hypot(self.level(at.x, at.z + GRADIENT_BLOCKS) - level)
                / GRADIENT_BLOCKS;
            let width = (self.scarp_blocks * climb / LEVEL_STEP).clamp(1e-3, MAX_SCARP);
            smoothstep(1.0 - width, 1.0, within)
        } else {
            0.0
        };
        // The floor half a step under the land around: escarpments outweigh the landforms
        // around, so a deeper floor would sink land under the sea.
        let rise = steps + self.scarp * scarp + (1.0 - self.scarp) * within;
        let rise = uneven(rise, rhythm(&self.rhythm, at.x, at.z)) - 0.5;
        let surface = 3.0 * stretched(&self.surface, at.x, at.z);
        crate::to_f32((self.step * rise + surface) * (0.5 + 0.5 * site.inland))
    }
}
