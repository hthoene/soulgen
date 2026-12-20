//! Sinkholes and dolines (C7): a collapsed funnel from the surface, its rubble slopes leading
//! down into a cave below; the funnel's walls are never steeper than about 45° above its
//! throat, so it is walked down, not fallen into.

use soulgen_noise::Lobes;

use super::{Box3, noise3, sub};

/// The narrowest throat a funnel keeps at its bottom, in blocks of radius.
const THROAT: f64 = 4.5;
/// How much higher than its rim the ground in a funnel's reach may stand, a share of its
/// radius (the most its sites allow between their samples) plus blocks for what stands
/// between them: the funnel cuts through all of it, so nothing of it is left floating.
const ABOVE: (f64, f64) = (0.7, 16.0);
/// How much wider than at its rim a funnel opens above it, a share of its radius: its air
/// stays inside its box.
const WIDEN: f64 = 0.25;

/// A sinkhole's funnel.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Funnel {
    centre: [f64; 2],
    /// Y of the surface at its rim.
    rim: f64,
    bottom: f64,
    radius: f64,
    lobes: Lobes,
    seed: u64,
}

impl Funnel {
    /// A funnel around `centre` from the surface at `rim` down to `bottom`, `radius` wide at
    /// the rim (at least 1.25 times its depth, so its slopes stay walkable), drawn from `seed`.
    pub(crate) fn new(centre: [f64; 2], [bottom, rim]: [f64; 2], radius: f64, seed: u64) -> Self {
        Self {
            centre,
            rim,
            bottom,
            radius: radius.max(1.25 * (rim - bottom)),
            lobes: Lobes::new(sub(seed, 1), 2, 6),
            seed,
        }
    }

    /// The column of its middle.
    pub(crate) fn centre(&self) -> [f64; 2] {
        self.centre
    }

    /// Y of the ground at its rim.
    pub(crate) fn rim(&self) -> f64 {
        self.rim
    }

    /// Its radius at the rim.
    pub(crate) fn radius(&self) -> f64 {
        self.radius
    }

    /// A box holding its air.
    pub(crate) fn bounds(&self) -> Box3 {
        Box3::around(
            self.centre,
            self.radius * 1.5 + 4.0,
            self.bottom - 2.0,
            self.rim + self.radius * ABOVE.0 + ABOVE.1,
        )
    }

    /// The depth at `pos`.
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let (dx, dz) = (pos[0] - self.centre[0], pos[2] - self.centre[1]);
        let y = pos[1];
        let t = ((y - self.bottom) / (self.rim - self.bottom)).max(0.0);
        // Widening a little above the rim, so it cuts cleanly through whatever stands there.
        let shape = if t <= 1.0 {
            t.powf(0.8)
        } else {
            1.0 + WIDEN * (1.0 - (-(t - 1.0) * 2.0 / WIDEN).exp())
        };
        let r = (self.radius * shape).max(THROAT) * (1.0 + 0.2 * self.lobes.towards(dx, dz))
            + 2.0 * noise3(sub(self.seed, 2), pos, 11.0);
        (r - dx.hypot(dz)).min(y - self.bottom)
    }
}
