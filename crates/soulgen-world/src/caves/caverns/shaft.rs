//! Shafts and light shafts (C3): vertical pits 20–60 deep linking cave levels, a spiral of
//! ledges winding down their walls at a walkable grade; light shafts a few blocks wide from the
//! surface into a hall's ceiling, so daylight falls onto its floor.

use std::f64::consts::TAU;

use soulgen_noise::Lobes;

use super::{Box3, noise1, noise3, sub};

/// How thick the spiral ledge is below its walking surface.
const LEDGE_THICK: f64 = 8.0;
/// Blocks the axis wanders off its column, and the walls' roughness: both well beyond the
/// 4-block cells the terrain density is interpolated on, so no shaft comes out a straight tube.
const WANDER: f64 = 4.0;
const ROUGH: f64 = 2.0;
/// The narrowest open core a spiral leaves, in blocks of radius.
const CORE: f64 = 2.5;

/// A shaft.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shaft {
    axis: [f64; 2],
    bottom: f64,
    top: f64,
    radius: f64,
    /// Blocks the spiral ledge climbs per turn; `0` for none.
    pitch: f64,
    lobes: Lobes,
    seed: u64,
}

impl Shaft {
    /// A shaft around `axis` from `bottom` to `top`, `radius` wide (before its lobes), with a
    /// spiral ledge climbing `pitch` blocks per turn (`0` for a plain shaft), drawn from `seed`.
    pub(crate) fn new(
        axis: [f64; 2],
        [bottom, top]: [f64; 2],
        radius: f64,
        pitch: f64,
        seed: u64,
    ) -> Self {
        Self {
            axis,
            bottom,
            top,
            radius,
            pitch: if pitch > 0.0 {
                pitch.max(LEDGE_THICK + 5.0)
            } else {
                0.0
            },
            lobes: Lobes::new(sub(seed, 1), 2, 5),
            seed,
        }
    }

    /// The column of its axis.
    pub(crate) fn axis(&self) -> [f64; 2] {
        self.axis
    }

    /// Y of its top.
    pub(crate) fn top(&self) -> f64 {
        self.top
    }

    /// Its radius before its lobes.
    pub(crate) fn radius(&self) -> f64 {
        self.radius
    }

    /// The ledge's width at radius `r`: what leaves the core open.
    fn ledge(r: f64) -> f64 {
        (0.5 * r).min(r - CORE).max(0.0)
    }

    /// The axis's wander at `y`.
    fn wander(&self, y: f64) -> (f64, f64) {
        (
            WANDER * noise1(sub(self.seed, 2), y, 23.0),
            WANDER * noise1(sub(self.seed, 3), y, 23.0),
        )
    }

    /// A box holding its air.
    pub(crate) fn bounds(&self) -> Box3 {
        Box3::around(
            self.axis,
            self.radius * 1.25 + WANDER + ROUGH + 2.0,
            self.bottom - 2.0,
            self.top + 2.0,
        )
    }

    /// The open radius at `pos` before the ledge, and the offsets from the axis.
    fn reach(&self, pos: [f64; 3]) -> (f64, f64, f64) {
        let (wx, wz) = self.wander(pos[1]);
        let (dx, dz) = (pos[0] - self.axis[0] - wx, pos[2] - self.axis[1] - wz);
        let r = self.radius * (1.0 + 0.2 * self.lobes.towards(dx, dz))
            + ROUGH * noise3(sub(self.seed, 4), pos, 8.0);
        (r, dx, dz)
    }

    /// Whether the spiral ledge stands at `pos`, `(dx, dz)` off the axis.
    fn on_ledge(&self, y: f64, dx: f64, dz: f64) -> bool {
        if self.pitch <= 0.0 {
            return false;
        }
        let turn = dz.atan2(dx) / TAU;
        let s = (y - self.bottom) / self.pitch - turn;
        s - s.floor() > 1.0 - LEDGE_THICK / self.pitch
    }

    /// The depth at `pos`.
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let y = pos[1];
        let (r, dx, dz) = self.reach(pos);
        (r - dx.hypot(dz))
            .min(y - self.bottom)
            .min(self.top - y)
            .min(-self.kept(pos))
    }

    /// How deep `pos` lies inside the spiral ledge: positive inside.
    pub(crate) fn kept(&self, pos: [f64; 3]) -> f64 {
        let (r, dx, dz) = self.reach(pos);
        if !self.on_ledge(pos[1], dx, dz) {
            return super::ROCK;
        }
        let d = dx.hypot(dz);
        (d - (r - Self::ledge(r))).min(r + 3.0 - d)
    }
}
