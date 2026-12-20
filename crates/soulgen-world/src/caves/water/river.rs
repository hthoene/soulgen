//! Underground rivers (C10): a gallery 4–10 blocks wide winding 200–800 blocks through the
//! rock, its water stepping down from reach to reach with a small fall at each step, a bank to
//! walk on beside it, rising at a spring and ending in a deep sump. In karst some leave as a
//! spring pool in a mouth on a valley side (a resurgence) or begin under a shaft beside a
//! surface river (a ponor).
//!
//! The river's line is a list of points; a column belongs to its nearest stretch. Everything
//! about the water (its outline, bed and level) is a pure function of the column, so the
//! surface hook fills and seals it the same in every chunk.

use soulgen_core::cave::Opening;

use super::block;
use crate::caves::caverns::{Box3, ROCK, between, count, noise1, noise2, sub, unit, whole};

/// Blocks between two points of the line.
const SPACING: f64 = 14.0;
/// How far the outline is pushed around by noise, in blocks.
const WARP: f64 = 2.0;
/// Blocks of run per block of drop where the bank climbs a step: walkable.
const RAMP: f64 = 2.5;
/// The longest outlet beyond the river's end, in blocks.
const OUTLET: f64 = 160.0;

/// One point of the river's line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    pub(crate) x: f64,
    pub(crate) z: f64,
    /// Blocks along the line from its first point.
    s: f64,
    /// Half the width of its channel; 0 where the gallery runs dry (an outlet).
    half: f64,
    /// Width of the bank on its left and right.
    banks: [f64; 2],
    /// Blocks the gallery rises above its water.
    height: f64,
    /// Blocks the channel is deep at most.
    deep: f64,
}

/// An underground river.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct River {
    points: Vec<Point>,
    /// Where along the line each step lies, from the spring down.
    steps: Vec<f64>,
    /// The water level of each reach: one more than steps.
    levels: Vec<f64>,
    bounds: Box3,
    seed: u64,
}

/// Where a column lies against the river.
struct At {
    /// Blocks along the line.
    s: f64,
    /// Blocks right of the line (negative: left).
    lateral: f64,
    half: f64,
    banks: [f64; 2],
    height: f64,
    deep: f64,
}

impl River {
    /// A river along `line` (columns from the spring to the end) whose first reach stands at
    /// `level`, with `wet` of its points holding water (the rest an outlet), drawn from `seed`.
    pub(crate) fn new(line: &[[f64; 2]], wet: usize, level: f64, seed: u64) -> Option<Self> {
        if line.len() < 3 || wet < 3 {
            return None;
        }
        let mut points = Vec::with_capacity(line.len());
        let mut s = 0.0;
        for (i, p) in line.iter().enumerate() {
            if let Some(prev) = i.checked_sub(1).and_then(|j| line.get(j)) {
                s += (p[0] - prev[0]).hypot(p[1] - prev[1]);
            }
            let ps = sub(seed, 100 + i as u64);
            // Pools now and then: wider and deeper.
            let pool = unit(ps, 1) < 0.15;
            let last = i + 1 == wet;
            let half = if i >= wet {
                0.0
            } else if pool || last {
                between(ps, 2, 4.0, 6.0)
            } else {
                between(ps, 3, 2.0, 4.5)
            };
            // The bank changes sides now and then, so the walk crosses on shallows.
            let side = noise1(sub(seed, 1), s, 90.0);
            let wide = between(ps, 4, 2.0, 4.0);
            let banks = if i >= wet {
                [3.0, 3.0]
            } else if side > 0.0 {
                [1.0, wide]
            } else {
                [wide, 1.0]
            };
            points.push(Point {
                x: p[0],
                z: p[1],
                s,
                half,
                banks,
                height: between(ps, 5, 5.0, 9.0),
                deep: if last {
                    between(ps, 6, 4.0, 7.0)
                } else if pool {
                    between(ps, 6, 2.5, 4.0)
                } else {
                    between(ps, 6, 1.0, 2.5)
                },
            });
        }
        let length = points.get(wet - 1)?.s;
        let reaches = 3 + whole(length / between(seed, 2, 60.0, 110.0));
        let mut steps = Vec::with_capacity(reaches);
        let mut levels = vec![level];
        let mut at = 0.0;
        for k in 1..reaches {
            at = (length * count(k) / count(reaches)
                + between(sub(seed, 200 + k as u64), 1, -0.3, 0.3) * length / count(reaches))
            .max(at + 20.0);
            if at > length - 20.0 {
                break;
            }
            steps.push(at);
            let drop = 1 + whole(between(sub(seed, 300 + k as u64), 1, 0.0, 3.99));
            levels.push(levels[levels.len() - 1] - count(drop));
        }
        let mut bounds = Box3 {
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
        };
        let low = levels.last().copied().unwrap_or(level);
        for p in &points {
            let reach = p.half + p.banks[0].max(p.banks[1]) + WARP + 2.0;
            bounds.min[0] = bounds.min[0].min(p.x - reach);
            bounds.max[0] = bounds.max[0].max(p.x + reach);
            bounds.min[2] = bounds.min[2].min(p.z - reach);
            bounds.max[2] = bounds.max[2].max(p.z + reach);
            bounds.max[1] = bounds.max[1].max(level + 2.0 + p.height);
        }
        bounds.min[1] = low - 10.0;
        Some(Self {
            points,
            steps,
            levels,
            bounds,
            seed,
        })
    }

    /// A box holding its air.
    pub(crate) fn bounds(&self) -> Box3 {
        self.bounds
    }

    /// Boxes holding its air, stretch by stretch.
    pub(crate) fn pieces(&self) -> impl Iterator<Item = Box3> + '_ {
        let (y0, y1) = (self.bounds.min[1], self.bounds.max[1]);
        self.points.windows(2).map(move |w| {
            let reach = w
                .iter()
                .map(|p| p.half + p.banks[0].max(p.banks[1]) + WARP + 2.0)
                .fold(0.0, f64::max);
            Box3 {
                min: [w[0].x.min(w[1].x) - reach, y0, w[0].z.min(w[1].z) - reach],
                max: [w[0].x.max(w[1].x) + reach, y1, w[0].z.max(w[1].z) + reach],
            }
        })
    }

    /// The first point: its spring.
    pub(crate) fn spring(&self) -> [f64; 2] {
        self.points.first().map_or([0.0; 2], |p| [p.x, p.z])
    }

    /// Points an approach may start from, with their water level: halfway along, the spring
    /// and the last point with water.
    pub(crate) fn landings(&self) -> Vec<([f64; 2], f64)> {
        let wet = self.points.iter().rposition(|p| p.half > 0.0).unwrap_or(0);
        [self.points.len() / 2, 0, wet]
            .into_iter()
            .filter_map(|i| self.points.get(i))
            .map(|p| ([p.x, p.z], self.level(p.s)))
            .collect()
    }

    /// The last point: where an outlet opens, if the river has one.
    pub(crate) fn outlet(&self) -> Option<Opening> {
        let p = self.points.last()?;
        (p.half <= 0.0).then(|| Opening {
            x: block(p.x),
            z: block(p.z),
            radius: 3,
            y: block(self.levels.last().copied().unwrap_or(0.0) + 1.0),
        })
    }

    /// The water level of its last reach.
    pub(crate) fn end_level(&self) -> f64 {
        self.levels.last().copied().unwrap_or(0.0)
    }

    /// The water level of the reach `s` blocks along the line.
    fn level(&self, s: f64) -> f64 {
        let k = self.steps.iter().filter(|&&at| at <= s).count();
        self.levels[k.min(self.levels.len() - 1)]
    }

    /// The bank's floor `s` blocks along: the reach's level, climbing each step downstream of
    /// it at a walkable grade.
    fn bank(&self, s: f64) -> f64 {
        let k = self.steps.iter().filter(|&&at| at <= s).count();
        let level = self.levels[k.min(self.levels.len() - 1)];
        let Some(k) = k.checked_sub(1) else {
            return level;
        };
        let drop = self.levels[k] - level;
        let up = (1.0 - (s - self.steps[k]) / (drop * RAMP)).max(0.0);
        level + drop * up
    }

    /// The nearest stretch of the line to column `(x, z)`, warped.
    fn at(&self, x: f64, z: f64) -> Option<At> {
        let wx = x + WARP * noise2(sub(self.seed, 3), x, z, 13.0);
        let wz = z + WARP * noise2(sub(self.seed, 4), x, z, 13.0);
        let mut best: Option<(f64, At)> = None;
        for w in self.points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let reach =
                a.half.max(b.half) + a.banks[0].max(b.banks[0]).max(a.banks[1].max(b.banks[1]));
            if wx < a.x.min(b.x) - reach - 1.0
                || wx > a.x.max(b.x) + reach + 1.0
                || wz < a.z.min(b.z) - reach - 1.0
                || wz > a.z.max(b.z) + reach + 1.0
            {
                continue;
            }
            let (ex, ez) = (b.x - a.x, b.z - a.z);
            let len2 = (ex * ex + ez * ez).max(1e-9);
            let t = (((wx - a.x) * ex + (wz - a.z) * ez) / len2).clamp(0.0, 1.0);
            let (px, pz) = (a.x + ex * t, a.z + ez * t);
            let dist = (wx - px).hypot(wz - pz);
            if best.as_ref().is_some_and(|(d, _)| *d <= dist) {
                continue;
            }
            let lerp = |u: f64, v: f64| u + (v - u) * t;
            let side = (ex * (wz - a.z) - ez * (wx - a.x)).signum();
            best = Some((
                dist,
                At {
                    s: lerp(a.s, b.s),
                    lateral: side * dist,
                    half: if a.half <= 0.0 || b.half <= 0.0 {
                        if t < 0.5 { a.half } else { b.half }
                    } else {
                        lerp(a.half, b.half)
                    },
                    banks: [lerp(a.banks[0], b.banks[0]), lerp(a.banks[1], b.banks[1])],
                    height: lerp(a.height, b.height),
                    deep: lerp(a.deep, b.deep),
                },
            ));
        }
        best.map(|(_, at)| at)
    }

    /// The step's position along the line at `(x, z)`: its sill wanders across the channel.
    fn along(&self, at: &At, x: f64, z: f64) -> f64 {
        at.s + 1.5 * noise2(sub(self.seed, 5), x, z, 4.0)
    }

    /// Y of the channel's bed at `at`, where it has one.
    fn bed(&self, at: &At, x: f64, z: f64, level: f64) -> Option<f64> {
        if at.half <= 0.0 || at.lateral.abs() >= at.half {
            return None;
        }
        let q = at.lateral / at.half;
        let rough = 0.6 * noise2(sub(self.seed, 6), x, z, 5.0);
        Some(level - 0.6 - at.deep * (1.0 - q * q) + rough)
    }

    /// The depth of its air at `pos` (positive in air).
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let [x, y, z] = pos;
        let Some(at) = self.at(x, z) else {
            return ROCK;
        };
        let s = self.along(&at, x, z);
        let level = self.level(s);
        let bank = self.bank(s);
        let [left, right] = at.banks;
        let centre = (right - left) / 2.0;
        let half = at.half + f64::midpoint(left, right);
        let off = at.lateral - centre;
        let floor = match self.bed(&at, x, z, level) {
            Some(bed) => bed,
            None => bank + 0.5 + 0.4 * noise2(sub(self.seed, 7), x, z, 6.0),
        };
        let q = (off.abs() / half).min(1.0);
        let ceiling = bank
            + 1.0
            + at.height * (1.0 - q * q * q * q).sqrt()
            + 1.2 * noise2(sub(self.seed, 8), x, z, 9.0);
        (half - off.abs()).min(y - floor).min(ceiling - y)
    }

    /// The lowest water block and the surface at `(x, z)`, inside its channel.
    pub(crate) fn pool(&self, x: f64, z: f64) -> Option<(f64, f64)> {
        let at = self.at(x, z)?;
        let level = self.level(self.along(&at, x, z));
        let bed = self.bed(&at, x, z, level)?.ceil();
        (bed <= level).then_some((bed, level))
    }
}

/// The line of a river from `start` along `angle` for `length` blocks, meandering; its points
/// [`SPACING`] apart.
pub(crate) fn line(start: [f64; 2], angle: f64, length: f64, seed: u64) -> Vec<[f64; 2]> {
    let n = whole(length / SPACING).max(3);
    let mut out = Vec::with_capacity(n + 1);
    let mut p = start;
    out.push(p);
    for i in 1..=n {
        let s = count(i) * SPACING;
        let a =
            angle + 0.9 * noise1(sub(seed, 9), s, 140.0) + 0.35 * noise1(sub(seed, 10), s, 35.0);
        p = [p[0] + SPACING * a.cos(), p[1] + SPACING * a.sin()];
        out.push(p);
    }
    out
}

/// Extends `line` along its last heading to the lowest dry column within [`OUTLET`] blocks
/// (`ground(x, z)`: its height and whether it is dry land), if it lies 8 or more below the
/// ground at the line's end: a valley side where the river comes out. The columns of the
/// outlet and the water level of the river's end, 3 below that column's ground.
pub(crate) fn outlet(
    line: &[[f64; 2]],
    ground: &mut dyn FnMut(f64, f64) -> (f64, bool),
) -> Option<(Vec<[f64; 2]>, f64)> {
    let [a, b] = [line.get(line.len().checked_sub(2)?)?, line.last()?];
    let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
    let (c, s) = (angle.cos(), angle.sin());
    let top = ground(b[0], b[1]).0;
    let mut lowest: Option<(f64, f64)> = None;
    let mut r = SPACING;
    while r <= OUTLET {
        let (h, dry) = ground(b[0] + r * c, b[1] + r * s);
        if !dry {
            break;
        }
        if lowest.is_none_or(|(_, l)| h < l) {
            lowest = Some((r, h));
        }
        r += SPACING;
    }
    let (reach, h) = lowest.filter(|&(_, h)| h <= top - 8.0)?;
    let mut out = Vec::new();
    let mut r = SPACING;
    while r < reach + 8.0 {
        out.push([b[0] + r * c, b[1] + r * s]);
        r += SPACING;
    }
    out.push([b[0] + (reach + 8.0) * c, b[1] + (reach + 8.0) * s]);
    Some((out, h - 3.0))
}
