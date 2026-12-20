//! Linings of the crystal and glow caverns and the steam grottos: one pass over the floor,
//! ceiling and walls of a cavern's main space in the chunk's columns, then crystal spires.

use std::f64::consts::TAU;

use soulgen_core::tree::Layer;
use soulgen_noise::hash::mix64;
use soulgen_noise::{gradient2, gradient3};

use super::blocks::{DOWN, FACES, UP};
use super::{Paint, chance};
use crate::caves::Sited;

/// Blocks below a column's span and above it still dressed: the host samples the shape on
/// cells 8 blocks high, and its own caves cut the floor here and there.
const BELOW: i32 = 10;
const ABOVE: i32 = 6;
/// How far beside a column the span of a wall's foot is looked for.
const SIDE: f64 = 4.0;
/// How far outside the cavern's planned air a block is still dressed as part of it.
const REACH: f32 = 5.0;
/// The most spires a crystal cavern grows.
const SPIRES: u64 = 28;

/// The blocks dressed in column `(x, z)` of `sited`'s main space: its span (or that of a
/// column beside it, under the walls), widened by [`BELOW`] and [`ABOVE`].
fn span(sited: &Sited, x: i32, z: i32) -> Option<(i32, i32)> {
    let at = |dx: f64, dz: f64| sited.shape.span(f64::from(x) + dx, f64::from(z) + dz);
    let (f, c) = at(0.0, 0.0).or_else(|| {
        [(SIDE, 0.0), (-SIDE, 0.0), (0.0, SIDE), (0.0, -SIDE)]
            .into_iter()
            .find_map(|(dx, dz)| at(dx, dz))
    })?;
    Some((whole(f64::from(f)) - BELOW, whole(f64::from(c)) + ABOVE))
}

/// Whether `(x, y, z)` lies near enough to `sited`'s planned air to be dressed as its part.
pub(super) fn inside(sited: &Sited, x: i32, y: i32, z: i32) -> bool {
    sited.shape.carve(f64::from(x), f64::from(y), f64::from(z)) < REACH
}

/// A column and the lowest and highest block dressed there.
type Cell = (i32, i32, (i32, i32));

thread_local! {
    /// The columns of a chunk in a cavern and their spans.
    static CELLS: std::cell::RefCell<Vec<Cell>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Calls `f` with every column of the chunk in `sited`'s main space and the blocks dressed
/// there.
pub(super) fn columns(
    p: &mut Paint<'_, '_>,
    sited: &Sited,
    mut f: impl FnMut(&mut Paint<'_, '_>, i32, i32, (i32, i32)),
) {
    CELLS.with_borrow_mut(|cells| {
        cells.clear();
        let [x0, z0, x1, z1] = p.own;
        let [bx0, _, bz0, bx1, _, bz1] = sited.shape.bounds();
        for z in z0.max(bz0)..=z1.min(bz1) {
            for x in x0.max(bx0)..=x1.min(bx1) {
                if let Some(s) = span(sited, x, z) {
                    cells.push((x, z, s));
                }
            }
        }
        for &(x, z, s) in cells.iter() {
            f(p, x, z, s);
        }
    });
}

/// A crystal cavern: patches of amethyst, calcite and smooth basalt on every face of rock
/// bordering its air, buds and clusters on the amethyst of floors and ceilings, and spires.
pub(super) fn crystal(p: &mut Paint<'_, '_>, sited: &Sited, seed: u64) {
    let b = p.blocks;
    columns(p, sited, |p, x, z, (lo, hi)| {
        for y in lo..=hi {
            if !p.rock(x, y, z)
                || !FACES.iter().any(|d| p.open(x + d[0], y + d[1], z + d[2]))
                || !inside(sited, x, y, z)
            {
                continue;
            }
            let n = gradient3(
                seed,
                f64::from(x) / 9.0,
                f64::from(y) / 7.0,
                f64::from(z) / 9.0,
            ) + 0.35 * (chance(seed, x, y, z) - 0.5);
            let lining = if n > 0.05 {
                b.amethyst
            } else if n > -0.3 {
                b.calcite
            } else {
                b.smooth_basalt
            };
            p.put(x, y, z, lining, Layer::Rock);
        }
        // Buds on the amethyst of floors and ceilings.
        for y in lo..=hi {
            if !p.open(x, y, z) || chance(seed ^ 0x1, x, y, z) >= 0.3 {
                continue;
            }
            let u = chance(seed ^ 0x2, x, y, z);
            let face = if p.canvas.get(x, y - 1, z) == Some(b.amethyst) {
                UP
            } else if p.canvas.get(x, y + 1, z) == Some(b.amethyst) {
                DOWN
            } else {
                continue;
            };
            if let Some(bud) = b.crystal(u, face) {
                p.put(x, y, z, bud, Layer::Decor);
            }
        }
    });
    spires(p, sited, seed);
}

/// Giant amethyst spires: rooted a few blocks deep in the floor or ceiling, leaning, tapering
/// to a cluster. Each is a pure function of the cavern, drawn by every chunk it reaches.
pub(super) fn spires(p: &mut Paint<'_, '_>, sited: &Sited, seed: u64) {
    let c = &sited.cavern;
    let more = (SPIRES - 6)
        .min(u64::from(c.size.unsigned_abs() / 3))
        .max(1);
    let count = 6 + mix64(seed ^ 0x5b17) % more;
    let r = f64::from(c.radius) * 0.85;
    for k in 0..count {
        let s = mix64(seed ^ 0x5b18 ^ k.wrapping_mul(0x9e37_79b9));
        let u = |salt: u64| soulgen_noise::hash::unit(mix64(s ^ salt));
        let (angle, out) = (TAU * u(1), r * u(2).sqrt());
        let (x, z) = (
            f64::from(c.x) + out * angle.cos(),
            f64::from(c.z) + out * angle.sin(),
        );
        let Some((floor, ceiling)) = sited.shape.span(x, z) else {
            continue;
        };
        let hanging = u(3) < 0.3;
        let length = 5.0 + 15.0 * u(4) * u(4);
        let room = f64::from(ceiling - floor);
        if room < length * 0.8 + 4.0 {
            continue;
        }
        let tilt = 0.6 * u(5);
        let turn = TAU * u(6);
        let (up, base) = if hanging {
            (-1.0, f64::from(ceiling) + 4.0)
        } else {
            (1.0, f64::from(floor) - 4.0)
        };
        let dir = [
            tilt.sin() * turn.cos(),
            up * tilt.cos(),
            tilt.sin() * turn.sin(),
        ];
        let spire = Spire {
            base: [x, base, z],
            dir,
            // Rooted four blocks deep: the visible part is `length` long.
            length: length + 4.0,
            radius: 1.0 + 1.8 * u(7) * (length / 20.0).sqrt(),
            seed: s,
        };
        spire.draw(p);
    }
}

/// One spire: a tapering prism along `dir` from `base`.
struct Spire {
    base: [f64; 3],
    dir: [f64; 3],
    length: f64,
    radius: f64,
    seed: u64,
}

impl Spire {
    fn draw(&self, p: &mut Paint<'_, '_>) {
        let b = p.blocks;
        let tip = self.at(self.length);
        let reach = self.radius + 1.0;
        let lo = |a: usize| whole(self.base[a].min(tip[a]) - reach);
        let hi = |a: usize| whole(self.base[a].max(tip[a]) + reach);
        let [x0, z0, x1, z1] = p.own;
        for z in lo(2).max(z0)..=hi(2).min(z1) {
            for x in lo(0).max(x0)..=hi(0).min(x1) {
                for y in lo(1)..=hi(1) {
                    let pos = [f64::from(x), f64::from(y), f64::from(z)];
                    let (t, d) = self.distance(pos);
                    let r = self.radius
                        * (1.0 - t / self.length).max(0.0)
                        * (1.0
                            + 0.15
                                * gradient3(self.seed, pos[0] / 3.0, pos[1] / 3.0, pos[2] / 3.0));
                    if d <= r.max(0.45) && t < self.length {
                        p.put(x, y, z, b.amethyst, Layer::Rock);
                    }
                }
            }
        }
        // A cluster at the tip, pointing on.
        let face = if self.dir[1] >= 0.0 { UP } else { DOWN };
        let end = self.at(self.length + 0.6);
        let (x, y, z) = (whole(end[0]), whole(end[1]), whole(end[2]));
        if p.open(x, y, z)
            && let Some(cluster) = b.crystals.get(3).and_then(|c| c.get(face))
        {
            p.put(x, y, z, *cluster, Layer::Decor);
        }
    }

    fn at(&self, t: f64) -> [f64; 3] {
        [0, 1, 2].map(|a| self.base[a] + self.dir[a] * t)
    }

    /// How far along the axis `pos` lies and how far from it.
    fn distance(&self, pos: [f64; 3]) -> (f64, f64) {
        let d = [0, 1, 2].map(|a| pos[a] - self.base[a]);
        let t = d[0] * self.dir[0] + d[1] * self.dir[1] + d[2] * self.dir[2];
        let off = [0, 1, 2].map(|a| d[a] - self.dir[a] * t);
        (
            t,
            (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt(),
        )
    }
}

/// A glow cavern: glow lichen speckled over the ceiling in drifting constellations, curtains of
/// cave vines with glow berries along ceiling cracks, moss on the floor with lichen in it, sea
/// pickles in its pools.
pub(super) fn glow(p: &mut Paint<'_, '_>, sited: &Sited, seed: u64) {
    let b = p.blocks;
    columns(p, sited, |p, x, z, (lo, hi)| {
        let (fx, fz) = (f64::from(x), f64::from(z));
        // Denser and thinner stretches of sky.
        let stars = 0.07 + 0.07 * gradient2(seed ^ 0x3, fx / 23.0, fz / 23.0);
        let crack = gradient2(seed ^ 0x4, fx / 17.0, fz / 29.0).abs() < 0.05;
        let moss = gradient2(seed ^ 0x5, fx / 13.0, fz / 13.0) > -0.1;
        for y in lo..=hi {
            if !p.open(x, y, z) {
                if p.canvas.get(x, y, z) == Some(b.water)
                    && p.rock(x, y - 1, z)
                    && chance(seed ^ 0x6, x, y, z) < 0.3
                {
                    let n = usize::try_from(whole(chance(seed ^ 0x7, x, y, z) * 4.0)).unwrap_or(0);
                    p.put(x, y, z, b.pickles[n.min(3)], Layer::Submerged);
                }
                continue;
            }
            let ceiling = p.rock(x, y + 1, z);
            let floor = !ceiling && moss && p.rock(x, y - 1, z);
            if !(ceiling || floor) || !inside(sited, x, y, z) {
                continue;
            }
            if ceiling {
                if crack && chance(seed ^ 0x8, x, y, z) < 0.45 {
                    vine(p, x, y, z, seed);
                } else if chance(seed ^ 0x9, x, y, z) < stars {
                    p.put(x, y, z, b.lichen[0], Layer::Decor);
                }
            } else {
                p.put(x, y - 1, z, b.moss, Layer::Rock);
                if chance(seed ^ 0xa, x, y, z) < 0.06 {
                    p.put(x, y, z, b.lichen[1], Layer::Decor);
                }
            }
        }
    });
}

/// A curtain of cave vines hanging from the ceiling above `(x, y, z)`, 2–12 blocks long, never
/// closer than 3 blocks to the floor.
pub(super) fn vine(p: &mut Paint<'_, '_>, x: i32, y: i32, z: i32, seed: u64) {
    let b = p.blocks;
    let want = 2 + whole(10.0 * chance(seed ^ 0xb, x, y, z).powi(2));
    let mut length = 0;
    while length < want && (1..=3).all(|d| p.open(x, y - length - d, z)) {
        length += 1;
    }
    for k in 0..length {
        let berries = usize::from(chance(seed ^ 0xc, x, y - k, z) < 0.45);
        let part = usize::from(k + 1 == length);
        p.put(x, y - k, z, b.vines[part][berries], Layer::Decor);
    }
}

/// A steam grotto: the floor turns to calcite sinter; where its rock closes around a block of
/// the floor on all four sides, a warm pool one block deep over magma.
pub(super) fn steam(p: &mut Paint<'_, '_>, sited: &Sited, seed: u64) {
    let b = p.blocks;
    columns(p, sited, |p, x, z, (lo, hi)| {
        let pool = gradient2(seed ^ 0xd, f64::from(x) / 7.0, f64::from(z) / 7.0) > -0.15;
        for y in lo..=hi {
            if !p.rock(x, y, z) || !p.open(x, y + 1, z) || !inside(sited, x, y, z) {
                continue;
            }
            let sides = [[1, 0], [-1, 0], [0, 1], [0, -1]];
            let closed = sides.iter().all(|d| {
                p.canvas
                    .get(x + d[0], y, z + d[1])
                    .is_some_and(|n| !b.is_open(n))
            });
            if pool && closed && p.rock(x, y - 1, z) {
                p.put(x, y - 1, z, b.magma, Layer::Rock);
                p.put(x, y, z, b.water, Layer::Fill);
            } else {
                p.put(x, y, z, b.calcite, Layer::Rock);
            }
        }
    });
}

/// The whole block of `v`, rounded down.
#[expect(
    clippy::cast_possible_truncation,
    reason = "block coordinates lie far inside i32"
)]
pub(super) fn whole(v: f64) -> i32 {
    v.floor() as i32
}
