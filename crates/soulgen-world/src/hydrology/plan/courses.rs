//! The courses of a plan's rivers: river nodes moved so courses wander and lose the lattice's
//! steps, and each river node's reach to its receiver as a curve ([`Reach`]).

use soulgen_core::role::Reach;
use soulgen_noise::hash::{at2, mix64, unit};
use soulgen_noise::{Fractal, FractalParams};

use super::{DIRS, Flood, Kind, NONE, Node, Plan, Settings};

/// Where along a waterfall's reach the water falls, `0..1`: within the samples of the ground
/// its upper level stays below ([`super::REACH_SAMPLES`]).
const FALL_AT: [f64; 2] = [0.45, 0.75];
/// Units of a river node's shift per lattice spacing: shifts reach a spacing.
pub(super) const SHIFT_UNITS: f64 = 127.0;
/// How far river nodes wander sideways at most before smoothing, in spacings.
const WANDER: f64 = 0.9;
/// Wavelength of the wander, in spacings.
const WANDER_SPACINGS: f64 = 8.0;
/// Times river courses are smoothed.
const SMOOTHING_PASSES: usize = 4;
/// Slope of the water at which rivers stop meandering, blocks per block.
const STEEP_SLOPE: f64 = 0.08;
/// Salt of the hashes that shape each reach's course.
const MEANDER_SALT: u64 = 0x6d65_616e_6465_7273;

impl Plan {
    /// The farthest any river's course runs from its upstream node, blocks: how far around a
    /// column river nodes are looked for.
    pub(super) fn course_extent(&self) -> f64 {
        let mut extent: f64 = 0.0;
        for j in 0..to_i32(self.depth) {
            let (_, row) = self.row(j, 0, to_i32(self.width));
            for (i, node) in (0..).zip(row) {
                if node.kind != Kind::River {
                    continue;
                }
                let Some(reach) = self.reach_at(i, j, *node) else {
                    continue;
                };
                let course = reach.course();
                let b = course.bounds;
                let [x, z] = reach.from;
                let far = [b.x0 - x, x - b.x1, b.z0 - z, z - b.z1].map(f64::abs);
                extent = extent.max(far.into_iter().fold(0.0, f64::max) * std::f64::consts::SQRT_2);
            }
        }
        extent
    }

    /// The reach of river `node` at lattice position `(i, j)` to its receiver.
    pub(in crate::hydrology) fn reach_at(&self, i: i32, j: i32, node: Node) -> Option<Reach> {
        let (ri, rj, below) = self.receiver_at(i, j, node)?;
        let receiver = self.node(ri, rj)?.1;
        let (from, to) = (self.position_at(i, j), self.position_at(ri, rj));
        let chord = [to[0] - from[0], to[1] - from[1]];
        let length = (chord[0] * chord[0] + chord[1] * chord[1]).sqrt();
        let width = node.width();
        let end_width = match receiver.kind {
            Kind::Sea => width * (1.0 + self.estuary),
            Kind::River if receiver.width() <= 1.5 * width => receiver.width(),
            _ => width,
        };
        let drop = node.level - below;
        let h = mix64(at2(self.seed ^ MEANDER_SALT, self.gx0 + i, self.gz0 + j));
        let fall = node
            .waterfall
            .then(|| crate::to_f32(FALL_AT[0] + (FALL_AT[1] - FALL_AT[0]) * unit(mix64(h))));
        Some(Reach {
            from,
            to,
            tangent: [
                self.tangent(i, j, node).unwrap_or(chord),
                self.tangent(ri, rj, receiver).unwrap_or(chord),
            ],
            meander: self.swing(h, length, width, drop, fall.is_some()),
            s_bend: h & 2 != 0,
            level: [node.level, below],
            width: [width, end_width],
            depth: node.depth(),
            order: node.order,
            fall,
            pool: (0.4 * drop).max(2.0).min(self.pool),
        })
    }

    /// The direction of the river at node `(i, j)`: from the node upstream with the most flow
    /// to the receiver (Catmull-Rom), so the reaches meeting there share it; `None` at nodes
    /// without a receiver.
    fn tangent(&self, i: i32, j: i32, node: Node) -> Option<[f64; 2]> {
        if node.kind == Kind::Sea {
            return None;
        }
        let (ri, rj, _) = self.receiver_at(i, j, node)?;
        let p = self.position_at(i, j);
        let r = self.position_at(ri, rj);
        Some(match DIRS.get(usize::from(node.up)) {
            Some(&(dx, dz)) => {
                let u = self.position_at(i + dx, j + dz);
                [0.5 * (r[0] - u[0]), 0.5 * (r[1] - u[1])]
            }
            None => [r[0] - p[0], r[1] - p[1]],
        })
    }

    /// The meander's swing of a reach `length` long whose river is `width` wide and drops by
    /// `drop`, blocks (signed): wide on flat land, none on steep land or at waterfalls, never
    /// tighter than the river is wide.
    fn swing(&self, h: u64, length: f64, width: f32, drop: f32, fall: bool) -> f32 {
        if fall || length <= 0.0 {
            return 0.0;
        }
        let width = f64::from(width).max(3.0);
        let slope = f64::from(drop.max(0.0)) / length;
        let flat = (1.0 - slope / STEEP_SLOPE).clamp(0.0, 1.0);
        let tightest = length * length / (if h & 2 != 0 { 112.0 } else { 32.0 } * width);
        let size = (0.25 * length).min(2.0 * width + 8.0).min(tightest);
        let side = if h & 1 == 0 { 1.0 } else { -1.0 };
        crate::to_f32(side * f64::from(self.meander) * size * flat * (0.5 + 0.5 * unit(h)))
    }

    /// Moves river nodes towards the middle of their neighbours along the river (upstream the
    /// one with the most flow), a few times over: river courses lose the lattice's steps and
    /// diagonals and swing in wide bends instead.
    /// Returns the direction of each node's main upstream node ([`Node::up`]).
    pub(super) fn smooth_courses(&mut self, flood: &Flood, flow: &[f32], s: &Settings) -> Vec<u8> {
        let n = self.len();
        let river = |k: usize| flow[k] >= s.source_area_km2;
        let mut main_up = vec![usize::MAX; n];
        for &c in &flood.order {
            if let Some(r) = self.neighbour(c, flood.down[c])
                && river(c)
                && main_up
                    .get(r)
                    .is_none_or(|&u| u == usize::MAX || flow[u] < flow[c])
            {
                main_up[r] = c;
            }
        }
        let base: Vec<[f64; 2]> = (0..n).map(|k| self.position(k)).collect();
        // A slow sideways wander first, so straight runs along the lattice bend.
        let wander = |salt: u64| {
            Fractal::new(
                mix64(s.seed ^ salt),
                FractalParams {
                    octaves: 2,
                    frequency: 1.0 / (WANDER_SPACINGS * self.spacing),
                    ..FractalParams::default()
                },
            )
        };
        let (wx, wz) = (wander(1), wander(2));
        let reach = WANDER * self.spacing;
        let mut at: Vec<[f64; 2]> = base
            .iter()
            .enumerate()
            .map(|(k, &[x, z])| {
                if river(k) {
                    [x + reach * wx.sample2(x, z), z + reach * wz.sample2(x, z)]
                } else {
                    [x, z]
                }
            })
            .collect();
        for _ in 0..SMOOTHING_PASSES {
            let last = at.clone();
            for &c in &flood.order {
                let Some(r) = self.neighbour(c, flood.down[c]).filter(|_| river(c)) else {
                    continue;
                };
                let up = last.get(main_up[c]).copied().unwrap_or(last[c]);
                let down = last[r];
                at[c] = [0, 1].map(|d| 0.25 * up[d] + 0.5 * last[c][d] + 0.25 * down[d]);
            }
        }
        let limit = f64::from(i8::MAX);
        self.shifts = base
            .iter()
            .zip(&at)
            .map(|(b, a)| {
                [0, 1].map(|d| {
                    let v = ((a[d] - b[d]) / self.spacing * SHIFT_UNITS).round();
                    #[expect(clippy::cast_possible_truncation, reason = "clamped to i8 first")]
                    let v = v.clamp(-limit, limit) as i8;
                    v
                })
            })
            .collect();
        (0..n)
            .map(|k| {
                (0..8)
                    .find(|&d| main_up[k] != usize::MAX && self.neighbour(k, d) == Some(main_up[k]))
                    .unwrap_or(NONE)
            })
            .collect()
    }
}

fn to_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}
