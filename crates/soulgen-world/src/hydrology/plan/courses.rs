//! The courses of a plan's rivers: river nodes moved so courses wander and lose the lattice's
//! steps, and each river node's reach to its receiver as a curve ([`Reach`]).

use soulgen_core::course::LAST_FALL;
use soulgen_core::role::{Form, Reach};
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
/// Salts of the hashes choosing cascades and each [`Form`].
const CASCADE_SALT: u64 = 0x6361_7363_6164_6573;
const FORM_SALT: u64 = 0x666f_726d_7321;
/// Width from which a river runs down a big drop as rapids rather than a waterfall, blocks.
const WIDE_RIVER: f32 = 8.0;
/// Steepest slope of the water in rapids, blocks per block.
const RAPIDS_SLOPE: f64 = 0.35;
/// The most falls of a terraced cascade.
const MAX_STEPS: f32 = 8.0;
/// Widths a river needs for islands, braids, oxbow lakes and deltas, blocks.
const ISLAND_WIDTH: f32 = 12.0;
const BRAID_WIDTH: f32 = 5.0;
const OXBOW_WIDTH: f32 = 5.0;
const DELTA_WIDTH: f32 = 8.0;
/// Slopes of the water (blocks per block) braided rivers run on: below mountains, on gravel.
const BRAID_SLOPE: [f64; 2] = [0.012, 0.07];
/// Steepest slope of the water around a river island, blocks per block.
const ISLAND_SLOPE: f64 = 0.02;
/// Highest a river's level may lie above the sea for its mouth to fan into a delta, blocks.
const DELTA_HEIGHT: f32 = 3.0;
/// Lattice nodes per side of the stretches that braid together.
const BRAID_STRETCH: i32 = 4;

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
        let (fall, steps) = node
            .fall()
            .map_or((None, 1), |(at, steps)| (Some(at), steps));
        let meander = self.swing(h, length, width, drop, fall.is_some());
        let form = match fall {
            Some(_) => Form::Plain,
            // An oxbow lake lies beside a single bend.
            None => match self.form(i, j, node, receiver, length, drop, meander) {
                Form::Oxbow if h & 2 != 0 => Form::Plain,
                form => form,
            },
        };
        Some(Reach {
            from,
            to,
            tangent: [
                self.tangent(i, j, node).unwrap_or(chord),
                self.tangent(ri, rj, receiver).unwrap_or(chord),
            ],
            meander,
            s_bend: h & 2 != 0,
            level: [node.level, below],
            width: [width, end_width],
            depth: node.depth(),
            order: node.order,
            fall,
            steps,
            pool: (0.4 * drop / f32::from(steps)).max(2.0).min(self.pool),
            form,
        })
    }

    /// Places the waterfalls of the river nodes dropping more than the waterfall threshold
    /// ([`Self::falls`]).
    pub(super) fn place_falls(&mut self) {
        for k in 0..self.nodes.len() {
            let node = self.nodes[k];
            if node.kind != Kind::River || node.fall().is_none() {
                continue;
            }
            let (i, j) = (to_i32(k % self.width), to_i32(k / self.width));
            let Some((ri, rj, below)) = self.receiver_at(i, j, node) else {
                continue;
            };
            let Some((_, receiver)) = self.node(ri, rj) else {
                continue;
            };
            let (from, to) = (self.position_at(i, j), self.position_at(ri, rj));
            let length = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt();
            // A curtain as wide as a big river looks like a dam's spillway: where the reach
            // is long enough, it runs down as rapids instead.
            if node.width() >= WIDE_RIVER && f64::from(node.level - below) <= RAPIDS_SLOPE * length
            {
                self.nodes[k].fall = 0;
                continue;
            }
            let h = mix64(at2(self.seed ^ MEANDER_SALT, self.gx0 + i, self.gz0 + j));
            let (at, steps) = self.falls(h, node, receiver, node.level - below, length);
            self.nodes[k].set_fall(at, steps);
        }
    }

    /// Where the first waterfall of a reach `length` long dropping by `drop` lies and in how
    /// many falls it drops. Into the valley of a bigger river, the water falls where the
    /// valley's wall drops below its level, and the rest of the reach runs in a gorge; big
    /// drops step down as terraced cascades where the reach has room for their pools.
    fn falls(&self, h: u64, node: Node, receiver: Node, drop: f32, length: f64) -> (f32, u8) {
        let mut first = FALL_AT[0] + (FALL_AT[1] - FALL_AT[0]) * unit(mix64(h));
        if receiver.kind == Kind::River && receiver.width() > 1.5 * node.width() && length > 0.0 {
            let wall = 1.5 * f64::from(receiver.width())
                + f64::from((drop - 1.0).max(0.0) / self.valley_slope.max(0.1));
            first = (1.0 - wall / length).clamp(0.2, FALL_AT[1]);
        }
        let mut steps = 1.0;
        let f = self.forms;
        if drop >= 2.0 * f.cascade_step && unit(mix64(h ^ CASCADE_SALT)) < f64::from(f.cascades) {
            let pool = 2.0 * (0.6 * f64::from(node.width()) + 3.0) + 2.0;
            let room = ((LAST_FALL - first).max(0.0) * length / pool).floor() + 1.0;
            steps = (drop / f.cascade_step)
                .round()
                .min(MAX_STEPS)
                .min(crate::to_f32(room))
                .max(1.0);
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "between 1 and MAX_STEPS"
        )]
        let steps = steps as u8;
        (crate::to_f32(first), steps)
    }

    /// The [`Form`] of the reach of river `node` at `(i, j)` to `receiver`, `length` blocks
    /// long, dropping by `drop`, swinging by `meander`: rare shapes where the river fits them.
    #[expect(
        clippy::too_many_arguments,
        reason = "the reach's parts, computed once by its caller"
    )]
    fn form(
        &self,
        i: i32,
        j: i32,
        node: Node,
        receiver: Node,
        length: f64,
        drop: f32,
        meander: f32,
    ) -> Form {
        let f = self.forms;
        let (gx, gz) = (self.gx0 + i, self.gz0 + j);
        let roll = |salt: u64| crate::to_f32(unit(at2(self.seed ^ FORM_SALT ^ salt, gx, gz)));
        let width = node.width();
        let slope = f64::from(drop.max(0.0)) / length.max(1.0);
        if receiver.kind == Kind::Sea
            && width >= DELTA_WIDTH
            && node.level <= self.sea_level() + DELTA_HEIGHT
            && roll(1) < f.deltas
        {
            return Form::Delta;
        }
        if receiver.kind == Kind::River
            && width >= ISLAND_WIDTH
            && slope < ISLAND_SLOPE
            && roll(2) < f.islands
        {
            return Form::Island;
        }
        // Braids come in stretches of the river, not reach by reach.
        let stretch = crate::to_f32(unit(at2(
            self.seed ^ FORM_SALT,
            gx.div_euclid(BRAID_STRETCH),
            gz.div_euclid(BRAID_STRETCH),
        )));
        if receiver.kind == Kind::River
            && width >= BRAID_WIDTH
            && (BRAID_SLOPE[0]..BRAID_SLOPE[1]).contains(&slope)
            && stretch < f.braided
        {
            return Form::Braided;
        }
        if width >= OXBOW_WIDTH && meander.abs() >= width && roll(3) < f.oxbows {
            return Form::Oxbow;
        }
        Form::Plain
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
    pub(super) fn swing(&self, h: u64, length: f64, width: f32, drop: f32, fall: bool) -> f32 {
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
