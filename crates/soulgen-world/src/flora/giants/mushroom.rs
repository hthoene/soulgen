//! Giant mushroom forests: red domes and brown flat caps 15–40 blocks high on leaning stems,
//! some with side caps, shroomlight gills under the caps, over a floor of mycelium, podzol and
//! moss with small mushrooms.
//!
//! The mushrooms of a forest stand in a jittered grid of [`SPACING`] blocks (fixed in the
//! world, so every chunk finds the same), densest and tallest in the middle of the forest.

use std::f64::consts::TAU;

use soulgen_core::block::BlockId;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::object::{Ground, Object, top_block};
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::Lobes;
use soulgen_noise::gradient::gradient2;
use soulgen_noise::hash::{self, PRIME_X, PRIME_Z, lattice, mix64};

use super::super::shape::{Rng, f, round};
use super::{Blocks, Params, Role, centre, chance, dry, extent};
use crate::wonders::Wonder;

/// Blocks between the cells of the grid mushrooms stand in.
const SPACING: i32 = 15;
/// The heights of giant mushrooms.
const HEIGHTS: (i32, i32) = (15, 40);
/// The farthest a mushroom reaches from its stem's foot, in blocks.
const MAX_REACH: i32 = 24;
/// The fields a mushroom's foot needs.
const FOOT_FIELDS: FieldSet = FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River]);
/// Salts of a cell's draws.
const STANDS: u64 = 0x57a4;
const SIZE: u64 = 0x5123;
const BROWN: u64 = 0xb404;
const MULTI: u64 = 0x3417;
const SHAPE: u64 = 0x54a9;
const EDGE: u64 = 0xed6e;
/// How far noise pulls the floor's edge in from the forest's radius at most, as a share of it,
/// and the size of the noise's two octaves, blocks: the floor ends in lobes and frays, never in
/// a circle.
const FLOOR_EDGE: (f64, f64, f64) = (0.45, 36.0, 9.0);

/// Variant bits: a brown cap (else red) and side caps.
pub(super) const BROWN_BIT: usize = 1;
pub(super) const MULTI_BIT: usize = 2;

/// The radius of the cap of a mushroom `h` blocks high.
fn cap_radius(h: i32, brown: bool) -> f64 {
    f(h) * if brown { 0.36 } else { 0.28 } + 2.5
}

/// How far a mushroom leans at most, per block of height.
const LEAN: f64 = 0.12;
/// How far a forest's outline swings in from its footprint, a share of its radius.
const FOREST_SWING: f64 = 0.3;
/// How far a cap's rim swings in, a share of its radius.
const CAP_SWING: f64 = 0.16;

/// How far the outline of the forest of `seed` reaches towards `(dx, dz)`, a share of its
/// radius: random lobes, never beyond the footprint.
fn outline(seed: u64, dx: f64, dz: f64) -> f64 {
    let lobes = Lobes::new(seed ^ 0x0ed6, 2, 5);
    1.0 - FOREST_SWING * (0.5 + 0.5 * lobes.towards(dx, dz))
}

/// The distance of `(dx, dz)` from a cap's axis scaled by its lobed rim (from `seed`) and its
/// edge dithered at `(x, z)`: the rim lies at the cap's radius.
fn cap_distance(seed: u64, [dx, dz]: [i32; 2], [x, z]: [i32; 2]) -> f64 {
    let lobes = Lobes::new(seed ^ 0x0cab, 3, 7);
    let (fx, fz) = (f(dx), f(dz));
    let scale = 1.0 - CAP_SWING * (0.5 + 0.5 * lobes.towards(fx, fz));
    fx.hypot(fz) / scale + 0.5 * (chance(seed ^ 0xd17, x, 0, z) - 0.5)
}

/// How far the mushroom of `variant`, `h` blocks high, reaches from its foot.
pub(super) fn reach(h: i32, variant: usize) -> i32 {
    let cap = round((cap_radius(h, variant & BROWN_BIT != 0) + LEAN * f(h)).ceil()) + 1;
    if variant & MULTI_BIT == 0 {
        cap
    } else {
        cap.max(12)
    }
}

/// The objects of mushroom forest `w` reaching into `area`: its floor and its mushrooms.
pub(super) fn objects(
    w: &Wonder,
    area: [i32; 4],
    model: &dyn WorldModel,
    found: &mut dyn FnMut(Object),
) {
    let r = w.radius - 2;
    found(Object {
        extent: extent((w.x, w.z), r, (-4096, 4096)),
        seed: w.seed,
        params: Params {
            role: Role::Floor,
            variant: 0,
            height: r,
            ground: 0,
        }
        .encode(),
    });
    let mut picks = Vec::new();
    let [x0, z0, x1, z1] = area;
    let cell = |v: i32| v.div_euclid(SPACING);
    for cz in cell(z0 - MAX_REACH).max(cell(w.z - r))..=cell(z1 + MAX_REACH).min(cell(w.z + r)) {
        for cx in cell(x0 - MAX_REACH).max(cell(w.x - r))..=cell(x1 + MAX_REACH).min(cell(w.x + r))
        {
            if let Some(pick) = candidate(w, r, (cx, cz))
                && extent((pick.x, pick.z), pick.reach, (0, 0)).overlaps(area)
            {
                picks.push(pick);
            }
        }
    }
    if picks.is_empty() {
        return;
    }
    let positions: Vec<[i32; 2]> = picks.iter().map(|p| [p.x, p.z]).collect();
    let mut feet = vec![ColumnSample::default(); positions.len()];
    model.sample(&positions, FOOT_FIELDS, &mut feet);
    for (p, foot) in picks.into_iter().zip(feet) {
        if !dry(&foot) {
            continue;
        }
        let ground = top_block(model, p.x, p.z);
        found(Object {
            extent: extent((p.x, p.z), p.reach, (ground - 8, ground + p.height + 4)),
            seed: p.seed,
            params: Params {
                role: Role::Mushroom,
                variant: p.variant,
                height: p.height,
                ground,
            }
            .encode(),
        });
    }
}

/// A mushroom a forest's grid holds.
#[derive(Debug, Clone, Copy)]
struct Pick {
    /// Its foot.
    x: i32,
    z: i32,
    height: i32,
    variant: usize,
    /// How far it reaches from its foot.
    reach: i32,
    seed: u64,
}

/// The mushroom of cell `(cx, cz)` in forest `w` of radius `r`, if one stands there.
fn candidate(w: &Wonder, r: i32, (cx, cz): (i32, i32)) -> Option<Pick> {
    let seed = mix64(w.seed ^ lattice(cx, PRIME_X) ^ lattice(cz, PRIME_Z));
    let draw = |salt: u64| hash::unit(mix64(seed ^ salt));
    let jitter = |salt: u64| round((draw(salt) * f(SPACING)).floor());
    let (x, z) = (cx * SPACING + jitter(0x1), cz * SPACING + jitter(0x2));
    let (dx, dz) = (f(x - w.x), f(z - w.z));
    let d = dx.hypot(dz) / (f(r.max(1)) * outline(w.seed, dx, dz));
    if d > 1.0 || draw(STANDS) >= 0.7 * (1.0 - d.powi(4)) {
        return None;
    }
    let size = draw(SIZE).powf(1.3) * (0.6 + 0.4 * (1.0 - d));
    let h = HEIGHTS.0 + round(f(HEIGHTS.1 - HEIGHTS.0) * size);
    let variant = if draw(BROWN) < 0.5 { BROWN_BIT } else { 0 }
        | if draw(MULTI) < 0.35 { MULTI_BIT } else { 0 };
    let reach = reach(h, variant);
    if d * f(r) + f(reach) > f(r) {
        return None;
    }
    Some(Pick {
        x,
        z,
        height: h,
        variant,
        reach,
        seed: mix64(seed ^ SHAPE),
    })
}

/// Draws the giant mushroom `o`.
pub(super) fn draw(b: &Blocks, o: &Object, p: Params, c: &mut Canvas<'_, '_>) {
    let mut rng = Rng::new(o.seed);
    let (x, z) = centre(o);
    let (h, g) = (p.height, p.ground);
    let brown = p.variant & BROWN_BIT != 0;
    let angle = rng.range(0.0, TAU);
    let lean = rng.range(0.0, LEAN) * f(h);
    let rs = match h {
        ..22 => 1.0,
        22..32 => 1.5,
        _ => 2.0,
    };
    let axis = |y: i32| {
        let t = f(y - g) / f(h);
        let off = lean * t * t;
        [f(x) + angle.cos() * off, f(z) + angle.sin() * off]
    };
    for y in g + 1..g + h {
        let flare = if y < g + 3 { 1.0 } else { 0.0 };
        disc(c, b.stem, (axis(y), y), rs + flare, y == g + 1);
    }
    let [tx, tz] = axis(g + h).map(round);
    let rc = cap_radius(h, brown);
    let gills = mix64(o.seed ^ 0x9111);
    if brown {
        brown_cap(c, b, [tx, g + h, tz], rc, gills);
    } else {
        red_cap(c, b, [tx, g + h, tz], rc, gills);
    }
    if p.variant & MULTI_BIT != 0 {
        for _ in 0..rng.int(1, 2) {
            let y = g + round(f(h) * rng.range(0.45, 0.7));
            let [ax, az] = axis(y);
            let a = rng.range(0.0, TAU);
            let (out, up) = (rng.range(3.0, 6.0), rng.int(3, 6));
            let end = [round(ax + a.cos() * out), y + up, round(az + a.sin() * out)];
            stalk(c, b.stem, [ax, f(y), az], end);
            let small = rng.range(3.0, 4.5);
            let seed = rng.next();
            if rng.chance(0.5) {
                brown_cap(c, b, [end[0], end[1] + 1, end[2]], small + 0.5, seed);
            } else {
                red_cap(c, b, [end[0], end[1] + 1, end[2]], small, seed);
            }
        }
    }
}

/// A disc of `block` of radius `r` around `[x, z]` at `y`; `foot` reaches each of its columns
/// down to the ground.
fn disc(c: &mut Canvas<'_, '_>, block: BlockId, ([x, z], y): ([f64; 2], i32), r: f64, foot: bool) {
    let k = round(r.ceil());
    let (cx, cz) = (round(x), round(z));
    for dz in -k..=k {
        for dx in -k..=k {
            if f(dx).hypot(f(dz)) > r + 0.3 {
                continue;
            }
            let (px, pz) = (cx + dx, cz + dz);
            c.place(px, y, pz, block, Layer::Log);
            if foot {
                for d in 1..=8 {
                    if !c.spot(px, y - d, pz).is_open() {
                        break;
                    }
                    c.place(px, y - d, pz, block, Layer::Log);
                }
            }
        }
    }
}

/// A thin stalk of `block` from `from` to `to`.
fn stalk(c: &mut Canvas<'_, '_>, block: BlockId, from: [f64; 3], to: [i32; 3]) {
    let d = [0, 1, 2].map(|k| f(to[k]) - from[k]);
    let steps = round(d.iter().fold(0.0_f64, |m, v| m.max(v.abs()))).max(1);
    for i in 0..=steps {
        let t = f(i) / f(steps);
        let [x, y, z] = [0, 1, 2].map(|k| round(from[k] + d[k] * t));
        c.place(x, y, z, block, Layer::Log);
    }
}

/// A red dome of radius `rc` whose top is at `top`, its sides hanging down, hollow, with
/// shroomlight gills under the shell; its gills and ragged rim come from `seed`.
fn red_cap(c: &mut Canvas<'_, '_>, b: &Blocks, top: [i32; 3], rc: f64, seed: u64) {
    let hc = rc * 0.7;
    let (ri, hi) = (rc - 1.3, hc - 1.3);
    let skirt = round(rc * 0.35);
    let centre_y = top[1] - round(hc);
    let k = round(rc.ceil());
    let up = round(hc.ceil());
    for dz in -k..=k {
        for dx in -k..=k {
            let (x, z) = (top[0] + dx, top[2] + dz);
            let rho = cap_distance(seed, [dx, dz], [x, z]);
            if rho > rc {
                continue;
            }
            let mut lowest = None;
            for dy in -skirt..=up {
                let fy = f(dy);
                let (outer, inner) = if dy >= 0 {
                    (
                        (rho / rc).powi(2) + (fy / hc).powi(2) <= 1.0,
                        (rho / ri).powi(2) + (fy / hi).powi(2) <= 1.0,
                    )
                } else {
                    (true, rho <= ri)
                };
                if outer && !inner {
                    c.place(x, centre_y + dy, z, b.caps[0], Layer::Log);
                    if dy >= 0 && lowest.is_none() {
                        lowest = Some(dy);
                    }
                }
            }
            let gill = (0.3 * rc..=0.85 * rc).contains(&rho) && chance(seed, x, 0, z) < 0.12;
            if let Some(dy) = lowest.filter(|&dy| dy > 0 && gill) {
                c.place(x, centre_y + dy - 1, z, b.shroomlight, Layer::Log);
            }
        }
    }
}

/// A brown flat cap of radius `rc` at `at`, raised in the middle and drooping at the rim, with
/// shroomlight gills under it; its gills and ragged rim come from `seed`.
fn brown_cap(c: &mut Canvas<'_, '_>, b: &Blocks, at: [i32; 3], rc: f64, seed: u64) {
    let k = round(rc.ceil());
    for dz in -k..=k {
        for dx in -k..=k {
            let (x, z) = (at[0] + dx, at[2] + dz);
            let rho = cap_distance(seed, [dx, dz], [x, z]);
            if rho > rc {
                continue;
            }
            let thick = rho < 0.45 * rc;
            let y = at[1] + i32::from(thick) - i32::from(rho > 0.85 * rc);
            c.place(x, y, z, b.caps[1], Layer::Log);
            let bottom = if thick {
                c.place(x, y - 1, z, b.caps[1], Layer::Log);
                y - 1
            } else {
                y
            };
            if (0.3 * rc..=0.8 * rc).contains(&rho) && chance(seed, x, 0, z) < 0.08 {
                c.place(x, bottom - 1, z, b.shroomlight, Layer::Log);
            }
        }
    }
}

/// The floor of mushroom forest `o`: mycelium, podzol and moss, thinning to the forest's edge,
/// with small mushrooms and moss carpets. Columns under water stay.
pub(super) fn floor(b: &Blocks, o: &Object, ground: &Ground<'_>, c: &mut Canvas<'_, '_>) {
    let (x, z) = centre(o);
    let r = f(Params::decode(&o.params).height.max(1));
    let [x0, z0, x1, z1] = c.clip();
    for bz in z0..=z1 {
        for bx in x0..=x1 {
            let (large, small) = (FLOOR_EDGE.1, FLOOR_EDGE.2);
            let edge = 0.7 * gradient2(o.seed ^ EDGE, f(bx) / large, f(bz) / large)
                + 0.3 * gradient2(o.seed ^ EDGE ^ 1, f(bx) / small, f(bz) / small);
            let pull = 1.0 + FLOOR_EDGE.0 * (0.5 + 0.5 * edge).clamp(0.0, 1.0);
            let (dx, dz) = (f(bx - x), f(bz - z));
            let d = dx.hypot(dz) / (r * outline(o.seed, dx, dz)) * pull;
            let (Some(height), Some(water)) = (ground.height(bx, bz), ground.water_level(bx, bz))
            else {
                continue;
            };
            if d > 1.0 || water > height - 1.0 {
                continue;
            }
            #[expect(clippy::cast_possible_truncation, reason = "a block height")]
            let gy = height.floor() as i32;
            let Some((y, Spot::Soil)) = c.ground(bx, bz, gy + 4, gy - 6) else {
                continue;
            };
            let fall = 1.0 - d * d;
            let u = chance(o.seed, bx, 0, bz);
            let block = if u < 0.45 * fall {
                b.mycelium
            } else if u < 0.6 * fall {
                b.podzol
            } else if u < 0.68 * fall {
                b.moss
            } else {
                continue;
            };
            c.place(bx, y, bz, block, Layer::Ground);
            let v = chance(o.seed ^ 5, bx, y, bz);
            if block == b.moss && v < 0.4 {
                c.place(bx, y + 1, bz, b.decor.moss_carpet, Layer::Decor);
            } else if v < 0.07 {
                let kind = usize::from(v < 0.035);
                c.place(bx, y + 1, bz, b.decor.mushrooms[kind], Layer::Decor);
            }
        }
    }
}
