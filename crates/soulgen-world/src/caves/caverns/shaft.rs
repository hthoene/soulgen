//! Shafts and light shafts (C3): vertical pits 20–60 deep linking cave levels, a spiral of
//! ledges winding down their walls at a walkable grade; light shafts a few blocks wide from the
//! surface into a hall's ceiling, so daylight falls onto its floor.

use std::f64::consts::TAU;

use soulgen_noise::Lobes;

use super::{Box3, noise1, noise3, sub};

/// How thick the spiral ledge is below its walking surface.
const LEDGE_THICK: f64 = 8.0;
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

    /// The ledge's width at radius `r`: what leaves the core open.
    fn ledge(r: f64) -> f64 {
        (0.5 * r).min(r - CORE).max(0.0)
    }

    /// The axis's wander at `y`.
    fn wander(&self, y: f64) -> (f64, f64) {
        (
            2.0 * noise1(sub(self.seed, 2), y, 23.0),
            2.0 * noise1(sub(self.seed, 3), y, 23.0),
        )
    }

    /// A box holding its air.
    pub(crate) fn bounds(&self) -> Box3 {
        Box3::around(
            self.axis,
            self.radius * 1.25 + 4.0,
            self.bottom - 2.0,
            self.top + 2.0,
        )
    }

    /// The depth at `pos`.
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let y = pos[1];
        let (wx, wz) = self.wander(y);
        let (dx, dz) = (pos[0] - self.axis[0] - wx, pos[2] - self.axis[1] - wz);
        let mut r = self.radius * (1.0 + 0.2 * self.lobes.towards(dx, dz))
            + 1.2 * noise3(sub(self.seed, 4), pos, 8.0);
        if self.pitch > 0.0 {
            let turn = dz.atan2(dx) / TAU;
            let s = (y - self.bottom) / self.pitch - turn;
            if s - s.floor() > 1.0 - LEDGE_THICK / self.pitch {
                r -= Self::ledge(r);
            }
        }
        (r - dx.hypot(dz)).min(y - self.bottom).min(self.top - y)
    }
}
