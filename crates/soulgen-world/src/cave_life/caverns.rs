//! The life of the plan's caverns, drawn as large objects across chunks
//! ([`soulgen_core::object`]):
//!
//! - **Giant mushroom caverns** (C17): red domes and brown flat caps 10–30 blocks high on the
//!   cavern's floor, as in the mushroom forests above, with a floor of mycelium, podzol and
//!   moss and small mushrooms.
//! - **Dripstone cathedrals** (C19): dripstone columns 3–7 blocks thick from floor to ceiling,
//!   waisted in the middle, and stalagmites and stalactites that do not meet, all of dripstone
//!   blocks with pointed dripstone at their tips, over a floor of dripstone patches with
//!   rimstone pools.
//! - **Lush gardens** (C18, [`super::gardens`]): under every light shaft of any cavern, where
//!   the ground above is neither dry nor frozen.
//!
//! Each cavern becomes one object per mushroom, column or spike, standing in a jittered grid
//! over the cavern (fixed in the world, so every chunk finds the same), and one for its floor.
//! An object's shape comes from its seed and the cavern's floor and ceiling ([`Sited`]); what a
//! drawing reads from the blocks (how far a column reaches down to the rock it stands on)
//! decides only that column.

use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::field::WorldModel;
use soulgen_core::object::{Extent, Ground, LargeObject, OBJECT_PARAMS, Object};
use soulgen_core::tree::{Canvas, Kinds, Layer, Spot};
use soulgen_noise::hash::{self, PRIME_X, PRIME_Z, lattice, mix64};
use soulgen_noise::{Lobes, gradient2, gradient3};

use super::gardens;
use crate::caves::{CavePlan, Sited};
use crate::flora::blocks::block;
use crate::flora::giants::GiantMushrooms;
use crate::flora::shape::{Rng, f, round};

/// Where the caverns come from: the cave plan, or a fixed list in tests.
pub(crate) trait Caverns: Send + Sync + fmt::Debug {
    /// Adds every cavern whose shape reaches the columns `area` to `out`.
    fn caverns(&self, model: &dyn WorldModel, area: [i32; 4], out: &mut Vec<Sited>);
}

impl Caverns for CavePlan {
    fn caverns(&self, model: &dyn WorldModel, area: [i32; 4], out: &mut Vec<Sited>) {
        self.caves_in(model, area, out);
    }
}

/// Blocks between the cells of the grids mushrooms and columns stand in.
const MUSHROOM_SPACING: i32 = 12;
const COLUMN_SPACING: i32 = 13;
const ROOT_SPACING: i32 = 9;
/// The heights of giant mushrooms, and the room they keep under the ceiling.
const MUSHROOM_HEIGHTS: (i32, i32) = (10, 30);
const HEADROOM: i32 = 3;
/// The radii of dripstone columns at their ends, in blocks.
const COLUMN_RADII: (f64, f64) = (1.5, 3.5);
/// How far a column's axis wanders sideways, in blocks, and how far its outline swings in, a
/// share of its radius.
const WANDER: f64 = 1.5;
const COLUMN_SWING: f64 = 0.3;
/// The farthest an object reaches from its anchor, in blocks: a mushroom's cap.
const MAX_REACH: i32 = 24;
/// How far a column or spike reaches up or down to the rock it hangs from or stands on.
const ANCHOR_REACH: i32 = 24;
/// Salts.
const CELL: u64 = 0xce11;
const FLOOR: u64 = 0xf1;
const GARDEN: u64 = 0x9a2d;

/// What one object is (its first parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Mushroom,
    /// A column from floor to ceiling.
    Column,
    /// A spike standing on the floor.
    Stalagmite,
    /// A spike hanging from the ceiling.
    Stalactite,
    /// The floor of a mushroom cavern.
    MushroomFloor,
    /// The floor of a dripstone cathedral.
    CathedralFloor,
    /// A lush garden under a light shaft (its variant: the opening's index).
    Garden,
    /// The floor and ceiling of a root cathedral.
    RootCathedral,
    /// A root of the world tree hanging into a root cathedral.
    Root,
}

impl Role {
    const ALL: [Self; 9] = [
        Self::Mushroom,
        Self::Column,
        Self::Stalagmite,
        Self::Stalactite,
        Self::MushroomFloor,
        Self::CathedralFloor,
        Self::Garden,
        Self::RootCathedral,
        Self::Root,
    ];
}

/// The parameters of an object.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Params {
    role: Role,
    /// Y of the floor's top block and of the ceiling's lowest block at the anchor.
    floor: i32,
    ceiling: i32,
    /// A mushroom's height or a spike's length, in blocks.
    height: i32,
    /// A mushroom's variant bits; a garden's opening.
    variant: usize,
    /// A column's or spike's radius at its thick end, in blocks.
    radius: f32,
}

impl Params {
    fn encode(self) -> [f32; OBJECT_PARAMS] {
        let role = Role::ALL.iter().position(|r| *r == self.role).unwrap_or(0);
        let mut out = [0.0; OBJECT_PARAMS];
        out[0] = small(role);
        out[1] = crate::as_f32(self.floor);
        out[2] = crate::as_f32(self.ceiling);
        out[3] = crate::as_f32(self.height);
        out[4] = small(self.variant);
        out[5] = self.radius;
        out
    }

    fn decode(p: &[f32; OBJECT_PARAMS]) -> Option<Self> {
        Some(Self {
            role: *Role::ALL.get(usize::try_from(int(p[0])).ok()?)?,
            floor: int(p[1]),
            ceiling: int(p[2]),
            height: int(p[3]),
            variant: usize::try_from(int(p[4])).ok()?,
            radius: p[5],
        })
    }
}

/// The blocks of the caverns' life beyond the giant mushrooms'.
#[derive(Debug)]
struct Blocks {
    dripstone: BlockId,
    water: BlockId,
    mycelium: BlockId,
    podzol: BlockId,
    moss: BlockId,
    moss_carpet: BlockId,
    /// Red and brown mushrooms.
    mushrooms: [BlockId; 2],
    /// Pointed dripstone hanging and standing: tip, frustum.
    tips: [[BlockId; 2]; 2],
}

impl Blocks {
    fn new(r: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| block(r, name, properties);
        let tip = |direction: &str| -> soulgen_core::Result<[BlockId; 2]> {
            let state = |thickness: &str| {
                b(
                    "pointed_dripstone",
                    &format!(
                        "thickness={thickness},vertical_direction={direction},waterlogged=false"
                    ),
                )
            };
            Ok([state("tip")?, state("frustum")?])
        };
        Ok(Self {
            dripstone: b("dripstone_block", "")?,
            water: b("water", "level=0")?,
            mycelium: b("mycelium", "snowy=false")?,
            podzol: b("podzol", "snowy=false")?,
            moss: b("moss_block", "")?,
            moss_carpet: b("moss_carpet", "")?,
            mushrooms: [b("red_mushroom", "")?, b("brown_mushroom", "")?],
            tips: [tip("down")?, tip("up")?],
        })
    }

    fn add_kinds(&self, kinds: &mut Kinds) {
        kinds.add(self.dripstone, Spot::Rock, 0);
        for block in self.tips.iter().flatten() {
            kinds.add(*block, Spot::Decor, 0);
        }
    }
}

/// The life of the caverns of mushroom caverns and dripstone cathedrals as one kind of large
/// object.
#[derive(Debug)]
pub(super) struct Life {
    caverns: Arc<dyn Caverns>,
    model: Arc<dyn WorldModel>,
    mushrooms: GiantMushrooms,
    blocks: Blocks,
    /// The blocks of lush gardens and root cathedrals, if any grow.
    lush: Option<gardens::Blocks>,
    /// Whether gardens grow under light shafts.
    gardens: bool,
    /// The cavern kinds dressed here.
    mushroom_caverns: Option<u16>,
    cathedrals: Option<u16>,
    root_cathedrals: Option<u16>,
}

thread_local! {
    static FOUND: RefCell<Vec<Sited>> = const { RefCell::new(Vec::new()) };
}

impl Life {
    pub(super) fn new(
        caverns: Arc<dyn Caverns>,
        model: Arc<dyn WorldModel>,
        resolver: &dyn Resolver,
        kinds: [Option<u16>; 3],
        gardens: bool,
    ) -> soulgen_core::Result<Self> {
        Ok(Self {
            caverns,
            model,
            mushrooms: GiantMushrooms::new(resolver)?,
            blocks: Blocks::new(resolver)?,
            lush: (gardens || kinds[2].is_some())
                .then(|| gardens::Blocks::new(resolver))
                .transpose()?,
            gardens,
            mushroom_caverns: kinds[0],
            cathedrals: kinds[1],
            root_cathedrals: kinds[2],
        })
    }

    /// The spots of the blocks it places beyond the trees' own.
    pub(super) fn add_kinds(&self, kinds: &mut Kinds) {
        self.mushrooms.add_kinds(kinds);
        self.blocks.add_kinds(kinds);
        if let Some(lush) = &self.lush {
            lush.add_kinds(kinds);
        }
    }

    /// Runs `f` with the caverns reaching `area` (this thread's buffer).
    fn with_caverns(&self, area: [i32; 4], f: impl FnOnce(&[Sited])) {
        let mut found = FOUND.with_borrow_mut(std::mem::take);
        found.clear();
        self.caverns.caverns(self.model.as_ref(), area, &mut found);
        f(&found);
        FOUND.with_borrow_mut(|b| *b = found);
    }
}

impl LargeObject for Life {
    fn name(&self) -> &'static str {
        "cavern_life"
    }

    fn objects(&self, area: [i32; 4], _: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
        let wide = [
            area[0] - MAX_REACH,
            area[1] - MAX_REACH,
            area[2] + MAX_REACH,
            area[3] + MAX_REACH,
        ];
        self.with_caverns(wide, |caverns| {
            for s in caverns {
                if self.gardens {
                    gardens_of(s, self.model.as_ref(), found);
                }
                let kind = Some(s.cavern.kind);
                if kind == self.mushroom_caverns {
                    floor_object(s, Role::MushroomFloor, found);
                    grid(s, wide, MUSHROOM_SPACING, &mut |x, z, h| {
                        mushroom(s, [x, z], h, found);
                    });
                } else if kind == self.cathedrals {
                    floor_object(s, Role::CathedralFloor, found);
                    grid(s, wide, COLUMN_SPACING, &mut |x, z, h| {
                        spikes(s, [x, z], h, found);
                    });
                } else if kind == self.root_cathedrals {
                    floor_object(s, Role::RootCathedral, found);
                    grid(s, wide, ROOT_SPACING, &mut |x, z, h| {
                        root(s, [x, z], h, found);
                    });
                }
            }
        });
    }

    fn draw(&self, object: &Object, _: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
        let Some(p) = Params::decode(&object.params) else {
            return;
        };
        match p.role {
            Role::Mushroom => {
                self.mushrooms
                    .draw(object, (p.variant, p.height, p.floor), canvas);
            }
            Role::Column | Role::Stalagmite | Role::Stalactite => {
                spike(&self.blocks, object, p, canvas);
            }
            Role::MushroomFloor | Role::CathedralFloor => {
                self.with_caverns(canvas.clip(), |caverns| {
                    if let Some(s) = caverns.iter().find(|s| s.cavern.seed == object.seed) {
                        self.floor(s, p.role, canvas);
                    }
                });
            }
            Role::RootCathedral => {
                let Some(blocks) = &self.lush else {
                    return;
                };
                self.with_caverns(canvas.clip(), |caverns| {
                    if let Some(s) = caverns.iter().find(|s| s.cavern.seed == object.seed) {
                        gardens::cathedral(blocks, s, object, canvas);
                    }
                });
            }
            Role::Root => {
                if let Some(blocks) = &self.lush {
                    let anchor = [
                        object.extent.min[0] + (object.extent.max[0] - object.extent.min[0]) / 2,
                        object.extent.min[2] + (object.extent.max[2] - object.extent.min[2]) / 2,
                    ];
                    gardens::root(
                        blocks,
                        anchor,
                        (p.floor, p.ceiling),
                        (p.height, f64::from(p.radius)),
                        object.seed,
                        canvas,
                    );
                }
            }
            Role::Garden => {
                let Some(blocks) = &self.lush else {
                    return;
                };
                self.with_caverns(canvas.clip(), |caverns| {
                    let seed = |s: &Sited| garden_seed(s, p.variant);
                    let Some(s) = caverns.iter().find(|s| seed(s) == object.seed) else {
                        return;
                    };
                    let mut openings = Vec::new();
                    s.shape.openings(&mut openings);
                    if let Some(opening) = openings.get(p.variant) {
                        gardens::draw(blocks, s, opening, object, canvas);
                    }
                });
            }
        }
    }
}

/// The seed of the garden under opening `index` of cavern `s`.
fn garden_seed(s: &Sited, index: usize) -> u64 {
    mix64(s.cavern.seed ^ GARDEN ^ (index as u64))
}

/// The gardens under the light shafts of cavern `s` where they grow.
fn gardens_of(s: &Sited, model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
    let mut openings = Vec::new();
    s.shape.openings(&mut openings);
    let [_, y0, _, _, y1, _] = s.shape.bounds();
    for (index, o) in openings.iter().enumerate() {
        let Some((floor, ceiling)) = span(s, o.x, o.z) else {
            continue;
        };
        if !gardens::grows(model, o, floor) {
            continue;
        }
        let reach = round(gardens::radius(o).ceil()) + gardens::TREE_REACH;
        found(Object {
            extent: Extent {
                min: [o.x - reach, y0, o.z - reach],
                max: [o.x + reach, y1, o.z + reach],
            },
            seed: garden_seed(s, index),
            params: Params {
                role: Role::Garden,
                floor,
                ceiling,
                height: 0,
                variant: index,
                radius: 0.0,
            }
            .encode(),
        });
    }
}

/// The floor object of cavern `s`: its extent is the cavern's box.
fn floor_object(s: &Sited, role: Role, found: &mut dyn FnMut(Object)) {
    let [x0, y0, z0, x1, y1, z1] = s.shape.bounds();
    found(Object {
        extent: Extent {
            min: [x0, y0, z0],
            max: [x1, y1, z1],
        },
        seed: s.cavern.seed,
        params: Params {
            role,
            floor: y0,
            ceiling: y1,
            height: 0,
            variant: 0,
            radius: 0.0,
        }
        .encode(),
    });
}

/// Calls `found` with the anchor and hash of each cell of a jittered grid of `spacing` blocks
/// over cavern `s` whose anchor lies within `area` and in the cavern's air.
fn grid(s: &Sited, area: [i32; 4], spacing: i32, found: &mut dyn FnMut(i32, i32, u64)) {
    let [bx0, _, bz0, bx1, _, bz1] = s.shape.bounds();
    let cell = |v: i32| v.div_euclid(spacing);
    let (x0, z0) = (area[0].max(bx0), area[1].max(bz0));
    let (x1, z1) = (area[2].min(bx1), area[3].min(bz1));
    for cz in cell(z0)..=cell(z1) {
        for cx in cell(x0)..=cell(x1) {
            let h = mix64(s.cavern.seed ^ CELL ^ lattice(cx, PRIME_X) ^ lattice(cz, PRIME_Z));
            let jitter = |h: u64| i32::try_from(h % u64::from(spacing.unsigned_abs())).unwrap_or(0);
            let x = cx * spacing + jitter(h);
            let z = cz * spacing + jitter(h >> 16);
            if (x0..=x1).contains(&x) && (z0..=z1).contains(&z) {
                found(x, z, mix64(h));
            }
        }
    }
}

/// The floor's top block and the ceiling's lowest block of cavern `s` at `(x, z)`, if it has
/// air there.
pub(super) fn span(s: &Sited, x: i32, z: i32) -> Option<(i32, i32)> {
    let (floor, ceiling) = s.shape.span(f64::from(x), f64::from(z))?;
    let floor = block_y(floor.ceil()) - 1;
    let ceiling = block_y(ceiling.floor());
    (ceiling > floor + 1).then_some((floor, ceiling))
}

/// A giant mushroom of cavern `s` at `(x, z)` from hash `h`, if it has room there.
fn mushroom(s: &Sited, [x, z]: [i32; 2], h: u64, found: &mut dyn FnMut(Object)) {
    let mut rng = Rng::new(h);
    if !rng.chance(0.85) {
        return;
    }
    let Some((floor, ceiling)) = span(s, x, z) else {
        return;
    };
    let room = ceiling - floor - 1 - HEADROOM;
    if room < MUSHROOM_HEIGHTS.0 {
        return;
    }
    let height = rng.int(MUSHROOM_HEIGHTS.0, room.min(MUSHROOM_HEIGHTS.1));
    let mut variant = 0;
    if rng.chance(0.4) {
        variant |= GiantMushrooms::BROWN;
    }
    if rng.chance(0.25) {
        variant |= GiantMushrooms::MULTI;
    }
    let reach = GiantMushrooms::reach(height, variant);
    found(Object {
        extent: Extent {
            min: [x - reach, floor - 8, z - reach],
            max: [x + reach, floor + height + 4, z + reach],
        },
        seed: rng.next(),
        params: Params {
            role: Role::Mushroom,
            floor,
            ceiling,
            height,
            variant,
            radius: 0.0,
        }
        .encode(),
    });
}

/// A root of the world tree hanging into root cathedral `s` at `(x, z)` from hash `h`, if it
/// has room there: thicker and longer towards the middle, some reaching the floor.
fn root(s: &Sited, [x, z]: [i32; 2], h: u64, found: &mut dyn FnMut(Object)) {
    let mut rng = Rng::new(h);
    let Some((floor, ceiling)) = span(s, x, z) else {
        return;
    };
    let room = ceiling - floor - 1;
    let out = f(x - s.cavern.x).hypot(f(z - s.cavern.z)) / f(s.cavern.radius.max(1));
    if room < 8 || out > 0.9 || !rng.chance(0.75 - 0.4 * out) {
        return;
    }
    let length = if rng.chance(0.45 - 0.3 * out) {
        room
    } else {
        round(f(room) * rng.range(0.25, 0.7)).max(4)
    };
    let radius = rng.range(0.8, 1.6) + (1.0 - out);
    let reach = round((radius + 2.5).ceil()) + 2;
    found(Object {
        extent: Extent {
            min: [x - reach, floor - ANCHOR_REACH, z - reach],
            max: [x + reach, ceiling + ANCHOR_REACH, z + reach],
        },
        seed: rng.next(),
        params: Params {
            role: Role::Root,
            floor,
            ceiling,
            height: length,
            variant: 0,
            radius: crate::to_f32(radius),
        }
        .encode(),
    });
}

/// The column, or the stalagmite and stalactite, of cavern `s` at `(x, z)` from hash `h`.
fn spikes(s: &Sited, [x, z]: [i32; 2], h: u64, found: &mut dyn FnMut(Object)) {
    let mut rng = Rng::new(h);
    if !rng.chance(0.7) {
        return;
    }
    let Some((floor, ceiling)) = span(s, x, z) else {
        return;
    };
    let room = ceiling - floor - 1;
    if room < 6 {
        return;
    }
    let radius = rng.range(COLUMN_RADII.0, COLUMN_RADII.1);
    let reach = round((radius + WANDER).ceil()) + 1;
    let mut add = |role: Role, height: i32, seed: u64| {
        found(Object {
            extent: Extent {
                min: [x - reach, floor - ANCHOR_REACH, z - reach],
                max: [x + reach, ceiling + ANCHOR_REACH, z + reach],
            },
            seed,
            params: Params {
                role,
                floor,
                ceiling,
                height,
                variant: 0,
                radius: crate::to_f32(radius),
            }
            .encode(),
        });
    };
    if room <= 45 && rng.chance(0.55) {
        add(Role::Column, room, rng.next());
        return;
    }
    if rng.chance(0.75) {
        let height = round(f(room) * rng.range(0.2, 0.5)).max(3);
        add(Role::Stalagmite, height, rng.next());
    }
    if rng.chance(0.75) {
        let height = round(f(room) * rng.range(0.15, 0.4)).max(3);
        add(Role::Stalactite, height, rng.next());
    }
}

/// The radius of a dripstone column of radius `r` at its ends at `t` (0 at the floor, 1 at the
/// ceiling): thick where it meets the rock, waisted in the middle.
pub(super) fn column_radius(r: f64, t: f64) -> f64 {
    let u = 2.0 * t - 1.0;
    r * (0.5 + 0.5 * u * u)
}

/// The radius of a spike of radius `r` at its base at `t` (0 at the base, 1 at the tip).
pub(super) fn spike_radius(r: f64, t: f64) -> f64 {
    r * (1.0 - t).max(0.0).powf(0.85)
}

/// The Y range a spike's blocks take before reaching for the rock, and its radius at `y`.
fn profile(p: &Params, y: i32) -> Option<f64> {
    let r = f64::from(p.radius);
    let h = f(p.height.max(1));
    match p.role {
        Role::Column => {
            let t = f(y - p.floor) / f(p.ceiling - p.floor);
            (0.0..=1.0).contains(&t).then(|| column_radius(r, t))
        }
        Role::Stalagmite => {
            let t = f(y - p.floor - 1) / h;
            (0.0..1.0).contains(&t).then(|| spike_radius(r, t))
        }
        Role::Stalactite => {
            let t = f(p.ceiling - 1 - y) / h;
            (0.0..1.0).contains(&t).then(|| spike_radius(r, t))
        }
        _ => None,
    }
}

/// Draws a column, stalagmite or stalactite of dripstone blocks: a wandering axis, a ragged
/// outline, each block column reaching on to the rock it stands on or hangs from, pointed
/// dripstone at a spike's tip.
fn spike(b: &Blocks, o: &Object, p: Params, c: &mut Canvas<'_, '_>) {
    let Some([x0, z0, x1, z1]) = o.extent.within(c.clip()) else {
        return;
    };
    let (ax, az) = (
        o.extent.min[0] + (o.extent.max[0] - o.extent.min[0]) / 2,
        o.extent.min[2] + (o.extent.max[2] - o.extent.min[2]) / 2,
    );
    let lobes = Lobes::new(o.seed, 2, 5);
    let axis = |y: i32| {
        let s = f(y) / 14.0;
        [
            f(ax) + WANDER * gradient2(o.seed ^ 0xa1, s, 0.5),
            f(az) + WANDER * gradient2(o.seed ^ 0xa2, s, 0.5),
        ]
    };
    let (low, high) = (p.floor + 1, p.ceiling - 1);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let mut drawn: Option<(i32, i32)> = None;
            for y in low..=high {
                let Some(r) = profile(&p, y) else {
                    continue;
                };
                let [cx, cz] = axis(y);
                let (dx, dz) = (f(x) - cx, f(z) - cz);
                let swing = 1.0 - COLUMN_SWING * (0.5 + 0.5 * lobes.towards(dx, dz));
                let bump = 1.0 + 0.15 * gradient3(o.seed, f(x) / 3.0, f(y) / 4.0, f(z) / 3.0);
                if dx.hypot(dz) <= r * swing * bump + 0.35 {
                    c.place(x, y, z, b.dripstone, Layer::Rock);
                    drawn = Some(drawn.map_or((y, y), |(lo, _)| (lo, y)));
                }
            }
            let Some((lo, hi)) = drawn else {
                continue;
            };
            if p.role != Role::Stalactite {
                reach(c, b.dripstone, [x, lo, z], -1);
            }
            if p.role != Role::Stalagmite {
                reach(c, b.dripstone, [x, hi, z], 1);
            }
        }
    }
    tip(b, o, p, axis, c);
}

/// Continues the block column from `(x, y, z)` in direction `dy` through open blocks until it
/// meets rock, at most [`ANCHOR_REACH`] blocks.
fn reach(c: &mut Canvas<'_, '_>, block: BlockId, [x, y, z]: [i32; 3], dy: i32) {
    for d in 1..=ANCHOR_REACH {
        let at = y + d * dy;
        if !c.spot(x, at, z).is_open() {
            return;
        }
        c.place(x, at, z, block, Layer::Rock);
    }
}

/// Pointed dripstone at the tip of a stalagmite or stalactite, under or over its axis.
fn tip(b: &Blocks, o: &Object, p: Params, axis: impl Fn(i32) -> [f64; 2], c: &mut Canvas<'_, '_>) {
    let (end, step, tips) = match p.role {
        Role::Stalagmite => (p.floor + p.height, 1, b.tips[1]),
        Role::Stalactite => (p.ceiling - p.height, -1, b.tips[0]),
        _ => return,
    };
    let [x, z] = axis(end).map(round);
    // The tip's block column: the last dripstone block towards the tip, then the points.
    let mut y = end;
    for _ in 0..4 {
        if c.spot(x, y, z) != Spot::Rock || c.get(x, y, z) != Some(b.dripstone) {
            y -= step;
            continue;
        }
        break;
    }
    if c.get(x, y, z) != Some(b.dripstone) {
        return;
    }
    let long = hash::unit(mix64(o.seed ^ 0x71)) < 0.5;
    if long && c.place(x, y + step, z, tips[1], Layer::Decor) {
        c.place(x, y + 2 * step, z, tips[0], Layer::Decor);
    } else {
        c.place(x, y + step, z, tips[0], Layer::Decor);
    }
}

impl Life {
    /// The floor of cavern `s` in the canvas' columns: mycelium, podzol and moss with small
    /// mushrooms in a mushroom cavern, dripstone patches with rimstone pools in a cathedral.
    fn floor(&self, s: &Sited, role: Role, c: &mut Canvas<'_, '_>) {
        let [x0, z0, x1, z1] = c.clip();
        let b = &self.blocks;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let Some((floor, ceiling)) = span(s, x, z) else {
                    continue;
                };
                let Some((y, spot)) = c.ground(x, z, ceiling - 1, floor - 6) else {
                    continue;
                };
                if !matches!(spot, Spot::Rock | Spot::Soil) || c.spot(x, y + 1, z) != Spot::Air {
                    continue;
                }
                let n = gradient3(s.cavern.seed ^ FLOOR, f(x) / 9.0, f(y) / 5.0, f(z) / 9.0);
                let roll = hash::unit(mix64(
                    s.cavern.seed ^ lattice(x, PRIME_X) ^ lattice(z, PRIME_Z) ^ FLOOR,
                ));
                if role == Role::MushroomFloor {
                    let ground = match n {
                        n if n > 0.25 => b.podzol,
                        n if n < -0.3 => b.moss,
                        _ => b.mycelium,
                    };
                    c.place(x, y, z, ground, Layer::Root);
                    if roll < 0.08 {
                        let small = b.mushrooms[usize::from(roll < 0.035)];
                        c.place(x, y + 1, z, small, Layer::Decor);
                    } else if ground == b.moss && roll > 0.6 {
                        c.place(x, y + 1, z, b.moss_carpet, Layer::Decor);
                    }
                } else if n > -0.1 {
                    c.place(x, y, z, b.dripstone, Layer::Root);
                    if n > 0.3 && roll < 0.5 && pool_closed(c, [x, y, z]) {
                        c.place(x, y, z, b.water, Layer::Fill);
                    }
                }
            }
        }
    }
}

/// Whether a pool at `(x, y, z)` would be closed: solid ground below and on every side (rock,
/// or water of a pool beside), all within the canvas.
fn pool_closed(c: &Canvas<'_, '_>, [x, y, z]: [i32; 3]) -> bool {
    let closed = |s: Spot| matches!(s, Spot::Rock | Spot::Soil | Spot::Mud | Spot::Water);
    let firm = |s: Spot| matches!(s, Spot::Rock | Spot::Soil | Spot::Mud);
    firm(c.spot(x, y - 1, z))
        && [[0, -1], [1, 0], [0, 1], [-1, 0]]
            .iter()
            .all(|[dx, dz]| closed(c.spot(x + dx, y, z + dz)) && c.get(x + dx, y, z + dz).is_some())
}

/// A whole block Y from a fractional one.
#[expect(clippy::cast_possible_truncation, reason = "a block height")]
fn block_y(v: f32) -> i32 {
    v as i32
}

/// A whole-numbered parameter back as an integer.
#[expect(clippy::cast_possible_truncation, reason = "parameters hold heights")]
fn int(v: f32) -> i32 {
    v.round() as i32
}

/// A small index as a parameter.
fn small(v: usize) -> f32 {
    f32::from(u16::try_from(v).unwrap_or(0))
}
