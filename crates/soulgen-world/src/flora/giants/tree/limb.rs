//! Limbs of logs: straight lines of log balls between two points.

use soulgen_core::tree::Canvas;

use super::super::super::blocks::Wood;
use super::super::super::shape::{X, Y, Z, f, round};

/// Logs from `from` to `to`, `r.0` blocks in radius at the start and `r.1` at the end (below
/// 0.75 a single log), along the axis the line runs most; returns its end. Lines wholly
/// outside the canvas's clip are skipped.
pub(super) fn limb(
    c: &mut Canvas<'_, '_>,
    wood: &Wood,
    from: [f64; 3],
    to: [f64; 3],
    (r0, r1): (f64, f64),
) -> [i32; 3] {
    let end = to.map(round);
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let margin = r0.max(r1) + 1.0;
    let [x0, z0, x1, z1] = c.clip().map(f);
    if from[0].min(to[0]) - margin > x1
        || from[0].max(to[0]) + margin < x0
        || from[2].min(to[2]) - margin > z1
        || from[2].max(to[2]) + margin < z0
    {
        return end;
    }
    let (ax, ay, az) = (d[0].abs(), d[1].abs(), d[2].abs());
    let axis = if ay >= ax && ay >= az {
        Y
    } else if ax >= az {
        X
    } else {
        Z
    };
    let steps = round(ax.max(ay).max(az)).max(1);
    for i in 0..=steps {
        let t = f(i) / f(steps);
        let p = [0, 1, 2].map(|k| from[k] + d[k] * t);
        ball(c, wood, p, r0 + (r1 - r0) * t, axis);
    }
    end
}

/// The point at the share `s` of the way from `from` to `to` that [`limb`] places a log at,
/// as a position and as that block.
pub(super) fn on_limb(from: [f64; 3], to: [f64; 3], s: f64) -> ([f64; 3], [i32; 3]) {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let steps = round(d[0].abs().max(d[1].abs()).max(d[2].abs())).max(1);
    let t = f(round(s * f(steps))) / f(steps);
    let p = [0, 1, 2].map(|k| from[k] + d[k] * t);
    (p, p.map(round))
}

/// A ball of logs along `axis` of radius `r` around `p` (a single log below 0.75).
pub(super) fn ball(c: &mut Canvas<'_, '_>, wood: &Wood, p: [f64; 3], r: f64, axis: usize) {
    let centre = p.map(round);
    if r < 0.75 {
        wood.log(c, centre, axis);
        return;
    }
    let k = round(r.ceil());
    let limit = r * r + 0.25;
    for dy in -k..=k {
        for dz in -k..=k {
            for dx in -k..=k {
                if f(dx * dx + dy * dy + dz * dz) <= limit {
                    wood.log(c, [centre[0] + dx, centre[1] + dy, centre[2] + dz], axis);
                }
            }
        }
    }
}
