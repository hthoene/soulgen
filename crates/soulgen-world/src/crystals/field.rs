//! Crystal fields: a hollow with a wavy rim, floored with calcite, tuff and smooth basalt,
//! amethyst spires leaning outwards from its middle, buds on its floor, geodes cut open at the
//! surface and, where a hillside rises beside it, a crystal grotto ([`super::grotto`]).
//!
//! The spires stand in a jittered grid of [`SPACING`] blocks fixed in the world, in clumps:
//! denser and taller towards the middle, with gaps where a slow noise is low.

use std::f64::consts::TAU;

use soulgen_core::block::BlockId;
use soulgen_core::field::{ColumnSample, WorldModel};
use soulgen_core::object::{Ground, OBJECT_PARAMS, Object, top_block};
use soulgen_core::tree::{Canvas, Layer};
use soulgen_noise::gradient2;
use soulgen_noise::hash::{self, PRIME_X, PRIME_Z, lattice, mix64};

use super::{
    ANCHOR_FIELDS, Blocks, FACES, Role, UP, above_water, centre, chance, dry, extent, grotto, int,
    param, param_f,
};
use crate::flora::shape::{Rng, f, round};
use crate::wonders::Wonder;

/// Blocks between the cells of the grid spires stand in.
const SPACING: i32 = 6;
/// The heights of spires.
const HEIGHTS: (i32, i32) = (3, 16);
/// How far the mineral ground reaches beyond the rim, in rims (1 on the rim).
const RIM: f64 = 1.25;
/// How far the rim waves out at most, in rims.
const WAVE: f64 = 0.19;
/// Blocks of mineral ground under the floor.
const MINERAL: i32 = 3;
/// Where spires stand, in rims.
const SPIRES_WITHIN: f64 = 0.85;
/// Of a spire's height, the part where it tapers to its tip.
const TAPER: f64 = 0.4;
/// How far the foot of a spire reaches down to the ground below it at most.
const PLINTH: i32 = 10;
/// The farthest a spire reaches from its foot, in blocks.
const MAX_SPIRE_REACH: i32 = 12;
/// Salts of a field's draws.
const STANDS: u64 = 0x5714;
const CLUMPS: u64 = 0xc1a4;
const SIZE: u64 = 0x5123;
const LEAN: u64 = 0x1ea4;
const GEODES: u64 = 0x6e0d;
const MATERIAL: u64 = 0x3a7e;
const BUDS: u64 = 0xb0d5;

/// The hollow of a field: where its floor lies and how deep it is dug.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hollow {
    pub(super) x: i32,
    pub(super) z: i32,
    /// Its radius in blocks, before the rim waves.
    pub(super) r: f64,
    /// Blocks dug at its middle.
    deep: f64,
    /// The phases of the rim's waves.
    phases: [f64; 2],
}

impl Hollow {
    /// The hollow of field `w`.
    pub(super) fn of(w: &Wonder) -> Self {
        let r = f(w.size) / 2.0;
        Self::new((w.x, w.z), r, (r / 6.0).clamp(2.0, 5.0), w.seed)
    }

    fn new((x, z): (i32, i32), r: f64, deep: f64, seed: u64) -> Self {
        Self {
            x,
            z,
            r: r.max(4.0),
            deep,
            phases: [
                hash::unit(mix64(seed)) * TAU,
                hash::unit(mix64(!seed)) * TAU,
            ],
        }
    }

    /// How far `(x, z)` lies from the middle, in rims: 1 on the rim.
    pub(super) fn reach(&self, x: i32, z: i32) -> f64 {
        let (dx, dz) = (f(x - self.x), f(z - self.z));
        let a = dz.atan2(dx);
        let rim =
            1.0 + 0.12 * (3.0 * a + self.phases[0]).sin() + 0.07 * (5.0 * a + self.phases[1]).sin();
        dx.hypot(dz) / (self.r * rim)
    }

    /// Blocks dug at `(x, z)`.
    pub(super) fn depth(&self, x: i32, z: i32) -> i32 {
        let e = self.reach(x, z);
        if e >= 1.0 {
            0
        } else {
            round(self.deep * (1.0 - e * e))
        }
    }
}

/// The objects of crystal field `w` reaching into `area`: its floor, its spires and geodes and
/// its grotto.
pub(super) fn objects(
    w: &Wonder,
    area: [i32; 4],
    model: &dyn WorldModel,
    found: &mut dyn FnMut(Object),
) {
    let hollow = Hollow::of(w);
    let reach = round((hollow.r * (1.0 + WAVE) * RIM).ceil()) + 1;
    found(Object {
        extent: extent((w.x, w.z), reach, (-4096, 4096)),
        seed: w.seed,
        params: Role::Floor.params(&[param_f(hollow.r), param_f(hollow.deep)]),
    });
    // The grotto first: spires standing on its ramp reach down to it.
    if let Some(cave) = grotto::of_field(w, &hollow, model) {
        found(cave);
    }
    spires(w, &hollow, area, model, found);
    geodes(w, &hollow, area, model, found);
}

/// The spire of grid cell `(cx, cz)` in field `w`, if one stands there: its foot, height,
/// radius, lean and seed.
fn candidate(w: &Wonder, hollow: &Hollow, (cx, cz): (i32, i32)) -> Option<Spire> {
    let seed = mix64(w.seed ^ lattice(cx, PRIME_X) ^ lattice(cz, PRIME_Z));
    let draw = |salt: u64| hash::unit(mix64(seed ^ salt));
    let jitter = |salt: u64| round((draw(salt) * f(SPACING)).floor());
    let (x, z) = (cx * SPACING + jitter(0x1), cz * SPACING + jitter(0x2));
    let e = hollow.reach(x, z);
    if e > SPIRES_WITHIN {
        return None;
    }
    let clump = gradient2(w.seed ^ CLUMPS, f(x) * 0.07, f(z) * 0.07);
    if draw(STANDS) >= 0.4 * (1.0 - e.powi(3)) + 0.4 * clump {
        return None;
    }
    let scale = (f(w.size) / 50.0).clamp(0.6, 1.0);
    let size = draw(SIZE).powf(1.4) * (0.4 + 0.6 * (1.0 - e)) * scale;
    let h = HEIGHTS.0 + round(f(HEIGHTS.1 - HEIGHTS.0) * size);
    // Spires lean outwards from the middle, the outer ones more.
    let angle = f(z - w.z).atan2(f(x - w.x)) + (draw(LEAN) - 0.5);
    let lean = (0.05 + 0.25 * e) * draw(LEAN ^ 1);
    Some(Spire {
        x,
        z,
        h,
        rb: 0.6 + 0.09 * f(h),
        base: 0,
        lean: [angle.cos() * lean, angle.sin() * lean],
        seed,
    })
}

/// The spires of field `w` reaching into `area`.
fn spires(
    w: &Wonder,
    hollow: &Hollow,
    area: [i32; 4],
    model: &dyn WorldModel,
    found: &mut dyn FnMut(Object),
) {
    let [x0, z0, x1, z1] = area;
    let r = round((hollow.r * (1.0 + WAVE) * SPIRES_WITHIN).ceil());
    let cell = |v: i32| v.div_euclid(SPACING);
    let mut picks = Vec::new();
    for cz in cell(z0 - MAX_SPIRE_REACH).max(cell(w.z - r))
        ..=cell(z1 + MAX_SPIRE_REACH).min(cell(w.z + r))
    {
        for cx in cell(x0 - MAX_SPIRE_REACH).max(cell(w.x - r))
            ..=cell(x1 + MAX_SPIRE_REACH).min(cell(w.x + r))
        {
            if let Some(s) = candidate(w, hollow, (cx, cz))
                && extent((s.x, s.z), s.reach(), (0, 0)).overlaps(area)
            {
                picks.push(s);
            }
        }
    }
    if picks.is_empty() {
        return;
    }
    let positions: Vec<[i32; 2]> = picks.iter().map(|s| [s.x, s.z]).collect();
    let mut feet = vec![ColumnSample::default(); positions.len()];
    model.sample(&positions, ANCHOR_FIELDS, &mut feet);
    for (mut s, foot) in picks.into_iter().zip(feet) {
        if !dry(&foot) {
            continue;
        }
        s.base = top_block(model, s.x, s.z) - hollow.depth(s.x, s.z) + 1;
        found(Object {
            extent: extent((s.x, s.z), s.reach(), (s.base - PLINTH, s.base + s.h + 1)),
            seed: s.seed,
            params: Role::Spire.params(&[
                param(s.h),
                param_f(s.rb),
                param(s.base),
                param_f(s.lean[0]),
                param_f(s.lean[1]),
            ]),
        });
    }
}

/// One amethyst spire: a hexagonal prism tapering to its tip, leaning.
#[derive(Debug, Clone, Copy)]
struct Spire {
    /// Its foot.
    x: i32,
    z: i32,
    /// Its height above the floor.
    h: i32,
    /// Its radius below the taper.
    rb: f64,
    /// Y of its lowest block on the floor.
    base: i32,
    /// Blocks it leans along X and Z per block of height.
    lean: [f64; 2],
    seed: u64,
}

impl Spire {
    fn decode(o: &Object) -> Self {
        let p: &[f32; OBJECT_PARAMS] = &o.params;
        let (x, z) = centre(o);
        Self {
            x,
            z,
            h: int(p[1]).max(1),
            rb: f64::from(p[2]),
            base: int(p[3]),
            lean: [f64::from(p[4]), f64::from(p[5])],
            seed: o.seed,
        }
    }

    /// How far it reaches from its foot, its buds included.
    fn reach(&self) -> i32 {
        let lean = self.lean[0].hypot(self.lean[1]) * f(self.h);
        round((self.rb + lean).ceil()) + 2
    }

    /// Whether `(x, y, z)` is part of it; below its base it stands straight.
    fn inside(&self, x: i32, y: i32, z: i32) -> bool {
        let up = f(y - self.base);
        if up > f(self.h) {
            return false;
        }
        let lift = up.max(0.0);
        let t = lift / f(self.h);
        let r = self.rb * ((1.0 - t) / TAPER).min(1.0) + 0.45;
        let dx = f(x - self.x) - self.lean[0] * lift;
        let dz = f(z - self.z) - self.lean[1] * lift;
        hex(dx, dz) <= r
    }

    /// The side face of the spire `(x, y, z)` lies on, as the index of the direction pointing
    /// away from it ([`FACES`]), if it lies on one.
    fn face(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        (2..6).find(|&i| {
            let [dx, _, dz] = FACES[i];
            self.inside(x - dx, y, z - dz)
        })
    }
}

/// The distance to a hexagon's middle across its flat sides.
fn hex(dx: f64, dz: f64) -> f64 {
    (dx.abs() * 0.866 + dz.abs() * 0.5).max(dz.abs())
}

/// The floor of field `o`: dug out above the model's water, mineral ground fading out beyond
/// the rim, buds on the floor.
pub(super) fn floor(b: &Blocks, o: &Object, ground: &Ground<'_>, c: &mut Canvas<'_, '_>) {
    let Some([x0, z0, x1, z1]) = o.extent.within(c.clip()) else {
        return;
    };
    let hollow = Hollow::new(
        centre(o),
        f64::from(o.params[1]),
        f64::from(o.params[2]),
        o.seed,
    );
    for z in z0..=z1 {
        for x in x0..=x1 {
            let e = hollow.reach(x, z);
            let share = (RIM - e) / (RIM - 1.0);
            if share <= 0.0 || chance(o.seed, x, 0, z) >= share {
                continue;
            }
            let Some(height) = ground.height(x, z) else {
                continue;
            };
            let gy = int(height.floor());
            let Some((y, _)) = c.ground(x, z, gy + 4, gy - 8) else {
                continue;
            };
            let bottom = y - hollow.depth(x, z);
            if !above_water(ground, x, z, bottom - MINERAL) {
                continue;
            }
            for k in bottom + 1..=y {
                c.place(x, k, z, b.air, Layer::Carve);
            }
            for k in y + 1..=y + 2 {
                c.place(x, k, z, b.air, Layer::Clear);
            }
            for k in 0..MINERAL {
                c.place(
                    x,
                    bottom - k,
                    z,
                    mineral(b, o.seed, [x, bottom - k, z], k),
                    Layer::Rock,
                );
            }
            let u = chance(o.seed ^ BUDS, x, bottom, z);
            if e < 0.95
                && u < 0.05
                && let Some(bud) = b.crystal(u / 0.05, UP)
            {
                c.place(x, bottom + 1, z, bud, Layer::Decor);
            }
        }
    }
}

/// The mineral ground at `at`, `depth` blocks under the floor: patches of calcite, tuff and
/// smooth basalt, a few amethyst blocks in the floor.
fn mineral(b: &Blocks, seed: u64, [x, y, z]: [i32; 3], depth: i32) -> BlockId {
    if depth == 0 && chance(seed ^ MATERIAL, x, y, z) < 0.04 {
        return b.amethyst;
    }
    let n = gradient2(seed ^ MATERIAL, f(x) * 0.12, f(z) * 0.12)
        + 0.3 * (chance(seed, x, y, z) - 0.5)
        - 0.15 * f(depth);
    if n < -0.25 {
        b.tuff
    } else if n > 0.4 {
        b.smooth_basalt
    } else {
        b.calcite
    }
}

/// Draws spire `o`: amethyst on a calcite plinth down to the ground, a cluster on its tip, buds
/// on its sides.
pub(super) fn spire(b: &Blocks, o: &Object, c: &mut Canvas<'_, '_>) {
    let Some([x0, z0, x1, z1]) = o.extent.within(c.clip()) else {
        return;
    };
    let s = Spire::decode(o);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let mut highest = None;
            for y in s.base - 2..=s.base + s.h {
                if s.inside(x, y, z) {
                    c.place(x, y, z, b.amethyst, Layer::Rock);
                    highest = Some(y);
                } else if chance(s.seed, x, y, z) < 0.08
                    && let Some(face) = s.face(x, y, z)
                    && let Some(bud) = b.crystal(chance(s.seed ^ 1, x, y, z), face)
                {
                    c.place(x, y, z, bud, Layer::Decor);
                }
            }
            let Some(y) = highest else {
                continue;
            };
            let u = chance(s.seed ^ 2, x, y, z);
            let crown = if y >= s.base + s.h - 1 {
                b.crystal(0.99, UP)
            } else if u < 0.3 {
                b.crystal(u / 0.3, UP)
            } else {
                None
            };
            if let Some(crown) = crown {
                c.place(x, y + 1, z, crown, Layer::Decor);
            }
            if s.inside(x, s.base - 2, z) {
                let mut y = s.base - 3;
                while y > s.base - PLINTH && c.spot(x, y, z).is_open() {
                    c.place(x, y, z, b.calcite, Layer::Rock);
                    y -= 1;
                }
            }
        }
    }
}

/// The geodes of field `w` reaching into `area`: none to two, half sunk into the floor between
/// the middle and the rim.
fn geodes(
    w: &Wonder,
    hollow: &Hollow,
    area: [i32; 4],
    model: &dyn WorldModel,
    found: &mut dyn FnMut(Object),
) {
    let mut rng = Rng::new(mix64(w.seed ^ GEODES));
    let count = usize::from(rng.chance(0.7)) + usize::from(w.size >= 40 && rng.chance(0.4));
    for i in 0..count {
        let angle = rng.range(0.0, TAU);
        let d = rng.range(0.35, 0.75) * hollow.r;
        let rg = rng.range(4.0, 3.0 + f(w.size) / 12.0).clamp(4.0, 7.5);
        let tilt = rng.range(0.0, TAU);
        let (x, z) = (w.x + round(angle.cos() * d), w.z + round(angle.sin() * d));
        let reach = round(rg.ceil()) + 1;
        if !extent((x, z), reach, (0, 0)).overlaps(area) {
            continue;
        }
        let mut foot = [ColumnSample::default()];
        model.sample(&[[x, z]], ANCHOR_FIELDS, &mut foot);
        let [foot] = foot;
        let cy = top_block(model, x, z) - hollow.depth(x, z) + round(rg * 0.25);
        if !dry(&foot) || f64::from(foot.water_level) > f(cy) - rg {
            continue;
        }
        found(Object {
            extent: extent((x, z), reach, (cy - reach, cy + reach)),
            seed: mix64(w.seed ^ GEODES ^ u64::try_from(i + 1).unwrap_or(0)),
            params: Role::Geode.params(&[
                param_f(rg),
                param(cy),
                param_f(tilt.cos() * 0.45),
                param_f(tilt.sin() * 0.45),
            ]),
        });
    }
}

/// What a block of a geode is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shell {
    /// Outside it.
    Out,
    /// Inside it, above where it is cut open, or in its hollow: dug out.
    Open,
    Amethyst,
    Calcite,
    Basalt,
}

/// A geode cut open along a tilted plane a little above its middle.
#[derive(Debug, Clone, Copy)]
struct Geode {
    x: i32,
    z: i32,
    cy: i32,
    rg: f64,
    /// The tilt of the cut along X and Z.
    tilt: [f64; 2],
    seed: u64,
}

impl Geode {
    fn decode(o: &Object) -> Self {
        let (x, z) = centre(o);
        Self {
            x,
            z,
            rg: f64::from(o.params[1]),
            cy: int(o.params[2]),
            tilt: [f64::from(o.params[3]), f64::from(o.params[4])],
            seed: o.seed,
        }
    }

    fn shell(&self, x: i32, y: i32, z: i32) -> Shell {
        let (dx, dy, dz) = (f(x - self.x), f(y - self.cy), f(z - self.z));
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if d > self.rg {
            Shell::Out
        } else if d < self.rg - 2.4 || dy + self.tilt[0] * dx + self.tilt[1] * dz > 0.1 * self.rg {
            Shell::Open
        } else if d < self.rg - 1.6 {
            Shell::Amethyst
        } else if d < self.rg - 0.8 {
            Shell::Calcite
        } else {
            Shell::Basalt
        }
    }
}

/// Draws geode `o`: its shells, its hollow and the cut dug out, clusters and buds on the
/// amethyst inside.
pub(super) fn geode(b: &Blocks, o: &Object, ground: &Ground<'_>, c: &mut Canvas<'_, '_>) {
    let Some([x0, z0, x1, z1]) = o.extent.within(c.clip()) else {
        return;
    };
    let g = Geode::decode(o);
    let k = round(g.rg.ceil());
    for z in z0..=z1 {
        for x in x0..=x1 {
            if !above_water(ground, x, z, g.cy - k) {
                continue;
            }
            for y in g.cy - k..=g.cy + k {
                let block = match g.shell(x, y, z) {
                    Shell::Out => continue,
                    Shell::Open => {
                        c.place(x, y, z, b.air, Layer::Carve);
                        c.place(x, y, z, b.air, Layer::Clear);
                        continue;
                    }
                    Shell::Amethyst => b.amethyst,
                    Shell::Calcite => b.calcite,
                    Shell::Basalt => b.smooth_basalt,
                };
                c.place(x, y, z, block, Layer::Rock);
            }
            for y in g.cy - k..=g.cy + k {
                if g.shell(x, y, z) != Shell::Open || chance(g.seed, x, y, z) >= 0.35 {
                    continue;
                }
                let face = (0..FACES.len()).find(|&i| {
                    let [dx, dy, dz] = FACES[i];
                    g.shell(x - dx, y - dy, z - dz) == Shell::Amethyst
                });
                if let Some(face) = face
                    && let Some(crystal) = b.crystal(chance(g.seed ^ 1, x, y, z), face)
                {
                    c.place(x, y, z, crystal, Layer::Decor);
                }
            }
        }
    }
}
