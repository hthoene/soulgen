//! Geothermal wonders (`docs/design/fantasy-nature.md`, F6 and T9), drawn as large objects
//! across chunks ([`soulgen_core::object`]):
//!
//! - **Hot springs** (`hot_springs`): a basin of pools with calcite beds and rims of orange and
//!   yellow terracotta among geyser cones of calcite and vents flush with the ground.
//! - **Sinter terraces** (`sinter_terraces`): white calcite pools stepping down a slope in rows
//!   of one to three lobes, each row 1–3 blocks below the one above, from a hot spring at the
//!   top.
//! - **Volcano vents** (`[wonders] volcano_vents`): small pools and cones ringed with yellow
//!   terracotta and tuff on the outer flanks of volcanoes.
//!
//! A hot pool or cone steams: a magma block lies under its vent and a bubble column rises from
//! it to the surface. Magma lies only under water, never where one walks dry-shod.
//!
//! Water never spills: a pool is still water held in on every side. Its bed is solid and filled
//! down to the ground wherever that lies lower (over a cave or a drop), and every column beside
//! its water is solid up to its level (the rim, walled up from the ground on a slope). Pools of
//! different levels keep at least one block of rim between their waters; lobes of one row share
//! their level and may meet.
//!
//! Where a pool or cone lies, its level and shape come from the wonder's seed and the model's
//! ground at its centre; what a drawing reads from the blocks decides only its own column.

mod layout;

use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::field::WorldModel;
use soulgen_core::hook::Hook;
use soulgen_core::object::{Extent, Ground, LargeObject, OBJECT_PARAMS, Object, Objects};
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::Lobes;
use soulgen_noise::hash::{self, PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};

use crate::flora::blocks;
use crate::wonders::{Wonders, WondersConfig};

/// How far the outline of a pool or cone swings in, a share of its size.
const SWING: f64 = 0.25;
/// Blocks the support under a pool or cone reaches down at most, over a cave or a drop.
const SUPPORT: i32 = 48;
/// Blocks above its level and the ground a pool clears at most: the plant on the ground.
const HEADROOM: i32 = 1;
/// Blocks around a vent its sulphur apron reaches beyond the rim.
const APRON: i32 = 3;
/// The 8 neighbouring columns.
const NEIGHBOURS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// What a feature is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// A hot spring's pool or geyser: calcite and dripstone, terracotta rims.
    Spring,
    /// The spring at the top of sinter terraces: calcite, terracotta rims.
    Source,
    /// A sinter terrace: white calcite.
    Terrace,
    /// A volcano vent: tuff, yellow terracotta and a sulphur apron.
    Vent,
}

impl Look {
    const ALL: [Self; 4] = [Self::Spring, Self::Source, Self::Terrace, Self::Vent];
}

/// The shape of a feature.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Form {
    /// A pool: an ellipse of semi-axes `a` and `b` (blocks), `a` along `angle` (radians),
    /// `depth` blocks deep at its centre.
    Pool {
        a: f64,
        b: f64,
        angle: f64,
        depth: i32,
    },
    /// A cone `height` blocks above its foot and `radius` blocks wide there (at least 1.5),
    /// with a vent on its flat top.
    Cone { radius: f64, height: i32 },
}

/// One pool or cone.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Feature {
    form: Form,
    look: Look,
    /// Whether a magma block under its vent makes it steam.
    hot: bool,
    /// Y of a pool's water surface, of the ground at a cone's foot.
    level: i32,
}

impl Feature {
    /// Blocks its blocks reach from its centre column.
    fn reach(&self) -> i32 {
        let shape = match self.form {
            Form::Pool { a, b, .. } => a.max(b),
            Form::Cone { radius, .. } => radius,
        };
        ceil(shape) + 1 + if self.look == Look::Vent { APRON } else { 0 }
    }

    /// The object of the feature centred on `(x, z)`.
    fn object(self, (x, z): (i32, i32), seed: u64) -> Object {
        let r = self.reach();
        Object {
            extent: Extent {
                min: [x - r, self.level - SUPPORT, z - r],
                max: [x + r, self.level + 16, z + r],
            },
            seed,
            params: self.encode(),
        }
    }

    fn encode(self) -> [f32; OBJECT_PARAMS] {
        let mut out = [0.0; OBJECT_PARAMS];
        out[0] = match self.look {
            Look::Spring => 0.0,
            Look::Source => 1.0,
            Look::Terrace => 2.0,
            Look::Vent => 3.0,
        };
        out[1] = if self.hot { 1.0 } else { 0.0 };
        out[2] = crate::as_f32(self.level);
        match self.form {
            Form::Pool { a, b, angle, depth } => {
                out[3] = 0.0;
                out[4] = crate::to_f32(a);
                out[5] = crate::to_f32(b);
                out[6] = crate::to_f32(angle);
                out[7] = crate::as_f32(depth);
            }
            Form::Cone { radius, height } => {
                out[3] = 1.0;
                out[4] = crate::to_f32(radius);
                out[5] = crate::as_f32(height);
            }
        }
        out
    }

    fn decode(p: &[f32; OBJECT_PARAMS]) -> Self {
        let look = usize::try_from(int(p[0])).unwrap_or(0);
        Self {
            form: if int(p[3]) == 0 {
                Form::Pool {
                    a: f64::from(p[4]),
                    b: f64::from(p[5]),
                    angle: f64::from(p[6]),
                    depth: int(p[7]),
                }
            } else {
                Form::Cone {
                    radius: f64::from(p[4]),
                    height: int(p[5]),
                }
            },
            look: Look::ALL.get(look).copied().unwrap_or(Look::Spring),
            hot: int(p[1]) != 0,
            level: int(p[2]),
        }
    }
}

/// A whole-numbered parameter back as an integer.
#[expect(
    clippy::cast_possible_truncation,
    reason = "parameters hold block heights and small counts"
)]
fn int(v: f32) -> i32 {
    v.round() as i32
}

/// `v` rounded up to whole blocks.
#[expect(
    clippy::cast_possible_truncation,
    reason = "sizes of pools and cones are a few blocks"
)]
fn ceil(v: f64) -> i32 {
    v.ceil() as i32
}

/// `v` rounded to whole blocks.
#[expect(
    clippy::cast_possible_truncation,
    reason = "offsets and heights of a few dozen blocks"
)]
fn round(v: f64) -> i32 {
    v.round() as i32
}

/// The object `(x, z)` centres on: the middle of its extent, which is always square around it.
fn centre(o: &Object) -> (i32, i32) {
    let e = o.extent;
    (
        e.min[0] + (e.max[0] - e.min[0]) / 2,
        e.min[2] + (e.max[2] - e.min[2]) / 2,
    )
}

/// A value in `[0, 1)` for the block position, under `seed`.
fn chance(seed: u64, x: i32, y: i32, z: i32) -> f64 {
    hash::unit(mix64(
        seed ^ lattice(x, PRIME_X) ^ lattice(y, PRIME_Y) ^ lattice(z, PRIME_Z),
    ))
}

/// The blocks of geothermal features, resolved once per world.
#[derive(Debug)]
struct Blocks {
    air: BlockId,
    water: BlockId,
    /// A bubble column pulling down: the steam over a magma block.
    bubbles: BlockId,
    magma: BlockId,
    calcite: BlockId,
    dripstone: BlockId,
    tuff: BlockId,
    orange: BlockId,
    yellow: BlockId,
}

impl Blocks {
    fn new(r: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| blocks::block(r, name, properties);
        Ok(Self {
            air: b("air", "")?,
            water: b("water", "level=0")?,
            bubbles: b("bubble_column", "drag=true")?,
            magma: b("magma_block", "")?,
            calcite: b("calcite", "")?,
            dripstone: b("dripstone_block", "")?,
            tuff: b("tuff", "")?,
            orange: b("orange_terracotta", "")?,
            yellow: b("yellow_terracotta", "")?,
        })
    }

    /// The spots of the blocks beyond those trees know.
    fn add_kinds(&self, kinds: &mut soulgen_core::tree::Kinds) {
        for block in [self.magma, self.dripstone, self.orange, self.yellow] {
            kinds.add(block, Spot::Rock, 0);
        }
        kinds.add(self.bubbles, Spot::Water, 0);
    }

    /// The bed of a pool of `look`, `q` (0 at the centre, 1 at the shore) out, for the random
    /// value `v`.
    fn bed(&self, look: Look, q: f64, v: f64) -> BlockId {
        match look {
            // Mats of orange and yellow in the warm shallows, white sinter below.
            Look::Spring if q > 0.55 => self.mat(v),
            Look::Spring | Look::Source | Look::Terrace => self.sinter(v),
            Look::Vent if v < 0.3 => self.yellow,
            Look::Vent => self.tuff,
        }
    }

    /// The top of a rim of `look`, for the random value `v`.
    fn rim(&self, look: Look, v: f64) -> BlockId {
        match look {
            Look::Spring | Look::Source if v < 0.75 => self.mat(v / 0.75),
            Look::Spring | Look::Source | Look::Terrace => self.calcite,
            Look::Vent => self.sulphur(v),
        }
    }

    /// What walls and supports of `look` are made of, for the random value `v`.
    fn wall(&self, look: Look, v: f64) -> BlockId {
        match look {
            Look::Vent => self.tuff,
            _ => self.sinter(v),
        }
    }

    /// Calcite streaked with dripstone.
    fn sinter(&self, v: f64) -> BlockId {
        if v < 0.15 {
            self.dripstone
        } else {
            self.calcite
        }
    }

    /// Orange and yellow mats.
    fn mat(&self, v: f64) -> BlockId {
        if v < 0.6 { self.orange } else { self.yellow }
    }

    /// Sulphur crusts on tuff.
    fn sulphur(&self, v: f64) -> BlockId {
        if v < 0.5 {
            self.yellow
        } else if v < 0.7 {
            self.orange
        } else {
            self.tuff
        }
    }
}

/// The geothermal wonders of a world as one kind of large object.
#[derive(Debug)]
struct Geothermal {
    wonders: Arc<Wonders>,
    blocks: Blocks,
    /// The wonder kinds drawn here.
    hot_springs: Option<u16>,
    sinter_terraces: Option<u16>,
    volcanoes: Option<u16>,
    /// Vents per 100 blocks of a volcano's width.
    vents: f64,
    /// Blocks beyond the area volcanoes are looked for: their vents lie beyond their footprint.
    margin: i32,
}

impl LargeObject for Geothermal {
    fn name(&self) -> &'static str {
        "geothermal"
    }

    fn objects(&self, area: [i32; 4], model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
        let mut near = Vec::new();
        self.wonders.around(area, &mut near);
        for w in &near {
            let kind = Some(w.kind);
            if kind == self.hot_springs {
                layout::springs(w, model, found);
            } else if kind == self.sinter_terraces {
                layout::terraces(w, model, found);
            }
        }
        if self.volcanoes.is_some() {
            near.clear();
            let [x0, z0, x1, z1] = area;
            let m = self.margin;
            self.wonders
                .around([x0 - m, z0 - m, x1 + m, z1 + m], &mut near);
            for w in near.iter().filter(|w| Some(w.kind) == self.volcanoes) {
                layout::vents(w, self.vents, model, found);
            }
        }
    }

    fn draw(&self, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
        draw(&self.blocks, object, ground, canvas);
    }
}

/// Draws the feature `o` with `b`.
fn draw(b: &Blocks, o: &Object, ground: &Ground<'_>, c: &mut Canvas<'_, '_>) {
    let Some([x0, z0, x1, z1]) = o.extent.within(c.clip()) else {
        return;
    };
    let f = Feature::decode(&o.params);
    let (cx, cz) = centre(o);
    let lobes = Lobes::new(o.seed ^ 0x10be, 2, 5);
    let pool = match f.form {
        Form::Pool {
            a,
            b: minor,
            angle,
            depth,
        } => Some(Pool::new((a, minor, angle, depth), lobes)),
        Form::Cone { .. } => None,
    };
    for z in z0..=z1 {
        for x in x0..=x1 {
            let at = Column {
                x,
                z,
                dx: x - cx,
                dz: z - cz,
                seed: o.seed,
            };
            let drawn = match (f.form, &pool) {
                (_, Some(pool)) => pool_column(b, &f, pool, at, ground, c),
                (Form::Cone { radius, height }, None) => {
                    cone_column(b, &f, (radius, height), (at, &lobes), c)
                }
                (Form::Pool { .. }, None) => false,
            };
            if !drawn && f.look == Look::Vent {
                apron(b, &f, at, c);
            }
        }
    }
}

/// A column of a feature: where it is and where from the feature's centre.
#[derive(Debug, Clone, Copy)]
struct Column {
    x: i32,
    z: i32,
    dx: i32,
    dz: i32,
    /// The feature's seed.
    seed: u64,
}

impl Column {
    /// A random value for the block at `y`.
    fn chance(self, y: i32) -> f64 {
        chance(self.seed, self.x, y, self.z)
    }

    const fn is_centre(self) -> bool {
        self.dx == 0 && self.dz == 0
    }
}

/// The outline of a pool: an ellipse with random lobes and dents, never beyond the ellipse.
#[derive(Debug, Clone, Copy)]
struct Pool {
    /// Inverse squared semi-axes.
    ia: f64,
    ib: f64,
    cos: f64,
    sin: f64,
    depth: i32,
    lobes: Lobes,
}

impl Pool {
    /// The pool of semi-axes `a` and `b`, `a` along `angle`, `depth` deep, lobed by `lobes`.
    fn new((a, b, angle, depth): (f64, f64, f64, i32), lobes: Lobes) -> Self {
        Self {
            ia: 1.0 / (a * a).max(1.0),
            ib: 1.0 / (b * b).max(1.0),
            cos: angle.cos(),
            sin: angle.sin(),
            depth: depth.max(1),
            lobes,
        }
    }

    /// How far out `(dx, dz)` lies: below 1 inside, 0 at the centre.
    fn q(&self, dx: i32, dz: i32) -> f64 {
        let (dx, dz) = (f64::from(dx), f64::from(dz));
        let u = dx * self.cos + dz * self.sin;
        let v = dz * self.cos - dx * self.sin;
        let shrink = 1.0 - SWING * (0.5 + 0.5 * self.lobes.towards(dx, dz));
        (u * u * self.ia + v * v * self.ib) / (shrink * shrink)
    }

    fn holds(&self, dx: i32, dz: i32) -> bool {
        self.q(dx, dz) <= 1.0
    }
}

/// Draws column `at` of pool feature `f`; whether it is the pool's water or rim.
fn pool_column(
    b: &Blocks,
    f: &Feature,
    pool: &Pool,
    at: Column,
    ground: &Ground<'_>,
    c: &mut Canvas<'_, '_>,
) -> bool {
    if pool.holds(at.dx, at.dz) {
        water(b, f, pool, at, ground, c);
        true
    } else if NEIGHBOURS
        .iter()
        .any(|&(nx, nz)| pool.holds(at.dx + nx, at.dz + nz))
    {
        c.place(
            at.x,
            f.level,
            at.z,
            b.rim(f.look, at.chance(f.level)),
            Layer::Rock,
        );
        support(b, f.look, at, f.level - 1, c);
        c.place(at.x, f.level + 1, at.z, b.air, Layer::Clear);
        true
    } else {
        false
    }
}

/// Fills column `at` of a pool with water on a solid bed, clearing the ground above.
fn water(
    b: &Blocks,
    f: &Feature,
    pool: &Pool,
    at: Column,
    ground: &Ground<'_>,
    c: &mut Canvas<'_, '_>,
) {
    let (x, z) = (at.x, at.z);
    let q = pool.q(at.dx, at.dz);
    let depth = 1 + round(f64::from(pool.depth - 1) * (1.0 - q));
    let floor = f.level - depth;
    let top = ground
        .height(x, z)
        .map_or(f.level, |h| round(f64::from(h).floor()))
        .max(f.level)
        + HEADROOM;
    for y in f.level + 1..=top {
        if c.spot(x, y, z) == Spot::Air {
            break;
        }
        if !c.place(x, y, z, b.air, Layer::Carve) {
            c.place(x, y, z, b.air, Layer::Clear);
        }
    }
    let vent = f.hot && at.is_centre();
    let bed = if vent {
        b.magma
    } else {
        b.bed(f.look, q, at.chance(floor))
    };
    let steams = c.place(x, floor, z, bed, Layer::Rock) && vent;
    support(b, f.look, at, floor - 1, c);
    let fill = if steams { b.bubbles } else { b.water };
    for y in floor + 1..=f.level {
        c.place(x, y, z, fill, Layer::Fill);
    }
}

/// Fills the open blocks of column `at` from `y` down to the ground with walls of `look`.
fn support(b: &Blocks, look: Look, at: Column, y: i32, c: &mut Canvas<'_, '_>) {
    for y in (y - SUPPORT..=y).rev() {
        if !matches!(c.spot(at.x, y, at.z), Spot::Air | Spot::Plant | Spot::Decor) {
            return;
        }
        c.place(at.x, y, at.z, b.wall(look, at.chance(y)), Layer::Rock);
    }
}

/// Draws column `at` of cone feature `f` of `(radius, height)`; whether the cone covers it.
fn cone_column(
    b: &Blocks,
    f: &Feature,
    (radius, height): (f64, i32),
    (at, lobes): (Column, &Lobes),
    c: &mut Canvas<'_, '_>,
) -> bool {
    let (dx, dz) = (f64::from(at.dx), f64::from(at.dz));
    let d = dx.hypot(dz) / (1.0 - SWING * (0.5 + 0.5 * lobes.towards(dx, dz)));
    if d > radius + 0.5 {
        return false;
    }
    let crest = d <= 1.5;
    let h = if crest {
        height
    } else {
        round(f64::from(height) * (radius + 0.5 - d) / (radius - 1.0).max(0.5)).clamp(0, height)
    };
    let (x, z) = (at.x, at.z);
    let top = f.level + h;
    for y in f.level - 1..=top {
        let v = at.chance(y);
        let block = if y == top && crest {
            b.rim(f.look, v)
        } else if y < f.level {
            b.wall(Look::Vent, v)
        } else {
            b.wall(f.look, v)
        };
        c.place(x, y, z, block, Layer::Rock);
    }
    support(b, f.look, at, f.level - 2, c);
    c.place(x, top + 1, z, b.air, Layer::Clear);
    if f.hot && at.is_centre() && c.place(x, top - 1, z, b.magma, Layer::Rock) {
        c.place(x, top, z, b.bubbles, Layer::Fill);
    }
    true
}

/// Crusts the ground of column `at` around vent `f` with sulphur, thinning out.
fn apron(b: &Blocks, f: &Feature, at: Column, c: &mut Canvas<'_, '_>) {
    let d = f64::from(at.dx).hypot(f64::from(at.dz));
    let inner = f64::from(f.reach() - 1 - APRON);
    let share = 0.8 * (1.0 - (d - inner) / f64::from(APRON + 1));
    if at.chance(0) >= share {
        return;
    }
    if let Some((y, _)) = c.ground(at.x, at.z, f.level + 8, f.level - 8) {
        c.place(at.x, y, at.z, b.sulphur(at.chance(y)), Layer::Rock);
    }
}

/// The populate hook drawing the geothermal wonders of `wonders` (configured by `config`) on the
/// ground of `model`; `None` when none can stand.
pub(crate) fn build(
    wonders: Option<&Arc<Wonders>>,
    config: &WondersConfig,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
) -> soulgen_core::Result<Option<Box<dyn Hook>>> {
    let Some(wonders) = wonders else {
        return Ok(None);
    };
    let standing = |name: &str| Wonders::kind_index(name).filter(|&k| wonders.stands(k));
    let geothermal = Geothermal {
        wonders: wonders.clone(),
        blocks: Blocks::new(resolver)?,
        hot_springs: standing("hot_springs"),
        sinter_terraces: standing("sinter_terraces"),
        volcanoes: standing("volcanoes").filter(|_| config.volcano_vents > 0.0),
        vents: config.volcano_vents,
        margin: layout::vent_margin(config.volcanoes.max_size),
    };
    if geothermal.hot_springs.is_none()
        && geothermal.sinter_terraces.is_none()
        && geothermal.volcanoes.is_none()
    {
        return Ok(None);
    }
    let mut kinds = blocks::kinds(resolver)?;
    geothermal.blocks.add_kinds(&mut kinds);
    Ok(Some(Box::new(Objects::new(
        vec![Box::new(geothermal)],
        kinds,
        model,
    ))))
}

#[cfg(test)]
mod tests;
