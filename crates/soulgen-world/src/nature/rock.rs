//! Growing the rock features of [`super::sites`]: boulders, erratics, tors, spires, arches,
//! scree, termite mounds and the dead trees of graveyards.
//!
//! A feature first reads the ground of every column it may touch; water or a block that is not
//! natural ground (a structure) anywhere in reach, and it does not grow. Every column it fills
//! reaches down to that column's ground, so nothing floats but the span of an arch. Where a
//! column's rock ends at the ground, what lies on the ground above it (plants, leaf litter,
//! moss) is cleared, so that trees growing before or after meet it the same way.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::hash;

use super::palette::{Palette, Palettes, at3};
use super::sites::{Kind, MAX_RADIUS, Site};
use crate::flora::shape::{Rng, f, round};

/// How far beyond a site's radius its ground must be dry and natural: keeps rock off river
/// banks and shores.
const MARGIN: i32 = 3;
/// Blocks of air the middle of an arch's span keeps above the ground.
const ARCH_CLEARANCE: f64 = 2.0;
/// Columns along a side of the ground a feature reads.
const SIDE: i32 = 2 * (MAX_RADIUS + MARGIN) + 1;
const COLUMNS: usize = (SIDE * SIDE) as usize;
/// A column without usable ground.
const NO: i32 = i32::MIN;

/// The ground of the columns around a site.
struct Ground {
    x0: i32,
    z0: i32,
    y: [i32; COLUMNS],
}

impl Ground {
    /// The ground within `r + MARGIN` of the site, `None` if any of it is water or not natural.
    fn read(c: &Canvas<'_, '_>, site: &Site) -> Option<Self> {
        let half = MAX_RADIUS + MARGIN;
        let mut ground = Self {
            x0: site.x - half,
            z0: site.z - half,
            y: [NO; COLUMNS],
        };
        let reach = site.r + MARGIN;
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                if dx * dx + dz * dz > reach * reach {
                    continue;
                }
                let y = column(c, site.x + dx, site.z + dz)?;
                let i = ground.index(site.x + dx, site.z + dz)?;
                *ground.y.get_mut(i)? = y;
            }
        }
        Some(ground)
    }

    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (dx, dz) = (x - self.x0, z - self.z0);
        if !(0..SIDE).contains(&dx) || !(0..SIDE).contains(&dz) {
            return None;
        }
        usize::try_from(dz * SIDE + dx).ok()
    }

    /// The ground at `(x, z)`, if it was read.
    fn at(&self, x: i32, z: i32) -> Option<i32> {
        let y = *self.y.get(self.index(x, z)?)?;
        (y != NO).then_some(y)
    }
}

/// The top natural ground of column `(x, z)`, passing air, plants and trees; `None` if water or
/// anything else comes first.
fn column(c: &Canvas<'_, '_>, x: i32, z: i32) -> Option<i32> {
    let (min_y, max_y) = c.y_range();
    let mut y = max_y;
    while y > min_y {
        match c.spot(x, y, z) {
            s if s.is_open() => y -= 1,
            s if s.is_ground() || s == Spot::Rock => return Some(y),
            _ => return None,
        }
    }
    None
}

/// What a feature places with: the canvas, the ground, the palette and its seed.
struct Mason<'a, 'c, 'd> {
    c: &'a mut Canvas<'c, 'd>,
    ground: &'a Ground,
    palette: &'a Palette,
    palettes: &'a Palettes,
    seed: u64,
}

impl Mason<'_, '_, '_> {
    /// Fills column `(x, z)` with `rock` from `lo` to `top`, with the biome's mossy faces and
    /// cap; nothing if the column has no ground or its rock would stay buried.
    fn fill(&mut self, x: i32, z: i32, (lo, top): (i32, i32), rock: &dyn Fn(i32) -> BlockId) {
        let Some(h) = self.ground.at(x, z) else {
            return;
        };
        if top < h {
            return;
        }
        for y in lo..=top {
            let mut block = rock(y);
            if y == top
                && top > h
                && let Some((mossy, share)) = self.palette.mossy
                && hash::unit(at3(self.seed ^ 0x4055, x, y, z)) < share
            {
                block = mossy;
            }
            self.c.place(x, y, z, block, Layer::Rock);
        }
        self.finish(x, z, h, (lo, top));
    }

    /// After filling `lo..=top` of a column with ground `h`: clears the ground above rock that
    /// ends at the ground, clears plants off rock that rises above it and caps it.
    fn finish(&mut self, x: i32, z: i32, h: i32, (lo, top): (i32, i32)) {
        if top == h && lo <= h {
            self.palettes.clear(self.c, [x, h + 1, z]);
            return;
        }
        if top < h {
            return;
        }
        self.palettes.clear_plants(self.c, [x, top + 1, z]);
        if let Some((cap, share)) = self.palette.cap
            && hash::unit(at3(self.seed ^ 0xca95, x, top + 1, z)) < share
        {
            self.c.place(x, top + 1, z, cap, Layer::Decor);
        }
    }

    /// Places one block of a feature that is not rock (dead wood) at `(x, y, z)` above the
    /// ground, clearing plants off it.
    fn piece(&mut self, x: i32, y: i32, z: i32, block: BlockId) {
        self.c.place(x, y, z, block, Layer::Rock);
        if let Some(g) = self.ground.at(x, z) {
            self.finish(x, z, g, (y, y));
        }
    }

    /// The palette's rock at a position.
    fn rock(&self, x: i32, y: i32, z: i32) -> BlockId {
        self.palette.rock_at(self.seed, [x, y, z])
    }

    /// Places a [`Blob`].
    fn blob(&mut self, b: &Blob, rock: Option<BlockId>) {
        let reach = round(b.a.max(b.b) + 1.5);
        let (cx, cz) = (round(b.centre[0]), round(b.centre[2]));
        let (lo_y, hi_y) = (round(b.centre[1] - b.v) - 1, round(b.centre[1] + b.v) + 1);
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, z) = (cx + dx, cz + dz);
                let (px, pz) = (f(x) - b.centre[0], f(z) - b.centre[2]);
                let u = (px * b.dir[0] + pz * b.dir[1]) / b.a;
                let w = (pz * b.dir[0] - px * b.dir[1]) / b.b;
                let (u2, w2) = (u * u, w * w);
                if u2 + w2 > 2.0 {
                    continue;
                }
                if let Some(n) = b.crack
                    && (px * n[0] + pz * n[1]).abs() < 0.6
                {
                    continue;
                }
                let mut span: Option<(i32, i32)> = None;
                for y in lo_y..=hi_y {
                    let t = (f(y) - b.centre[1]) / b.v;
                    let t2 = t * t;
                    let round_part = u2 + w2 + t2;
                    let box_part = u2 * u2 + w2 * w2 + t2 * t2;
                    let value = round_part
                        + (box_part - round_part) * b.blocky
                        + b.rough * noise(self.seed, x, y, z);
                    if value <= 1.0 {
                        span = Some(span.map_or((y, y), |(lo, _)| (lo, y)));
                    }
                }
                let Some((lo, top)) = span else {
                    continue;
                };
                let Some(h) = self.ground.at(x, z) else {
                    continue;
                };
                let lo = if b.support || lo <= h + 1 {
                    lo.min(h)
                } else {
                    lo
                };
                let seed = self.seed;
                let palette = self.palette;
                self.fill(x, z, (lo, top), &|y| {
                    rock.unwrap_or_else(|| palette.rock_at(seed, [x, y, z]))
                });
            }
        }
    }
}

/// A rock body between a sphere and a box: `blocky` 0 is an ellipsoid with radii `a`, `b`
/// (horizontal, turned to `dir`) and `v` (vertical), 1 a rounded box.
#[derive(Debug, Clone, Copy)]
struct Blob {
    centre: [f64; 3],
    a: f64,
    b: f64,
    v: f64,
    /// The direction of `a`: a unit vector in X and Z.
    dir: [f64; 2],
    blocky: f64,
    rough: f64,
    /// Whether every column reaches down to the ground (else only where it nearly does).
    support: bool,
    /// The normal of a vertical crack through the centre.
    crack: Option<[f64; 2]>,
}

/// Grows `site` on the canvas, if the ground there lets it.
pub(super) fn grow(site: &Site, c: &mut Canvas<'_, '_>, palettes: &Palettes) {
    let Some(ground) = Ground::read(c, site) else {
        return;
    };
    let Some(h) = ground.at(site.x, site.z) else {
        return;
    };
    let Some(biome) = c.biome(site.x, h + 1, site.z) else {
        return;
    };
    let Some(palette) = palettes.of(biome) else {
        return;
    };
    let banded = palettes.banded(biome);
    let mut rng = Rng::new(site.seed);
    let mut mason = Mason {
        c,
        ground: &ground,
        palette,
        palettes,
        seed: site.seed,
    };
    match site.kind {
        Kind::Boulders => boulders(&mut mason, site, h, &mut rng),
        Kind::Erratic => erratic(&mut mason, site, h, &mut rng),
        Kind::Tor => tor(&mut mason, site, h, &mut rng),
        Kind::Spire => spire(&mut mason, site, h, banded, &mut rng),
        Kind::Arch => arch(&mut mason, site, &mut rng),
        Kind::Scree => scree(&mut mason, site, h, &mut rng),
        Kind::Mounds => mounds(&mut mason, site, &mut rng),
        Kind::DeadTree => dead_tree(&mut mason, site, h, &mut rng),
    }
}

/// A random horizontal unit vector.
fn direction(rng: &mut Rng) -> [f64; 2] {
    for _ in 0..8 {
        let (x, z) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
        let len = (x * x + z * z).sqrt();
        if (0.2..=1.0).contains(&len) {
            return [x / len, z / len];
        }
    }
    [1.0, 0.0]
}

/// Whether the ground around the site is flat enough: its range within `reach` at most `max`.
fn relief(ground: &Ground, site: &Site, reach: i32) -> i32 {
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            if let Some(y) = ground.at(site.x + dx, site.z + dz) {
                lo = lo.min(y);
                hi = hi.max(y);
            }
        }
    }
    hi.saturating_sub(lo)
}

fn boulders(m: &mut Mason<'_, '_, '_>, site: &Site, h: i32, rng: &mut Rng) {
    let a = (f(site.size) / 2.0).max(1.0);
    let main = Blob {
        centre: [f(site.x), 0.0, f(site.z)],
        a,
        b: a * rng.range(0.65, 0.95),
        v: a * rng.range(0.55, 0.85),
        dir: direction(rng),
        blocky: site.blocky,
        rough: 0.25,
        support: true,
        crack: None,
    };
    let sink = rng.range(0.15, 0.3);
    let main = Blob {
        centre: [
            main.centre[0],
            f(h) + main.v * (1.0 - 2.0 * sink),
            main.centre[2],
        ],
        ..main
    };
    m.blob(&main, None);
    let satellites = if site.size >= 4 {
        rng.int(1, 4)
    } else {
        rng.int(0, 2)
    };
    for _ in 0..satellites {
        let dir = direction(rng);
        let sa = (a * rng.range(0.3, 0.6)).max(0.8);
        let dist = (a + sa * rng.range(0.3, 1.2)).min(f(site.r) - sa - 0.5);
        let (x, z) = (f(site.x) + dir[0] * dist, f(site.z) + dir[1] * dist);
        let Some(g) = m.ground.at(round(x), round(z)) else {
            continue;
        };
        let v = sa * rng.range(0.55, 0.85);
        let blob = Blob {
            centre: [x, f(g) + v * (1.0 - 2.0 * rng.range(0.2, 0.4)), z],
            a: sa,
            b: sa * rng.range(0.65, 0.95),
            v,
            dir: direction(rng),
            ..main
        };
        m.blob(&blob, None);
    }
}

fn erratic(m: &mut Mason<'_, '_, '_>, site: &Site, h: i32, rng: &mut Rng) {
    // Erratics lie on open, gentle ground.
    if relief(m.ground, site, site.r) > site.size / 2 + 2 {
        return;
    }
    let a = f(site.size) / 2.0;
    let v = a * rng.range(0.65, 0.85);
    let crack = rng.chance(0.3).then(|| direction(rng));
    let rock = m.palette.erratic.get(site.seed);
    let blob = Blob {
        centre: [
            f(site.x),
            f(h) + v * (1.0 - 2.0 * rng.range(0.15, 0.25)),
            f(site.z),
        ],
        a,
        b: a * rng.range(0.75, 0.95),
        v,
        dir: direction(rng),
        blocky: 0.1,
        rough: 0.12,
        support: true,
        crack,
    };
    m.blob(&blob, Some(rock));
}

fn tor(m: &mut Mason<'_, '_, '_>, site: &Site, h: i32, rng: &mut Rng) {
    let height = f(site.size);
    let slabs = (site.size / 3).clamp(2, 4);
    let thick = height / f(slabs);
    let a0 = (height * 0.45).clamp(1.5, f(site.r - 3));
    let (mut x, mut z) = (f(site.x), f(site.z));
    let mut base = f(h) - 1.0;
    let dir = direction(rng);
    for i in 0..slabs {
        let a = a0 * (1.0 - 0.12 * f(i)) * rng.range(0.85, 1.1);
        let v = thick / 2.0 + 0.3;
        let blob = Blob {
            centre: [x, base + v, z],
            a,
            b: a * rng.range(0.7, 1.0),
            v,
            dir,
            blocky: 0.8,
            rough: 0.25,
            support: i == 0,
            crack: None,
        };
        m.blob(&blob, None);
        base += 2.0 * v - 0.8;
        x += rng.range(-0.8, 0.8);
        z += rng.range(-0.8, 0.8);
    }
    // Loose blocks fallen around the tor.
    for _ in 0..rng.int(2, 5) {
        let d = direction(rng);
        let sa = rng.range(0.7, 1.4);
        let dist = rng.range(a0 + 1.0, f(site.r) - sa).max(a0 + 1.0);
        let (bx, bz) = (f(site.x) + d[0] * dist, f(site.z) + d[1] * dist);
        let Some(g) = m.ground.at(round(bx), round(bz)) else {
            continue;
        };
        let blob = Blob {
            centre: [bx, f(g) + 0.3, bz],
            a: sa,
            b: sa * rng.range(0.7, 1.0),
            v: sa * 0.8,
            dir: direction(rng),
            blocky: 0.6,
            rough: 0.2,
            support: true,
            crack: None,
        };
        m.blob(&blob, None);
    }
}

fn spire(m: &mut Mason<'_, '_, '_>, site: &Site, h: i32, banded: bool, rng: &mut Rng) {
    let height = site.size;
    let lean = direction(rng);
    // Slender pillars of stone forests: thin, barely tapering, nearly upright.
    let (rb, taper, tilt) = if site.slender {
        (
            (f(height) * 0.08).clamp(1.2, 2.4),
            0.4,
            rng.range(0.0, 0.05),
        )
    } else {
        (
            (f(height) * 0.13).clamp(1.5, 3.5),
            0.65,
            rng.range(0.0, 0.12),
        )
    };
    let cap = m.palette.bands.as_ref().map(|(_, cap)| *cap);
    let reach = round(rb * 1.6 + tilt * f(height)) + 1;
    let (y0, y1) = (h - 2, h + height);
    // Each column's span, made whole: a column reaching near the ground rests on it, one
    // higher up hangs on its neighbours.
    let side = 2 * reach + 1;
    let mut spans: Vec<Option<(i32, i32)>> = vec![None; usize::try_from(side * side).unwrap_or(0)];
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            let (x, z) = (site.x + dx, site.z + dz);
            let Some(g) = m.ground.at(x, z) else {
                continue;
            };
            let mut span: Option<(i32, i32)> = None;
            for y in y0..=y1 {
                let up = f((y - h).max(0));
                let t = up / f(height);
                let mut radius = rb * (1.0 - taper * t);
                if t < 0.12 {
                    radius *= 1.0 + (0.12 - t) * 4.0;
                }
                if banded && y > y1 - 2 {
                    radius = rb * 1.1;
                }
                let (px, pz) = (
                    f(x) - f(site.x) - lean[0] * tilt * up,
                    f(z) - f(site.z) - lean[1] * tilt * up,
                );
                let d = (px * px + pz * pz).sqrt();
                if d <= radius + 0.45 * noise(m.seed, x, y, z) {
                    span = Some(span.map_or((y, y), |(lo, _)| (lo, y)));
                }
            }
            let span = span.map(|(lo, top)| {
                if lo <= h + 2 {
                    (lo.min(g), top)
                } else {
                    (lo, top)
                }
            });
            if let Some(slot) = usize::try_from((dz + reach) * side + dx + reach)
                .ok()
                .and_then(|i| spans.get_mut(i))
            {
                *slot = span;
            }
        }
    }
    let held = held_columns(&spans, side, |i| {
        let (dx, dz) = (i % side - reach, i / side - reach);
        m.ground.at(site.x + dx, site.z + dz)
    });
    for (i, (span, held)) in spans.iter().zip(held).enumerate() {
        let (Some((lo, top)), true) = (*span, held) else {
            continue;
        };
        let i = i32::try_from(i).unwrap_or(0);
        let (x, z) = (site.x + i % side - reach, site.z + i / side - reach);
        let Some(g) = m.ground.at(x, z) else {
            continue;
        };
        for y in lo..=top {
            let block = match cap {
                Some(cap) if banded && y > y1 - 2 => cap,
                _ => m.rock(x, y, z),
            };
            m.c.place(x, y, z, block, Layer::Rock);
        }
        m.finish(x, z, g, (lo, top));
    }
}

/// Which columns of a `side` × `side` grid of spans are held: those resting on their ground
/// (from `ground` by index) and those touching a held one at some height, so that nothing
/// floats.
fn held_columns(
    spans: &[Option<(i32, i32)>],
    side: i32,
    ground: impl Fn(i32) -> Option<i32>,
) -> Vec<bool> {
    let mut held: Vec<bool> = spans
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let g = ground(i32::try_from(i).unwrap_or(0));
            matches!((s, g), (Some((lo, _)), Some(g)) if *lo <= g)
        })
        .collect();
    let mut changed = true;
    while changed {
        changed = false;
        for i in 0..spans.len() {
            let Some(Some((lo, top))) = spans.get(i).copied() else {
                continue;
            };
            if held.get(i).copied().unwrap_or(true) {
                continue;
            }
            let i32_i = i32::try_from(i).unwrap_or(0);
            let (x, z) = (i32_i % side, i32_i / side);
            let touches = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                let (nx, nz) = (x + dx, z + dz);
                if !(0..side).contains(&nx) || !(0..side).contains(&nz) {
                    return false;
                }
                let n = usize::try_from(nz * side + nx).unwrap_or(usize::MAX);
                held.get(n).copied().unwrap_or(false)
                    && spans
                        .get(n)
                        .copied()
                        .flatten()
                        .is_some_and(|(nlo, ntop)| nlo <= top && lo <= ntop)
            });
            if touches && let Some(slot) = held.get_mut(i) {
                *slot = true;
                changed = true;
            }
        }
    }
    held
}

/// Termite mounds: a tall one and up to three smaller ones around it, slender cones of coarse
/// dirt and terracotta on gentle ground.
fn mounds(m: &mut Mason<'_, '_, '_>, site: &Site, rng: &mut Rng) {
    if relief(m.ground, site, site.r) > 3 {
        return;
    }
    let palettes = m.palettes;
    let count = rng.int(1, if site.size >= 5 { 4 } else { 2 });
    for i in 0..count {
        let (cx, cz, height) = if i == 0 {
            (f(site.x), f(site.z), f(site.size))
        } else {
            let dir = direction(rng);
            let dist = rng.range(2.5, f(site.r) - 1.5);
            (
                f(site.x) + dir[0] * dist,
                f(site.z) + dir[1] * dist,
                (f(site.size) * rng.range(0.35, 0.75)).max(2.0),
            )
        };
        let base = rng.range(1.5, 2.3) + height * 0.1;
        let reach = round(base + 1.0);
        let (x0, z0) = (round(cx), round(cz));
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, z) = (x0 + dx, z0 + dz);
                let Some(g) = m.ground.at(x, z) else {
                    continue;
                };
                let (px, pz) = (f(x) - cx, f(z) - cz);
                let d = (px * px + pz * pz).sqrt() + 0.3 * noise(m.seed, x, g, z);
                if d >= base {
                    continue;
                }
                let t = 1.0 - d / base;
                let rise = round(height * t * t.sqrt());
                if rise < 1 {
                    continue;
                }
                let seed = m.seed;
                m.fill(x, z, (g, g + rise), &|y| {
                    palettes.mound.get(super::palette::at3(seed, x, y, z))
                });
            }
        }
    }
}

fn arch(m: &mut Mason<'_, '_, '_>, site: &Site, rng: &mut Rng) {
    let span = f(site.size);
    let dir = direction(rng);
    let a = [
        f(site.x) - dir[0] * span / 2.0,
        f(site.z) - dir[1] * span / 2.0,
    ];
    let b = [
        f(site.x) + dir[0] * span / 2.0,
        f(site.z) + dir[1] * span / 2.0,
    ];
    let (Some(ga), Some(gb)) = (
        m.ground.at(round(a[0]), round(a[1])),
        m.ground.at(round(b[0]), round(b[1])),
    ) else {
        return;
    };
    let rise = span * rng.range(0.45, 0.6) + 2.0;
    let (ya, yb) = (f(ga) - 1.0, f(gb) - 1.0);
    let thick = rng.range(1.3, 1.9);
    // Both feet on about the same level.
    if (ga - gb).abs() > 4 {
        return;
    }
    let curve = |t: f64| {
        [
            a[0] + (b[0] - a[0]) * t,
            ya + (yb - ya) * t + 4.0 * rise * t * (1.0 - t),
            a[1] + (b[1] - a[1]) * t,
        ]
    };
    let radius = |t: f64| thick * (1.0 + 0.9 * (1.0 - 4.0 * t * (1.0 - t)));
    // The middle of the span high above the ground under it: no arch buried in a hillside.
    let open = (3..=7).all(|i| {
        let t = f(i) / 10.0;
        let p = curve(t);
        m.ground
            .at(round(p[0]), round(p[2]))
            .is_some_and(|g| p[1] - radius(t) - f(g) >= ARCH_CLEARANCE)
    });
    if !open {
        return;
    }
    let reach = round(span / 2.0 + thick * 1.9) + 1;
    let (y0, y1) = (
        round(ya.min(yb)) - 1,
        round(f64::midpoint(ya, yb) + rise + thick) + 1,
    );
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            let (x, z) = (site.x + dx, site.z + dz);
            let (px, pz) = (f(x) - a[0], f(z) - a[1]);
            let across = (pz * dir[0] - px * dir[1]).abs();
            if across > thick * 1.9 + 1.0 {
                continue;
            }
            let t0 = ((px * dir[0] + pz * dir[1]) / span).clamp(0.0, 1.0);
            let mut span_y: Option<(i32, i32)> = None;
            for y in y0..=y1 {
                let mut inside = false;
                for k in -6..=6 {
                    let t = (t0 + f(k) * 0.04).clamp(0.0, 1.0);
                    let p = curve(t);
                    let (ex, ey, ez) = (f(x) - p[0], f(y) - p[1], f(z) - p[2]);
                    let r = radius(t) + 0.35 * noise(m.seed, x, y, z);
                    if ex * ex + ey * ey + ez * ez <= r * r {
                        inside = true;
                        break;
                    }
                }
                if inside {
                    span_y = Some(span_y.map_or((y, y), |(lo, _)| (lo, y)));
                }
            }
            let (Some((lo, top)), Some(g)) = (span_y, m.ground.at(x, z)) else {
                continue;
            };
            // The span is one piece from its lowest to its highest block in each column; it
            // reaches down to the ground at the feet.
            let lo = if lo <= g + 3 { lo.min(g) } else { lo };
            for y in lo..=top {
                let block = m.rock(x, y, z);
                m.c.place(x, y, z, block, Layer::Rock);
            }
            m.finish(x, z, g, (lo, top));
        }
    }
}

/// A dead tree bleached by the sun: a bare trunk with a few stubs of branches, now and then a
/// fallen log beside it, on gentle ground.
fn dead_tree(m: &mut Mason<'_, '_, '_>, site: &Site, h: i32, rng: &mut Rng) {
    if relief(m.ground, site, 3) > 2 {
        return;
    }
    let wood = m.palettes.dead_wood(site.seed);
    let [along_x, up, along_z] = wood;
    let log = |d: [i32; 2]| if d[0] == 0 { along_z } else { along_x };
    let top = h + site.size;
    for y in h + 1..=top {
        m.piece(site.x, y, site.z, up);
    }
    // Roots splayed at the foot.
    for d in SIDES {
        if rng.chance(0.4) && m.ground.at(site.x + d[0], site.z + d[1]) == Some(h) {
            m.piece(site.x + d[0], h + 1, site.z + d[1], log(d));
        }
    }
    // Stubs of branches in the upper half, the longest ending in a short upright tip.
    let mut sides = SIDES;
    for i in 0..sides.len() {
        let j = usize::try_from(rng.int(i32::try_from(i).unwrap_or(0), 3)).unwrap_or(i);
        sides.swap(i, j);
    }
    let branches = rng.int(i32::from(site.size >= 6), 3);
    for &d in sides.iter().take(usize::try_from(branches).unwrap_or(0)) {
        let y = rng.int(h + site.size / 2 + 1, top - 1);
        let len = rng.int(1, 3);
        for k in 1..=len {
            m.piece(site.x + d[0] * k, y, site.z + d[1] * k, log(d));
        }
        if len >= 2 && rng.chance(0.6) {
            let (x, z) = (site.x + d[0] * len, site.z + d[1] * len);
            for dy in 1..=rng.int(1, 2) {
                m.piece(x, y + dy, z, up);
            }
        }
    }
    // A fallen log on the ground beside the tree, lying flat.
    if rng.chance(0.5) {
        let d = SIDES[usize::try_from(rng.int(0, 3)).unwrap_or(0)];
        let side = [d[1], -d[0]];
        let off = rng.int(2, 3);
        let len = rng.int(3, 5);
        let cells: Vec<[i32; 2]> = (0..len)
            .map(|k| {
                [
                    site.x + side[0] * off + d[0] * (k - 1),
                    site.z + side[1] * off + d[1] * (k - 1),
                ]
            })
            .collect();
        let flat = cells.iter().all(|&[x, z]| m.ground.at(x, z) == Some(h));
        if flat {
            for [x, z] in cells {
                m.piece(x, h + 1, z, log(d));
            }
        }
    }
}

/// The four sides of a block, in X and Z.
const SIDES: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];

/// The eight directions around a site.
const AROUND: [[i32; 2]; 8] = [
    [1, 0],
    [1, 1],
    [0, 1],
    [-1, 1],
    [-1, 0],
    [-1, -1],
    [0, -1],
    [1, -1],
];

fn scree(m: &mut Mason<'_, '_, '_>, site: &Site, h: i32, rng: &mut Rng) {
    // The foot of the highest cliff near the site, and the direction in which the ground
    // rises most within 6 blocks of it.
    let mut best = (0, [0, 0], [site.x, site.z], h);
    let near = site.r / 2;
    for oz in (-near..=near).step_by(2) {
        for ox in (-near..=near).step_by(2) {
            let (x, z) = (site.x + ox, site.z + oz);
            let Some(foot) = m.ground.at(x, z) else {
                continue;
            };
            for d in AROUND {
                for k in 3..=6 {
                    if let Some(y) = m.ground.at(x + d[0] * k, z + d[1] * k)
                        && y - foot > best.0
                    {
                        best = (y - foot, d, [x, z], foot);
                    }
                }
            }
        }
    }
    let (rise, up, [fx, fz], h) = best;
    if rise < 6 {
        return;
    }
    let len = f(up[0] * up[0] + up[1] * up[1]).sqrt();
    let down = [-f(up[0]) / len, -f(up[1]) / len];
    let r = site.r;
    for dz in -r..=r {
        for dx in -r..=r {
            let (x, z) = (fx + dx, fz + dz);
            let Some(g) = m.ground.at(x, z) else {
                continue;
            };
            if g > h + 2 || g < h - r {
                continue;
            }
            let (vx, vz) = (f(dx), f(dz));
            let along = vx * down[0] + vz * down[1];
            let across = (vx * down[1] - vz * down[0]).abs();
            if along < -2.0 || across > 2.5 + along * 0.9 {
                continue;
            }
            let w = 1.0 - (vx * vx + vz * vz).sqrt() / (f(r) + 0.5);
            let n = noise(m.seed, x, 0, z);
            if w + 0.35 * n < 0.15 {
                continue;
            }
            let pile = if along < f(r) / 2.0 {
                round(w * 2.2 + 0.6 * n - 0.5).clamp(0, 2)
            } else {
                0
            };
            for y in g..=g + pile {
                let block = m.palette.scree.get(at3(m.seed, x, y, z));
                m.c.place(x, y, z, block, Layer::Rock);
            }
            m.finish(x, z, g, (g, g + pile));
        }
    }
    // A few blocks broken off the cliff, lying in the fan.
    for _ in 0..rng.int(1, 3) {
        let along = rng.range(1.5, f(r) - 2.0);
        let side = rng.range(-1.5, 1.5);
        let (bx, bz) = (
            f(fx) + down[0] * along - down[1] * side,
            f(fz) + down[1] * along + down[0] * side,
        );
        let Some(g) = m.ground.at(round(bx), round(bz)) else {
            continue;
        };
        let sa = rng.range(0.8, 1.6);
        let blob = Blob {
            centre: [bx, f(g) + 0.5, bz],
            a: sa,
            b: sa * rng.range(0.7, 1.0),
            v: sa * 0.8,
            dir: direction(rng),
            blocky: 0.8,
            rough: 0.2,
            support: true,
            crack: None,
        };
        m.blob(&blob, None);
    }
}

/// Smooth value noise in `-1..=1` on a 3-block lattice.
fn noise(seed: u64, x: i32, y: i32, z: i32) -> f64 {
    let cell = |v: i32| (v.div_euclid(3), f(v.rem_euclid(3)) / 3.0);
    let ((ix, tx), (iy, ty), (iz, tz)) = (cell(x), cell(y), cell(z));
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (sx, sy, sz) = (s(tx), s(ty), s(tz));
    let v = |dx: i32, dy: i32, dz: i32| {
        hash::unit(at3(seed ^ 0x401e, ix + dx, iy + dy, iz + dz)) * 2.0 - 1.0
    };
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let plane = |dy: i32| {
        lerp(
            lerp(v(0, dy, 0), v(1, dy, 0), sx),
            lerp(v(0, dy, 1), v(1, dy, 1), sx),
            sz,
        )
    };
    lerp(plane(0), plane(1), sy)
}
