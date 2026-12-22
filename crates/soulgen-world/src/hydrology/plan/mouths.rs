//! River mouths at the sea: where a river's last node lies behind the beach, on ground barely
//! below the sea or in the land a delta builds, its water runs on in an outlet to the open sea,
//! and a delta's side arms branch off to it. They are reaches as every other ([`Reach`]), so the
//! terrain, the water, the beds and the biomes treat them as the river they belong to.

use soulgen_core::course::Course;
use soulgen_core::role::{Form, Land, Reach};
use soulgen_noise::hash::{mix64, unit};

use super::{Kind, Plan, Settings, Terrain, to_i32_usize};
use crate::hydrology::delta;

/// Spacing of the ground samples on the way to the open sea, blocks.
const STEP_BLOCKS: f64 = 8.0;
/// Depth of the water from which the sea counts as open, blocks, and over how many samples in a
/// row: no puddle or hollow behind the beach.
const OPEN_DEPTH: f64 = 2.5;
const OPEN_SAMPLES: u32 = 3;
/// How far from the river's last node the open sea is looked for, in lattice spacings.
const FARTHEST: f64 = 6.0;
/// Directions an outlet may turn from its river's, radians: the first over low land is taken,
/// else the easiest.
const TURNS: [f64; 11] = [
    0.0, 0.25, -0.25, 0.5, -0.5, 0.8, -0.8, 1.15, -1.15, 1.6, -1.6,
];
/// Ground this high above the sea is low land an outlet crosses without a deep cut, blocks.
const LOW_BLOCKS: f64 = 5.0;
/// How much longer a way each block of ground above the sea counts for.
const CLIMB_WEIGHT: f64 = 0.15;
/// How much an outlet widens on its way, as a share of its width.
const WIDENING: f32 = 0.25;
/// A delta's side arms: where along the river they branch off (`0..1`), how far they turn from
/// it (radians), and their width at both ends and depth as shares of the river's.
const ARM_AT: [f64; 2] = [0.35, 0.9];
const ARM_TURN: [f64; 2] = [0.35, 0.75];
const ARM_WIDTH: [f32; 2] = [0.4, 0.6];
const ARM_DEPTH: f32 = 0.7;
/// The narrowest and shallowest arm, blocks.
const ARM_LEAST: [f32; 2] = [3.0, 2.0];
/// Narrower outlets and arms swing as wide as a river this wide, blocks: none runs straight.
const BEND_WIDTH: f32 = 8.0;
/// Salt of the hashes shaping outlets and arms.
const MOUTH_SALT: u64 = 0x6d6f_7574_6873;

/// A reach running from a river's last node or a delta to the open sea.
#[derive(Debug, Clone, Copy)]
pub(in crate::hydrology) struct Mouth {
    pub(in crate::hydrology) reach: Reach,
    pub(in crate::hydrology) course: Course,
}

impl Mouth {
    fn new(reach: Reach) -> Self {
        Self {
            reach,
            course: reach.course(),
        }
    }
}

/// A way to the open sea.
struct Way {
    to: [f64; 2],
    /// Its length, longer over high ground.
    cost: f64,
    /// Whether it crosses low land only.
    low: bool,
}

impl Plan {
    /// Turns the `hollow` nodes (this cell's ground below the sea's level) that no sea reaches
    /// into land, unless they are as large as a lake: a river runs on through a hollow to the
    /// sea instead of ending in it.
    pub(super) fn drain_hollows(&self, terrain: &mut Terrain, hollow: &[bool], s: &Settings) {
        let node_km2 = crate::to_f32(self.spacing * self.spacing * 1e-6);
        let mut seen = vec![false; self.len()];
        let (mut stack, mut members) = (Vec::new(), Vec::new());
        for start in 0..self.len() {
            if seen[start] || !hollow[start] {
                continue;
            }
            seen[start] = true;
            stack.push(start);
            members.clear();
            let mut sea = false;
            while let Some(c) = stack.pop() {
                members.push(c);
                for nb in (0..8).filter_map(|dir| self.neighbour(c, dir)) {
                    // Neither land nor a hollow: open sea, or another cell's.
                    sea |= !terrain.land[nb] && !hollow[nb];
                    if hollow[nb] && !seen[nb] {
                        seen[nb] = true;
                        stack.push(nb);
                    }
                }
            }
            let area = node_km2 * crate::as_f32(super::to_i32_usize(members.len()));
            if sea || area >= s.min_lake_area_km2 {
                for &k in &members {
                    terrain.ground[k] = s.sea_level;
                    terrain.rain[k] = 0.0;
                }
            } else {
                for &k in &members {
                    terrain.land[k] = true;
                }
            }
        }
    }

    /// The outlets and delta arms of the rivers that end at the sea.
    pub(super) fn open_mouths(&self, land: &dyn Land) -> Box<[Mouth]> {
        let mut mouths = Vec::new();
        let (width, depth) = (to_i32_usize(self.width), to_i32_usize(self.depth));
        let nodes =
            (0..depth).flat_map(|j| self.row(j, 0, width).map(move |(i, node)| (i, j, node)));
        for (i, j, node) in nodes {
            let sea = self
                .receiver_at(i, j, node)
                .and_then(|(ri, rj, _)| self.node(ri, rj))
                .is_some_and(|receiver| receiver.kind == Kind::Sea);
            if node.kind != Kind::River || !sea {
                continue;
            }
            let Some(reach) = self.reach_at(i, j, node) else {
                continue;
            };
            let h = mix64(reach.seed() ^ MOUTH_SALT);
            mouths.extend(self.outlet(land, &reach, h).map(Mouth::new));
            if reach.form == Form::Delta {
                let arms = 2 + mix64(h) % 3;
                mouths.extend((0..arms).filter_map(|n| self.arm(land, &reach, h, n)));
            }
        }
        mouths.into_boxed_slice()
    }

    /// The reach that takes `river` on from its last node to the open sea; `None` if it lies
    /// there already, or none is near (a river into a hollow below the sea's level).
    fn outlet(&self, land: &dyn Land, river: &Reach, h: u64) -> Option<Reach> {
        let [ax, az] = river.point(0.9);
        let heading = (river.to[1] - az).atan2(river.to[0] - ax);
        let mut best: Option<Way> = None;
        for turn in TURNS {
            let most = best.as_ref().map_or(f64::INFINITY, |b| b.cost);
            let Some(mut way) = self.way(land, river, river.to, heading + turn, most) else {
                continue;
            };
            way.cost *= 1.0 + 0.3 * turn.abs();
            if way.low || way.cost < most {
                let low = way.low;
                best = Some(way);
                if low {
                    break;
                }
            }
        }
        let to = best?.to;
        if (to[0] - river.to[0]).hypot(to[1] - river.to[1]) < 0.5 * STEP_BLOCKS {
            return None;
        }
        let width = river.width[1];
        Some(self.to_sea(
            river,
            (river.to, to),
            heading,
            [width, width * (1.0 + WIDENING)],
            (river.depth, h),
        ))
    }

    /// Side arm `n` of delta `river`: branches off its course to one side and the other in turn;
    /// `None` where no low land leads to the open sea.
    fn arm(&self, land: &dyn Land, river: &Reach, h: u64, n: u64) -> Option<Mouth> {
        let h = mix64(h ^ (n + 1));
        let draw = |[a, b]: [f64; 2], salt: u64| a + (b - a) * unit(mix64(h ^ salt));
        let t = draw(ARM_AT, 1);
        let from = river.point(t);
        let [bx, bz] = river.point(t - 0.1);
        let heading = (from[1] - bz).atan2(from[0] - bx);
        let side = if n.is_multiple_of(2) { 1.0 } else { -1.0 };
        let turn = side * draw(ARM_TURN, 2);
        let way = self.way(land, river, from, heading + turn, f64::INFINITY)?;
        let [narrowest, shallowest] = ARM_LEAST;
        way.low.then(|| {
            Mouth::new(self.to_sea(
                river,
                (from, way.to),
                heading + 0.5 * turn,
                ARM_WIDTH.map(|share| (share * river.width[0]).max(narrowest)),
                ((ARM_DEPTH * river.depth).max(shallowest), h),
            ))
        })
    }

    /// A reach of `river`'s water at the sea's level from `ends.0`, leaving it at `heading`, to
    /// `ends.1`, bending as its hash says.
    fn to_sea(
        &self,
        river: &Reach,
        (from, to): ([f64; 2], [f64; 2]),
        heading: f64,
        width: [f32; 2],
        (depth, h): (f32, u64),
    ) -> Reach {
        let chord = [to[0] - from[0], to[1] - from[1]];
        let length = chord[0].hypot(chord[1]);
        Reach {
            from,
            to,
            tangent: [[length * heading.cos(), length * heading.sin()], chord],
            meander: self.swing(h, length, width[0].max(BEND_WIDTH), 0.0, false),
            s_bend: h & 2 != 0,
            level: [self.sea_level; 2],
            width,
            depth,
            fall: None,
            steps: 1,
            form: Form::Plain,
            ..*river
        }
    }

    /// The straight way from `from` at `heading` to where the sea lies open, over the ground with
    /// the land `river`'s delta builds; `None` if it is too far or costs `most`.
    fn way(
        &self,
        land: &dyn Land,
        river: &Reach,
        from: [f64; 2],
        heading: f64,
        most: f64,
    ) -> Option<Way> {
        let (dz, dx) = heading.sin_cos();
        let sea = f64::from(self.sea_level);
        let (mut cost, mut low, mut open, mut s) = (0.0, true, 0, 0.0);
        while s <= FARTHEST * self.spacing && cost < most {
            let (x, z) = (from[0] + dx * s, from[1] + dz * s);
            let mut ground = f64::from(land.column(x, z).1);
            if river.form == Form::Delta {
                ground = delta(river, self.sea_level, x, z, ground).unwrap_or(ground);
            }
            open = if ground <= sea - OPEN_DEPTH {
                open + 1
            } else {
                0
            };
            if open == OPEN_SAMPLES {
                // Where the open water begins.
                let s = s - STEP_BLOCKS * f64::from(OPEN_SAMPLES - 1);
                return Some(Way {
                    to: [from[0] + dx * s, from[1] + dz * s],
                    cost,
                    low,
                });
            }
            low &= ground <= sea + LOW_BLOCKS;
            cost += STEP_BLOCKS * (1.0 + CLIMB_WEIGHT * (ground - sea).max(0.0));
            s += STEP_BLOCKS;
        }
        None
    }
}
