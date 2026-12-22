//! The course of a river along a [`Reach`]: a Hermite curve between its nodes, swung sideways
//! by a meander, with the width, water level, waterfalls and plunge pools along it, and the
//! islands or gravel bars of its [`Form`]. A pure function of the reach, so every chunk and
//! tile that sees a reach sees the same river.

use soulgen_noise::hash::{at2, mix64, unit};

use crate::role::{Bounds, Form, Reach};

/// Straight pieces a course is measured with: about 6 blocks each on a default lattice, closer
/// than a meander bends.
pub const SEGMENTS: usize = 16;

/// Peak of [`s_swing`]'s polynomial before scaling: its value at `t ≈ 0.28`.
const S_PEAK: f64 = 0.017_88;
/// Where along a reach the last fall of a terraced cascade lies, `0..1`.
pub const LAST_FALL: f64 = 0.85;
/// How much wider a river gets around an island at most, as a share of its width.
const ISLAND_WIDENING: f64 = 1.0;
/// How much wider a braided river gets at most, as a share of its width.
const BRAID_WIDENING: f64 = 1.4;
/// A braided river's depth, as a share of the reach's.
const BRAID_DEPTH: f64 = 0.5;
/// Size of a braided river's gravel bars along the flow and across it, blocks.
const BAR_BLOCKS: [f64; 2] = [32.0, 9.0];

/// How shallow a river's channel gets at most, blocks: water stands in whole blocks, so a
/// shallower channel would break its river into ponds.
const MIN_DEPTH: f64 = 1.0;
/// Half the width of the narrowest channel, blocks: columns this close to a line lie side by
/// side all along it, so the water runs on however the river turns.
const MIN_HALF: f64 = 0.75;
/// How far the line where a river steps down a block wanders along the river, blocks, at most
/// and as a share of half the channel's width; and the size of its bends across the river and
/// along it, blocks.
const RAGGED: (f64, f64) = (3.0, 0.6);
const RAGGED_BLOCKS: [f64; 2] = [12.0, 2.5];
const RAGGED_SALT: u64 = 0x7261_6767_6564;
/// The main thread of a braided river, which no bar closes: how far it swings to either side,
/// as a share of half the channel's width, half its width and the width of its slopes, blocks.
const THREAD: (f64, f64, f64) = (0.5, 1.5, 1.5);
const THREAD_SALT: u64 = 0x7468_7265_6164;

/// A reach's course as points along it, for finding the nearest point of a column.
#[derive(Debug, Clone, Copy)]
pub struct Course {
    points: [[f64; 2]; SEGMENTS + 1],
    /// A rectangle holding the course's middle line.
    pub bounds: Bounds,
}

/// A reach's channel at a column ([`Reach::channel`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Channel {
    /// Where along the course the column lies, `0..=1`.
    pub t: f64,
    /// Distance from the course's middle line, blocks.
    pub distance: f64,
    /// Half the channel's width there, blocks.
    pub half_width: f64,
    /// The water level there: the water's surface is the whole block below.
    pub level: f32,
    /// The channel's floor (or the plunge pool's) if the column lies in the channel, else
    /// `None`: at least a block below the water's surface, but above it on islands and gravel
    /// bars.
    pub bed: Option<f64>,
    /// Whether the column lies in a plunge pool below a waterfall.
    pub pool: bool,
    /// The water level above the waterfall whose pool the column lies in, else `level`.
    pub upper: f32,
}

impl Reach {
    /// The point of the course at `t` (`0` at `from`, `1` at `to`).
    pub fn point(&self, t: f64) -> [f64; 2] {
        let (t2, t3) = (t * t, t * t * t);
        let (h00, h10) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t);
        let (h01, h11) = (3.0 * t2 - 2.0 * t3, t3 - t2);
        let [t0, t1] = self.tangent;
        let (dx, dz) = (self.to[0] - self.from[0], self.to[1] - self.from[1]);
        let length = (dx * dx + dz * dz).sqrt();
        let swing = if length > 0.0 {
            f64::from(self.meander) * self.swing(t) / length
        } else {
            0.0
        };
        [
            h00 * self.from[0] + h10 * t0[0] + h01 * self.to[0] + h11 * t1[0] + dz * swing,
            h00 * self.from[1] + h10 * t0[1] + h01 * self.to[1] + h11 * t1[1] - dx * swing,
        ]
    }

    /// The water level at `t`: falling evenly, or at once at each waterfall.
    pub fn level_at(&self, t: f64) -> f32 {
        let [a, b] = self.level;
        match self.falls_above(t) {
            Some(n) => self.step_level(n),
            None if self.fall.is_some() => a,
            None => a + (b - a) * narrow(t),
        }
    }

    /// The channel's width at `t`, blocks: wider around islands and in braided reaches.
    pub fn width_at(&self, t: f64) -> f64 {
        let [a, b] = self.width.map(f64::from);
        (a + (b - a) * t * t) * (1.0 + self.widening() * bulge(t))
    }

    /// Where along the course the waterfall `k` (from 0) lies.
    pub fn fall_at(&self, k: u8) -> Option<f64> {
        let first = f64::from(self.fall?);
        let steps = self.steps.max(1);
        if k >= steps {
            return None;
        }
        let gap = (LAST_FALL - first).max(0.0) / f64::from(steps - 1).max(1.0);
        Some(first + gap * f64::from(k))
    }

    /// How many waterfalls lie at or above `t` along the course, `None` if none.
    fn falls_above(&self, t: f64) -> Option<u8> {
        let mut n = None;
        for k in 0..self.steps.max(1) {
            match self.fall_at(k) {
                Some(at) if at <= t => n = Some(k + 1),
                _ => break,
            }
        }
        n
    }

    /// The water level below the `n`th waterfall (0: above the first).
    fn step_level(&self, n: u8) -> f32 {
        let [a, b] = self.level;
        let share = f32::from(n) / f32::from(self.steps.max(1));
        a + (b - a) * share.min(1.0)
    }

    /// How much wider the channel gets in the middle of the reach, as a share of its width.
    fn widening(&self) -> f64 {
        match self.form {
            Form::Island => ISLAND_WIDENING,
            Form::Braided => BRAID_WIDENING,
            Form::Plain | Form::Oxbow | Form::Delta => 0.0,
        }
    }

    /// Whether the water falls as a waterfall along the reach.
    pub fn waterfall(&self) -> bool {
        self.fall.is_some()
    }

    /// The course as points, for [`Course::nearest`] and [`Reach::channel`].
    pub fn course(&self) -> Course {
        let mut points = [[0.0; 2]; SEGMENTS + 1];
        let mut bounds = Bounds {
            x0: f64::INFINITY,
            z0: f64::INFINITY,
            x1: f64::NEG_INFINITY,
            z1: f64::NEG_INFINITY,
        };
        for (i, p) in (0_u32..).zip(points.iter_mut()) {
            *p = self.point(f64::from(i) / segments());
            bounds.x0 = bounds.x0.min(p[0]);
            bounds.z0 = bounds.z0.min(p[1]);
            bounds.x1 = bounds.x1.max(p[0]);
            bounds.z1 = bounds.z1.max(p[1]);
        }
        Course { points, bounds }
    }

    /// The widest the channel or its plunge pool reaches from the course's middle line, blocks.
    pub fn reach_blocks(&self) -> f64 {
        let widest = f64::from(self.width[0].max(self.width[1])) * (1.0 + self.widening());
        widest.max(self.pool_radius())
    }

    /// The channel at `(x, z)`, whose course is `course`; `None` farther than `margin` beyond the
    /// channel's edge.
    pub fn channel(&self, course: &Course, x: f64, z: f64, margin: f64) -> Option<Channel> {
        let pad = self.reach_blocks() + margin;
        let b = &course.bounds;
        if x < b.x0 - pad || x > b.x1 + pad || z < b.z0 - pad || z > b.z1 + pad {
            return None;
        }
        let (side, t) = course.nearest_signed(x, z);
        let distance = side.abs();
        let half_width = (self.width_at(t) * 0.5).max(MIN_HALF);
        let pool = self.pool_at(t, x, z);
        if distance >= half_width + margin && pool.is_none() {
            return None;
        }
        let level = if self.fall.is_some() {
            self.level_at(t)
        } else {
            self.level_at(t + self.ragged(t, side, half_width))
        };
        let bed = (distance < half_width).then(|| self.bed(t, side, half_width, level));
        let (level, upper, bed) = match pool {
            Some((floor, level, upper)) => {
                (level, upper, Some(bed.map_or(floor, |b| b.min(floor))))
            }
            None => (level, level, bed),
        };
        Some(Channel {
            t,
            distance,
            half_width,
            level,
            bed,
            pool: pool.is_some(),
            upper,
        })
    }

    /// How far along the course the level at `t`, `side` blocks beside its middle line, runs
    /// ahead: the line where the river steps down bends, never straight across it.
    fn ragged(&self, t: f64, side: f64, half: f64) -> f64 {
        let length = self.length();
        let n = bars(
            self.seed() ^ RAGGED_SALT,
            t * length / RAGGED_BLOCKS[0],
            side / RAGGED_BLOCKS[1],
        );
        RAGGED.0.min(RAGGED.1 * half) * (2.0 * n - 1.0) / length
    }

    /// The straight distance between the reach's nodes, at least a block.
    fn length(&self) -> f64 {
        let (dx, dz) = (self.to[0] - self.from[0], self.to[1] - self.from[1]);
        (dx * dx + dz * dz).sqrt().max(1.0)
    }

    /// The channel's floor at `t`, `side` blocks beside the course's middle line (left of the
    /// flow where positive) inside a channel `2 half` wide with water at `level`.
    fn bed(&self, t: f64, side: f64, half: f64, level: f32) -> f64 {
        // Below the water's surface, not its level: a level just above a whole block would
        // leave a shallow channel dry.
        let (level, depth) = (f64::from(level).floor(), f64::from(self.depth));
        let s = side.abs() / half;
        let parabola = |depth: f64| level - (depth * (1.0 - s * s)).max(MIN_DEPTH);
        match self.form {
            Form::Island => {
                // The island grows from the channel's floor in the middle of the widening; two
                // arms of about the river's width run on either side of it.
                let island = half / (1.0 + ISLAND_WIDENING) * ((bulge(t) - 0.3) / 0.7).max(0.0);
                let d = side.abs();
                if d < island {
                    let u = d / island;
                    level - 0.5 + 3.5 * (1.0 - u * u).sqrt()
                } else if island > 0.0 {
                    let u = (d - island) / (half - island);
                    level - 0.5 - (depth - 0.5) * (std::f64::consts::PI * u).sin()
                } else {
                    parabola(depth)
                }
            }
            Form::Braided => {
                // Gravel bars stretched along the flow rise just above the water, but for a
                // main thread winding between them.
                let floor = parabola(depth * BRAID_DEPTH);
                let along = t * self.length() / BAR_BLOCKS[0];
                let n = bars(self.seed(), along, side / BAR_BLOCKS[1]);
                let (swing, core, slope) = THREAD;
                let thread =
                    swing * half * (2.0 * bars(self.seed() ^ THREAD_SALT, along, 0.0) - 1.0);
                let fade = ((0.85 - s) / 0.15).clamp(0.0, 1.0)
                    * ((bulge(t) - 0.2) / 0.3).clamp(0.0, 1.0)
                    * (((side - thread).abs() - core) / slope).clamp(0.0, 1.0);
                let bar = level - 1.0 + 14.0 * (n - 0.5);
                floor.max(floor + (bar.min(level + 2.0) - floor) * fade)
            }
            Form::Plain | Form::Oxbow | Form::Delta => parabola(depth),
        }
    }

    /// A number of the reach for its noise: the same for every chunk that sees it.
    pub fn seed(&self) -> u64 {
        mix64(self.from[0].to_bits() ^ self.from[1].to_bits().rotate_left(29))
    }

    /// Radius of the plunge pool, blocks (0 without a waterfall).
    fn pool_radius(&self) -> f64 {
        if self.fall.is_none() {
            return 0.0;
        }
        0.6 * f64::from(self.width[0]) + 3.0
    }

    /// The pool at `(x, z)` at `t` along the course, if the column lies in one: a bowl just
    /// below the last fall above `t`, as deep as [`Reach::pool`] below the channel's floor in
    /// its middle. Its floor, its water level and the level above its fall.
    fn pool_at(&self, t: f64, x: f64, z: f64) -> Option<(f64, f32, f32)> {
        let n = self.falls_above(t)?;
        let fall = self.fall_at(n - 1)?;
        let radius = self.pool_radius();
        let [cx, cz] = self.point((fall + 0.5 * radius / self.length()).min(1.0));
        let d2 = ((cx - x) * (cx - x) + (cz - z) * (cz - z)) / (radius * radius);
        let level = self.step_level(n);
        (d2 < 1.0).then(|| {
            let floor =
                f64::from(level) - f64::from(self.depth) - f64::from(self.pool) * (1.0 - d2);
            (floor, level, self.step_level(n - 1))
        })
    }

    /// The sideways swing at `t`, `-1..=1`: zero with zero slope at both ends.
    fn swing(&self, t: f64) -> f64 {
        let bump = t * t * (1.0 - t) * (1.0 - t);
        if self.s_bend {
            bump * (1.0 - 2.0 * t) / S_PEAK
        } else {
            16.0 * bump
        }
    }
}

impl Course {
    /// The distance from `(x, z)` to the course's middle line, and where along it (`0..=1`)
    /// the nearest point lies.
    pub fn nearest(&self, x: f64, z: f64) -> (f64, f64) {
        let (side, t) = self.nearest_signed(x, z);
        (side.abs(), t)
    }

    /// [`Course::nearest`] with the distance signed: positive to the left of the flow.
    pub fn nearest_signed(&self, x: f64, z: f64) -> (f64, f64) {
        let (mut best, mut at, mut left) = (f64::INFINITY, 0.0, true);
        for (i, pair) in (0_u32..).zip(self.points.windows(2)) {
            let ([ax, az], [bx, bz]) = (pair[0], pair[1]);
            let (dx, dz) = (bx - ax, bz - az);
            let length2 = dx * dx + dz * dz;
            let s = if length2 > 0.0 {
                (((x - ax) * dx + (z - az) * dz) / length2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (px, pz) = (ax + dx * s - x, az + dz * s - z);
            let d2 = px * px + pz * pz;
            if d2 < best {
                best = d2;
                at = (f64::from(i) + s) / segments();
                // Left of the flow as the meander's swing: towards (dz, -dx).
                left = dz * (x - ax) - dx * (z - az) > 0.0;
            }
        }
        let distance = best.sqrt();
        (if left { distance } else { -distance }, at)
    }
}

/// 0 at both ends of a reach, 1 in its middle, with zero slope at the ends: how far a reach
/// widens around an island or for braids.
fn bulge(t: f64) -> f64 {
    let s = (std::f64::consts::PI * t.clamp(0.0, 1.0)).sin();
    s * s
}

/// Smooth value noise in `0..1` for a braided river's bars at `(u, v)` (in bar sizes).
fn bars(seed: u64, u: f64, v: f64) -> f64 {
    let (fu, fv) = (u.floor(), v.floor());
    let (su, sv) = (smooth(u - fu), smooth(v - fv));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bar cells along one reach are few"
    )]
    let (iu, iv) = (fu as i32, fv as i32);
    let at = |du: i32, dv: i32| unit(at2(seed, iu + du, iv + dv));
    let a = at(0, 0) + (at(1, 0) - at(0, 0)) * su;
    let b = at(0, 1) + (at(1, 1) - at(0, 1)) * su;
    a + (b - a) * sv
}

fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// `t` narrowed so the water keeps its level near both nodes, where reaches meet and join.
fn narrow(t: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a share in 0..=1 needs no more precision"
    )]
    let t = ((t - 0.15) / 0.7).clamp(0.0, 1.0) as f32;
    t
}

#[expect(clippy::cast_precision_loss, reason = "a small constant")]
fn segments() -> f64 {
    SEGMENTS as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reach() -> Reach {
        Reach {
            from: [0.0, 0.0],
            to: [64.0, 0.0],
            tangent: [[64.0, 0.0], [64.0, 0.0]],
            meander: 10.0,
            s_bend: false,
            level: [80.0, 70.0],
            width: [6.0, 6.0],
            depth: 3.0,
            order: 1,
            fall: Some(0.5),
            steps: 1,
            pool: 4.0,
            form: Form::Plain,
        }
    }

    /// The course runs through both nodes, swings sideways in between, and columns on it lie
    /// in the channel at its level; below the fall, the pool is deeper.
    #[test]
    fn courses_meet_their_nodes_and_carry_the_channel() {
        let r = reach();
        assert_eq!(r.point(0.0), r.from);
        assert_eq!(r.point(1.0), r.to);
        let middle = r.point(0.5);
        assert!((middle[1] + 10.0).abs() < 1e-9, "{middle:?}");
        let course = r.course();
        let above = r.point(0.3);
        let c = r.channel(&course, above[0], above[1], 0.0).unwrap();
        assert!(c.distance < 0.5 && !c.pool);
        assert_eq!(c.level, 80.0);
        assert!((c.bed.unwrap() - 77.0).abs() < 0.1);
        let below = r.point(0.55);
        let c = r.channel(&course, below[0], below[1], 0.0).unwrap();
        assert!(c.pool);
        assert_eq!(c.level, 70.0);
        assert!(c.bed.unwrap() < 67.0 - 2.0);
        assert!(r.channel(&course, 32.0, 40.0, 2.0).is_none());
    }

    /// A terraced cascade steps down evenly from fall to fall, each into its own pool, and
    /// a river island stands above the water between two arms.
    #[test]
    fn cascades_step_down_and_islands_split_the_river() {
        let r = Reach {
            meander: 0.0,
            fall: Some(0.25),
            steps: 3,
            ..reach()
        };
        let levels: Vec<f32> = [0.2, 0.3, 0.6, 0.9]
            .iter()
            .map(|&t| r.level_at(t))
            .collect();
        assert!(
            levels.iter().zip(&levels[1..]).all(|(a, b)| a > b),
            "{levels:?}"
        );
        assert!((levels[1] - (80.0 - 10.0 / 3.0)).abs() < 1e-3, "{levels:?}");
        assert_eq!(levels[3], 70.0);
        let course = r.course();
        let below = r.point(r.fall_at(1).unwrap() + 0.02);
        let c = r.channel(&course, below[0], below[1], 0.0).unwrap();
        assert!(c.pool && c.upper > c.level, "{c:?}");
        let island = Reach {
            fall: None,
            meander: 0.0,
            width: [16.0, 16.0],
            form: Form::Island,
            level: [70.0, 70.0],
            ..reach()
        };
        let course = island.course();
        let middle = island.channel(&course, 32.0, 0.0, 0.0).unwrap();
        assert!(middle.bed.unwrap() > 70.0, "{middle:?}");
        let arm = island.channel(&course, 32.0, 12.0, 0.0).unwrap();
        assert!(arm.bed.unwrap() < 69.0, "{arm:?}");
    }

    /// However shallow a river, whatever its form and direction, and wherever its level lies
    /// between two whole blocks, its water runs on side by side from end to end, over every
    /// step down: rows of blocks used to cross shallow and braided rivers below each step.
    #[test]
    #[expect(clippy::cast_possible_truncation, reason = "a reach 64 blocks long")]
    fn water_runs_on_over_every_step() {
        let forms = [Form::Plain, Form::Braided, Form::Island];
        for (k, turn) in (0_u32..24).map(|k| (k, f64::from(k) * 0.27)) {
            let form = forms[k as usize % 3];
            let (width, depth) = match form {
                Form::Plain => (1.0, 1.0),
                Form::Braided => (8.0, 3.6),
                _ => (16.0, 6.0),
            };
            let to = [64.0 * turn.cos(), 64.0 * turn.sin()];
            let r = Reach {
                to,
                tangent: [to, to],
                level: [86.3, 82.9],
                width: [width, width],
                depth,
                fall: None,
                form,
                ..reach()
            };
            let course = r.course();
            let wet = |[x, z]: [i32; 2]| {
                r.channel(&course, f64::from(x) + 0.5, f64::from(z) + 0.5, 0.0)
                    .is_some_and(|c| c.bed.is_some_and(|b| b.ceil() < f64::from(c.level).floor()))
            };
            let at = |t: f64| r.point(t).map(|v| v.floor() as i32);
            let (mut seen, mut stack) = (vec![at(0.05)], vec![at(0.05)]);
            assert!(wet(seen[0]), "{form:?} {k}: dry at its start");
            while let Some([x, z]) = stack.pop() {
                for n in [[x + 1, z], [x - 1, z], [x, z + 1], [x, z - 1]] {
                    if wet(n) && !seen.contains(&n) {
                        seen.push(n);
                        stack.push(n);
                    }
                }
            }
            assert!(seen.contains(&at(0.95)), "{form:?} {k}: broken off");
        }
    }
}
