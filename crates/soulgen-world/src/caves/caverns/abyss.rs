//! The abyss (L2): a ragged shaft 40–100 blocks across from a sinkhole down to a lava lake
//! near the dimension's floor. A ledge spirals down its walls at a walkable grade from the
//! sinkhole's slopes to the lake hall's floor, natural bridges cross it, side caves open from
//! the ledge at every level. Its drops are real but never hidden: its rim and every ledge show
//! the edge.

use std::f64::consts::TAU;

use soulgen_noise::Lobes;

use super::hall::Bridge;
use super::{Box3, ROCK, noise1, noise3, sub};

/// How thick the ledge is below its walking surface: the host samples on cells 8 high.
const LEDGE_THICK: f64 = 8.0;
/// How far the ledge reaches into the wall behind it.
const LEDGE_BACK: f64 = 3.0;
/// How far the axis wanders sideways, in blocks.
const WANDER: f64 = 7.0;
/// How far the radius swings with depth, a share of it.
const SWELL: f64 = 0.16;

/// The abyss's shaft.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Abyss {
    axis: [f64; 2],
    bottom: f64,
    top: f64,
    radius: f64,
    /// Blocks the ledge climbs per turn.
    pitch: f64,
    /// The turn (radians) at which the ledge's surface lies at `bottom`.
    phase: f64,
    /// How far the ledge stands out from the wall.
    ledge: f64,
    lobes: Lobes,
    bridges: Vec<Bridge>,
    seed: u64,
}

impl Abyss {
    /// A shaft around `axis` from `bottom` to `top`, `radius` wide (before its swell and
    /// lobes), its ledge `ledge` wide climbing at `grade`, its surface at `bottom` at the turn
    /// `phase`; drawn from `seed`.
    pub(crate) fn new(
        axis: [f64; 2],
        [bottom, top]: [f64; 2],
        radius: f64,
        (ledge, grade, phase): (f64, f64, f64),
        seed: u64,
    ) -> Self {
        let run = TAU * (radius - ledge / 2.0);
        Self {
            axis,
            bottom,
            top,
            radius,
            pitch: (grade * run).max(LEDGE_THICK + 6.0),
            phase,
            ledge,
            lobes: Lobes::new(sub(seed, 1), 2, 6),
            bridges: Vec::new(),
            seed,
        }
    }

    /// Adds a natural bridge across the shaft at `y` along the direction `angle`.
    pub(crate) fn add_bridge(&mut self, y: f64, angle: f64, seed: u64) {
        let [x, z] = self.centre(y);
        let half = self.radius * (1.0 + SWELL) * 1.5 + 6.0;
        let (c, s) = (angle.cos(), angle.sin());
        self.bridges.push(Bridge::span(
            [x - half * c, z - half * s],
            [x + half * c, z + half * s],
            y,
            seed,
        ));
    }

    /// The column of its middle at `y`.
    pub(crate) fn centre(&self, y: f64) -> [f64; 2] {
        let (wx, wz) = self.wander(y);
        [self.axis[0] + wx, self.axis[1] + wz]
    }

    /// Y of the ledge's surface nearest above or at `y` at the turn `angle`.
    pub(crate) fn ledge_at(&self, y: f64, angle: f64) -> f64 {
        let turn = (angle - self.phase).rem_euclid(TAU) / TAU;
        let k = ((y - self.bottom) / self.pitch - turn).ceil();
        self.bottom + self.pitch * (k + turn)
    }

    /// The turn at which the ledge's surface lies at `y`.
    pub(crate) fn turn_at(&self, y: f64) -> f64 {
        let s = (y - self.bottom) / self.pitch;
        self.phase + TAU * (s - s.floor())
    }

    /// How far the ledge stands out from the wall.
    pub(crate) fn ledge(&self) -> f64 {
        self.ledge
    }

    /// Its radius at `y` before its lobes and roughness.
    pub(crate) fn radius_at(&self, y: f64) -> f64 {
        self.radius * (1.0 + SWELL * noise1(sub(self.seed, 4), y, 41.0))
    }

    /// A box holding its air.
    pub(crate) fn bounds(&self) -> Box3 {
        Box3::around(
            self.axis,
            self.radius * (1.0 + SWELL) * 1.25 + WANDER + 4.0,
            self.bottom - 2.0,
            self.top + 2.0,
        )
    }

    /// The axis's wander at `y`.
    fn wander(&self, y: f64) -> (f64, f64) {
        (
            WANDER * 0.7 * noise1(sub(self.seed, 2), y, 53.0)
                + WANDER * 0.3 * noise1(sub(self.seed, 5), y, 17.0),
            WANDER * 0.7 * noise1(sub(self.seed, 3), y, 53.0)
                + WANDER * 0.3 * noise1(sub(self.seed, 6), y, 17.0),
        )
    }

    /// The open radius at `pos` and the offsets from the axis.
    fn reach(&self, pos: [f64; 3]) -> (f64, f64, f64) {
        let [cx, cz] = self.centre(pos[1]);
        let (dx, dz) = (pos[0] - cx, pos[2] - cz);
        let r = self.radius_at(pos[1]) * (1.0 + 0.2 * self.lobes.towards(dx, dz))
            + 1.8 * noise3(sub(self.seed, 7), pos, 9.0);
        (r, dx, dz)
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

    /// How deep `pos` lies inside the ledge or a bridge: positive inside.
    pub(crate) fn kept(&self, pos: [f64; 3]) -> f64 {
        let y = pos[1];
        if y > self.top {
            return ROCK;
        }
        let (r, dx, dz) = self.reach(pos);
        let angle = dz.atan2(dx);
        let surface = self.ledge_at(y, angle);
        let mut kept = ROCK;
        if surface - y < LEDGE_THICK {
            let d = dx.hypot(dz);
            // Its edge wavers, so the ledge never runs as an even band.
            let edge = r - self.ledge * (1.0 + 0.25 * noise3(sub(self.seed, 8), pos, 13.0));
            kept = (d - edge)
                .min(r + LEDGE_BACK - d)
                .min(surface - y + 0.5)
                .min(y - surface + LEDGE_THICK);
        }
        for bridge in &self.bridges {
            kept = kept.max(-bridge.depth(pos));
        }
        kept
    }
}
