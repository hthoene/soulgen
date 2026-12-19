//! Grottos: a cave dug into a slope, a half dome on a flat floor opening at the slope's foot.
//! Where the slope is too low for a roof of [`ROOF`] blocks over its back the grotto sinks into
//! the ground and a ramp leads down to it; where the dome reaches above the ground the column
//! is dug open to the sky, so nothing is left hanging.
//!
//! The way into the slope is the one of [`DIRECTIONS`] directions the model's ground rises most
//! along. A crystal field's grotto opens on its rim, its ramp coming down from the field's
//! floor; a dripstone grotto opens at its wonder's centre.

use std::f64::consts::TAU;

use soulgen_core::block::BlockId;
use soulgen_core::field::{ColumnSample, WorldModel};
use soulgen_core::object::{Ground, Object, top_block};
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::gradient3;
use soulgen_noise::hash::mix64;

use super::field::Hollow;
use super::{
    ANCHOR_FIELDS, Blocks, DOWN, FACES, Role, UP, above_water, centre, chance, extent, int, param,
    param_f,
};
use crate::flora::shape::{Rng, f, round};
use crate::wonders::Wonder;

/// The roof a grotto keeps over its back at least, in blocks.
const ROOF: i32 = 3;
/// Blocks a ramp climbs per block it runs.
const RAMP_SLOPE: f64 = 0.7;
/// Blocks a ramp's banks climb per block across.
const BANK_SLOPE: f64 = 1.2;
/// The most blocks a ramp climbs.
const MAX_RAMP: i32 = 10;
/// The directions a grotto may run into its slope.
const DIRECTIONS: u8 = 8;
/// Share of crystal fields with a grotto.
const FIELD_GROTTOS: f64 = 0.6;
/// Salts of a grotto's draws.
const GROTTO: u64 = 0x6a07;
const LINING: u64 = 0x1171;
const CEILING: u64 = 0xce11;
const FLOOR: u64 = 0xf100;
const WALLS: u64 = 0x3a11;

/// One grotto.
#[derive(Debug, Clone, Copy)]
struct Grotto {
    /// Its mouth.
    x: i32,
    z: i32,
    /// Y of its lowest air block, the floor's top block below it.
    y0: i32,
    /// The direction it runs into the slope, in radians from +X towards +Z.
    angle: f64,
    /// How far it runs into the slope, its half width and its height, in blocks.
    length: f64,
    half: f64,
    height: f64,
    /// Blocks the ramp down to its floor climbs.
    ramp: i32,
    seed: u64,
}

impl Grotto {
    fn object(&self, role: Role) -> Object {
        let ramp = f(self.ramp) * (1.0 / RAMP_SLOPE + 1.0 / BANK_SLOPE);
        let reach = round((self.length + self.half + ramp).ceil()) + 2;
        Object {
            extent: extent(
                (self.x, self.z),
                reach,
                (self.y0 - 2, self.y0 + round(self.height * 1.2) + 8),
            ),
            seed: self.seed,
            params: role.params(&[
                param(self.y0),
                param_f(self.angle),
                param_f(self.length),
                param_f(self.half),
                param_f(self.height),
                param(self.ramp),
            ]),
        }
    }

    fn decode(o: &Object) -> Self {
        let (x, z) = centre(o);
        let p = &o.params;
        Self {
            x,
            z,
            y0: int(p[1]),
            angle: f64::from(p[2]),
            length: f64::from(p[3]).max(2.0),
            half: f64::from(p[4]).max(1.0),
            height: f64::from(p[5]).max(2.0),
            ramp: int(p[6]),
            seed: o.seed,
        }
    }

    /// `(x, z)` along the grotto (into the slope) and across it, from its mouth.
    fn local(&self, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = (f(x - self.x), f(z - self.z));
        let (cos, sin) = (self.angle.cos(), self.angle.sin());
        (dx * cos + dz * sin, dz * cos - dx * sin)
    }

    /// Whether `(x, y, z)` lies in the grotto's dome.
    fn inside(&self, x: i32, y: i32, z: i32) -> bool {
        let up = f(y - self.y0);
        if up < 0.0 {
            return false;
        }
        let (u, v) = self.local(x, z);
        let (a, middle) = (0.55 * self.length, 0.45 * self.length);
        let wobble = 1.0 + 0.18 * gradient3(self.seed, f(x) * 0.18, f(y) * 0.25, f(z) * 0.18);
        ((u - middle) / a).powi(2) + (v / self.half).powi(2) + (up / self.height).powi(2) <= wobble
    }

    /// The highest block its dome may reach.
    fn ceiling(&self) -> i32 {
        self.y0 + round((self.height * 1.1).ceil())
    }

    /// The floor of the ramp at `(x, z)`, if the column lies on it: a path climbing from the
    /// grotto's floor, its banks sloping up on both sides.
    fn ramp_floor(&self, x: i32, z: i32) -> Option<i32> {
        if self.ramp <= 0 {
            return None;
        }
        let (u, v) = self.local(x, z);
        let front = -0.1 * self.length;
        let out = front - u;
        let run = f(self.ramp) / RAMP_SLOPE;
        let bank = v.abs() - 0.6 * self.half;
        (bank <= f(self.ramp) / BANK_SLOPE && u <= front + 2.0 && out <= run).then(|| {
            self.y0 + round(out.max(0.0) * RAMP_SLOPE) + round((bank.max(0.0) * BANK_SLOPE).ceil())
        })
    }

    /// Whether `(x, y, z)` touches the dome.
    fn touches(&self, x: i32, y: i32, z: i32) -> bool {
        FACES
            .iter()
            .any(|[dx, dy, dz]| self.inside(x + dx, y + dy, z + dz))
    }

    /// Whether the model's water at the sampled `columns` lies below its floor.
    fn above_water(&self, columns: &[&ColumnSample]) -> bool {
        columns
            .iter()
            .all(|s| s.water_level < crate::as_f32(self.y0) - 1.5 && s.river <= 0.0)
    }
}

/// The ground around a possible mouth along one direction.
#[derive(Debug, Clone, Copy)]
struct Slope {
    angle: f64,
    mouth: (i32, i32),
    /// The ground in front of the mouth, at it and in the slope behind.
    front: ColumnSample,
    at: ColumnSample,
    back: ColumnSample,
    /// The top ground blocks in front of the mouth, at it and behind, as the terrain builds them.
    tops: [i32; 3],
}

impl Slope {
    /// How much the model's ground rises from the front to the back.
    fn rise(&self) -> i32 {
        floor(self.back.height) - floor(self.front.height)
    }
}

/// The block a height lies in.
#[expect(clippy::cast_possible_truncation, reason = "a block height")]
fn floor(height: f32) -> i32 {
    height.floor() as i32
}

/// Of [`DIRECTIONS`] directions turned by `phase`, the one whose ground rises most from `ahead`
/// blocks in front of its mouth to `behind` blocks behind it; the mouth lies `offset` blocks
/// from `(x, z)` that way.
fn steepest(
    model: &dyn WorldModel,
    (x, z): (i32, i32),
    offset: f64,
    (ahead, behind): (f64, f64),
    phase: f64,
) -> Option<Slope> {
    let n = usize::from(DIRECTIONS);
    let mut positions = [[0, 0]; 3 * DIRECTIONS as usize];
    let mut angles = [0.0; DIRECTIONS as usize];
    for (i, angle) in angles.iter_mut().enumerate() {
        *angle =
            phase + TAU * f(i32::from(u8::try_from(i).unwrap_or(0))) / f(i32::from(DIRECTIONS));
        let (cos, sin) = (angle.cos(), angle.sin());
        let at = |d: f64| [x + round(cos * d), z + round(sin * d)];
        if let Some(p) = positions.get_mut(3 * i..3 * i + 3) {
            p.copy_from_slice(&[at(offset - ahead), at(offset), at(offset + behind)]);
        }
    }
    let mut samples = [ColumnSample::default(); 3 * DIRECTIONS as usize];
    model.sample(&positions, ANCHOR_FIELDS, &mut samples);
    (0..n)
        .filter_map(|i| {
            let [front, at, back] = [3 * i, 3 * i + 1, 3 * i + 2].map(|k| samples.get(k).copied());
            let columns: [[i32; 2]; 3] = positions.get(3 * i..3 * i + 3)?.try_into().ok()?;
            let [_, [mx, mz], _] = columns;
            Some((
                columns,
                Slope {
                    angle: *angles.get(i)?,
                    mouth: (mx, mz),
                    front: front?,
                    at: at?,
                    back: back?,
                    tops: [0; 3],
                },
            ))
        })
        .max_by_key(|(_, s)| s.rise())
        .map(|(columns, s)| Slope {
            tops: columns.map(|[x, z]| top_block(model, x, z)),
            ..s
        })
}

/// The floor and the ramp's climb of a grotto `height` blocks high whose mouth opens at
/// `entry` (the lowest air block in front of it) and whose slope reaches `back` behind it:
/// sunk below `entry` where the slope is too low for its roof.
fn sink(entry: i32, back: i32, height: f64) -> (i32, i32) {
    let y0 = entry.min(back - round(height) - ROOF).max(entry - MAX_RAMP);
    (y0, entry - y0)
}

/// The objects of dripstone grotto `w`: the grotto, opening at the wonder's centre.
pub(super) fn objects(w: &Wonder, model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
    let mut rng = Rng::new(mix64(w.seed ^ GROTTO));
    let length = f(w.size);
    let half = rng.range(3.0, 4.0) + length / 10.0;
    let height = rng.range(4.0, 5.5) + length / 10.0;
    let phase = rng.range(0.0, TAU);
    let Some(s) = steepest(model, (w.x, w.z), 0.0, (4.0, 0.7 * length), phase) else {
        return;
    };
    let (y0, ramp) = sink(s.tops[0] + 1, s.tops[2], height);
    let g = Grotto {
        x: s.mouth.0,
        z: s.mouth.1,
        y0,
        angle: s.angle,
        length,
        half,
        height,
        ramp,
        seed: w.seed,
    };
    if g.above_water(&[&s.front, &s.at, &s.back]) {
        found(g.object(Role::DripstoneGrotto));
    }
}

/// The grotto of crystal field `w` with hollow `hollow`, if it has one: opening on the rim
/// into the ground beside the field, entered down a ramp from the floor where that ground is
/// too low for its roof.
pub(super) fn of_field(w: &Wonder, hollow: &Hollow, model: &dyn WorldModel) -> Option<Object> {
    let mut rng = Rng::new(mix64(w.seed ^ GROTTO));
    if !rng.chance(FIELD_GROTTOS) {
        return None;
    }
    let length = rng.range(9.0, 14.0);
    let half = rng.range(3.0, 4.5);
    let height = rng.range(4.0, 6.0);
    let phase = rng.range(0.0, TAU);
    let s = steepest(
        model,
        (hollow.x, hollow.z),
        0.9 * hollow.r,
        (2.0, 0.7 * length),
        phase,
    )?;
    let entry = s.tops[1] - hollow.depth(s.mouth.0, s.mouth.1) + 1;
    let (y0, ramp) = sink(entry, s.tops[2], height);
    let g = Grotto {
        x: s.mouth.0,
        z: s.mouth.1,
        y0,
        angle: s.angle,
        length,
        half,
        height,
        ramp,
        seed: mix64(w.seed ^ GROTTO),
    };
    g.above_water(&[&s.at, &s.back])
        .then(|| g.object(Role::CrystalGrotto))
}

/// Whether a spot is ground a grotto is dug into and lined in.
fn solid(spot: Spot) -> bool {
    spot.is_ground() || spot == Spot::Rock
}

/// Draws grotto `o`, lined with dripstone if `dripstone`, else with amethyst and calcite.
pub(super) fn draw(
    b: &Blocks,
    o: &Object,
    dripstone: bool,
    (ground, c): (&Ground<'_>, &mut Canvas<'_, '_>),
) {
    let Some([x0, z0, x1, z1]) = o.extent.within(c.clip()) else {
        return;
    };
    let g = Grotto::decode(o);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let ramp = g.ramp_floor(x, z);
            let mut dome = None;
            for y in g.y0..=g.ceiling() {
                if g.inside(x, y, z) {
                    dome = Some(dome.map_or((y, y), |(low, _)| (low, y)));
                }
            }
            let floor = match (dome, ramp) {
                (Some((low, _)), Some(r)) => low.min(r),
                (Some((low, _)), None) => low,
                (None, Some(r)) => r,
                (None, None) => continue,
            };
            let Some(height) = ground.height(x, z) else {
                continue;
            };
            let gy = int(height.floor());
            let Some((surface, _)) = c.ground(x, z, gy.max(g.ceiling()) + 6, floor - 1) else {
                continue;
            };
            if !above_water(ground, x, z, floor - 1) {
                continue;
            }
            let open = dome.is_none_or(|(_, high)| surface <= high);
            if open {
                for y in floor..=surface {
                    c.place(x, y, z, b.air, Layer::Carve);
                }
                for y in surface + 1..=surface + 2 {
                    c.place(x, y, z, b.air, Layer::Clear);
                }
            } else {
                for y in floor..=surface {
                    if g.inside(x, y, z) || ramp.is_some_and(|r| y >= r) {
                        c.place(x, y, z, b.air, Layer::Carve);
                    }
                }
            }
            let Some((low, high)) = dome else {
                continue;
            };
            line(b, &g, dripstone, c, [x, z, low - 1, high + 1]);
            decorate(b, &g, dripstone, c, [x, z, low, high], open);
        }
    }
}

/// Lines the ground touching the dome in column `x, z` from `y0` to `y1`.
fn line(b: &Blocks, g: &Grotto, dripstone: bool, c: &mut Canvas<'_, '_>, [x, z, y0, y1]: [i32; 4]) {
    for y in y0..=y1 {
        if g.inside(x, y, z) || !g.touches(x, y, z) || !solid(c.spot(x, y, z)) {
            continue;
        }
        let u = chance(g.seed ^ LINING, x, y, z);
        let block = if dripstone {
            match u {
                u if u < 0.7 => b.dripstone,
                u if u < 0.8 => b.tuff,
                _ => continue,
            }
        } else {
            match u {
                u if u < 0.35 => b.amethyst,
                u if u < 0.75 => b.calcite,
                u if u < 0.9 => b.smooth_basalt,
                _ => b.tuff,
            }
        };
        c.place(x, y, z, block, Layer::Rock);
    }
}

/// Dresses column `x, z` of the dome from `low` to `high`: glow lichen, clusters or
/// stalactites on the ceiling unless the column is `open`, buds or stalagmites on the floor,
/// buds on crystal walls.
fn decorate(
    b: &Blocks,
    g: &Grotto,
    dripstone: bool,
    c: &mut Canvas<'_, '_>,
    [x, z, low, high]: [i32; 4],
    open: bool,
) {
    let room = high - low;
    if !open && solid(c.spot(x, high + 1, z)) {
        let u = chance(g.seed ^ CEILING, x, high, z);
        if dripstone && u < 0.3 {
            let n = 1 + round((chance(g.seed ^ CEILING ^ 1, x, high, z) * 4.0).floor());
            drip(c, &b.drips[0], [x, high, z], -n.min(room - 1));
        } else if u < if dripstone { 0.38 } else { 0.35 } {
            c.place(x, high, z, b.lichen[0], Layer::Decor);
        } else if !dripstone
            && u < 0.45
            && let Some(cluster) = b.crystal(chance(g.seed ^ CEILING ^ 2, x, high, z), DOWN)
        {
            c.place(x, high, z, cluster, Layer::Decor);
        }
    }
    if solid(c.spot(x, low - 1, z)) {
        let u = chance(g.seed ^ FLOOR, x, low, z);
        let (_, across) = g.local(x, z);
        if dripstone && u < 0.12 && across.abs() > 1.5 {
            let n = 1 + round((chance(g.seed ^ FLOOR ^ 1, x, low, z) * 3.0).floor());
            drip(c, &b.drips[1], [x, low, z], n.min(room - 2));
        } else if !dripstone
            && u < 0.08
            && let Some(bud) = b.crystal(u / 0.08, UP)
        {
            c.place(x, low, z, bud, Layer::Decor);
        }
    }
    if dripstone {
        return;
    }
    for y in low..=high {
        if !g.inside(x, y, z) || chance(g.seed ^ WALLS, x, y, z) >= 0.05 {
            continue;
        }
        let face = (2..6).find(|&i| {
            let [dx, _, dz] = FACES[i];
            !g.inside(x - dx, y, z - dz)
        });
        if let Some(face) = face
            && let Some(bud) = b.crystal(chance(g.seed ^ WALLS ^ 1, x, y, z), face)
        {
            c.place(x, y, z, bud, Layer::Decor);
        }
    }
}

/// Pointed dripstone of `|n|` blocks from `at`, down for negative `n`, up for positive, with
/// `drips` by thickness from the tip.
fn drip(c: &mut Canvas<'_, '_>, drips: &[BlockId; 4], [x, y, z]: [i32; 3], n: i32) {
    let (len, step) = (n.abs(), n.signum());
    for k in 0..len {
        let thickness = if k == len - 1 {
            0
        } else if k == len - 2 {
            1
        } else if k == 0 {
            3
        } else {
            2
        };
        if let Some(block) = drips.get(thickness) {
            c.place(x, y + k * step, z, *block, Layer::Decor);
        }
    }
}
