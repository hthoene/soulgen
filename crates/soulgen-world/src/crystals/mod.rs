//! Crystals and glow: the crystal fields, glowing lakes and dripstone grottos of the wonders
//! (`docs/design/fantasy-nature.md`, F1, F4, F11, F16 and D6), drawn as large objects across
//! chunks ([`soulgen_core::object`]).
//!
//! - **Crystal fields** (`crystal_fields`): a hollow in hills and mountains floored with
//!   calcite, tuff and smooth basalt, amethyst spires 3–16 blocks high crowned by clusters, buds
//!   on the floor, one or two geodes cut open at the surface (smooth basalt, calcite and
//!   amethyst shells) and, where the ground rises beside the hollow, a crystal grotto in the
//!   hillside, lined with amethyst and calcite, glow lichen on its ceiling.
//! - **Glowing lakes** (`glowing_lakes`): sea pickles and glow lichen on the bed of a lake,
//!   shroomlight set into its banks at the waterline and moss on its shore, so the lake glows at
//!   night.
//! - **Dripstone grottos** (`dripstone_grottos`): a grotto dug into a slope and opening at its
//!   foot, lined with dripstone, with stalactites, stalagmites and a little glow lichen.
//!
//! No ore and no budding amethyst: amethyst blocks and clusters give shards only and never
//! regrow (plan, section 6). They dig only above the water the model has at a column, so no
//! water runs into a hollow, geode or grotto; on a lake they only set waterlogged blocks into
//! its water.
//!
//! Where they stand is the wonders' business ([`Wonders`]); each wonder becomes a few objects
//! (a floor, each spire, geode and grotto, a lake), so a chunk draws only the parts reaching
//! into it. Everything of an object comes from its seed and the model's ground at its anchors;
//! what a drawing reads from the blocks (where a column's ground is) decides only that column.

mod field;
mod grotto;
mod lake;

use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::hook::Hook;
use soulgen_core::object::{Extent, Ground, LargeObject, OBJECT_PARAMS, Object, Objects};
use soulgen_core::tree::{Canvas, Kinds, Spot};
use soulgen_noise::hash::{self, PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};

use crate::flora::blocks;
use crate::wonders::Wonders;

/// The fields an anchor needs: its ground and water.
const ANCHOR_FIELDS: FieldSet = FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River]);

/// What one object is (its first parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The hollow and floor of a crystal field.
    Floor,
    /// One amethyst spire.
    Spire,
    /// One geode cut open.
    Geode,
    /// A grotto lined with amethyst and calcite.
    CrystalGrotto,
    /// A grotto lined with dripstone.
    DripstoneGrotto,
    /// The glowing part of a lake.
    Lake,
}

impl Role {
    const ALL: [Self; 6] = [
        Self::Floor,
        Self::Spire,
        Self::Geode,
        Self::CrystalGrotto,
        Self::DripstoneGrotto,
        Self::Lake,
    ];

    /// The object's parameters: its role first, then `values`.
    fn params(self, values: &[f32]) -> [f32; OBJECT_PARAMS] {
        let mut out = [0.0; OBJECT_PARAMS];
        let index = Self::ALL.iter().position(|r| *r == self).unwrap_or(0);
        out[0] = f32::from(u8::try_from(index).unwrap_or(0));
        for (o, v) in out.iter_mut().skip(1).zip(values) {
            *o = *v;
        }
        out
    }

    /// The role of an object's parameters.
    fn of(params: &[f32; OBJECT_PARAMS]) -> Option<Self> {
        Self::ALL
            .get(usize::try_from(int(params[0])).ok()?)
            .copied()
    }
}

/// A whole-numbered parameter or field value back as an integer.
#[expect(
    clippy::cast_possible_truncation,
    reason = "parameters hold block heights and small sizes"
)]
fn int(v: f32) -> i32 {
    v.round() as i32
}

/// A block count or coordinate offset as a parameter.
fn param(v: i32) -> f32 {
    crate::as_f32(v)
}

/// A small fractional parameter (an angle, a lean).
#[expect(
    clippy::cast_possible_truncation,
    reason = "small values, f32 is enough"
)]
fn param_f(v: f64) -> f32 {
    v as f32
}

/// The top ground block of a sampled column.
#[expect(clippy::cast_possible_truncation, reason = "a block height")]
fn top(column: &ColumnSample) -> i32 {
    column.height.floor() as i32
}

/// Whether a sampled column is dry land out of rivers.
fn dry(column: &ColumnSample) -> bool {
    column.water_level <= column.height - 1.0 && column.river <= 0.0
}

/// The object `(x, z)` centres on: the middle of its extent, which is always square around it.
fn centre(o: &Object) -> (i32, i32) {
    let e = o.extent;
    (
        e.min[0] + (e.max[0] - e.min[0]) / 2,
        e.min[2] + (e.max[2] - e.min[2]) / 2,
    )
}

/// The extent of an object around `(x, z)`: `reach` blocks to each side, from `low` to `high`.
fn extent((x, z): (i32, i32), reach: i32, (low, high): (i32, i32)) -> Extent {
    Extent {
        min: [x - reach, low, z - reach],
        max: [x + reach, high, z + reach],
    }
}

/// A value in `[0, 1)` for the block position, under `seed`: for choices that must not depend
/// on the order of drawing.
fn chance(seed: u64, x: i32, y: i32, z: i32) -> f64 {
    hash::unit(mix64(
        seed ^ lattice(x, PRIME_X) ^ lattice(y, PRIME_Y) ^ lattice(z, PRIME_Z),
    ))
}

/// Whether the model's water at a column lies below `floor`, the lowest block dug there: no
/// water runs into what is dug.
fn above_water(ground: &Ground<'_>, x: i32, z: i32, floor: i32) -> bool {
    ground
        .water_level(x, z)
        .is_some_and(|w| w < crate::as_f32(floor) - 1.0)
}

/// The six directions in the order of [`Blocks::crystals`]: up, down, north, south, east, west.
const FACES: [[i32; 3]; 6] = [
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [1, 0, 0],
    [-1, 0, 0],
];
/// The names of [`FACES`].
const FACE_NAMES: [&str; 6] = ["up", "down", "north", "south", "east", "west"];
/// Index of up and down in [`FACES`].
const UP: usize = 0;
const DOWN: usize = 1;

/// The blocks of crystals and glow, resolved once per world.
#[derive(Debug)]
struct Blocks {
    air: BlockId,
    /// Still water, the only water a lake's decorations replace.
    water: BlockId,
    amethyst: BlockId,
    calcite: BlockId,
    tuff: BlockId,
    smooth_basalt: BlockId,
    dripstone: BlockId,
    moss: BlockId,
    moss_carpet: BlockId,
    shroomlight: BlockId,
    /// Small, medium and large amethyst buds and amethyst clusters, by the face they point to
    /// ([`FACES`]).
    crystals: [[BlockId; 6]; 4],
    /// Pointed dripstone pointing down and up, by thickness from the tip: tip, frustum, middle,
    /// base.
    drips: [[BlockId; 4]; 2],
    /// Glow lichen on a ceiling and on a floor.
    lichen: [BlockId; 2],
    /// Glow lichen on the bed of a lake.
    lichen_wet: BlockId,
    /// Sea pickles in water, by count less one.
    pickles: [BlockId; 4],
}

impl Blocks {
    fn new(r: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| blocks::block(r, name, properties);
        let crystal = |name: &str| -> soulgen_core::Result<[BlockId; 6]> {
            let mut out = [BlockId(0); 6];
            for (o, face) in out.iter_mut().zip(FACE_NAMES) {
                *o = b(name, &format!("facing={face},waterlogged=false"))?;
            }
            Ok(out)
        };
        let drip = |direction: &str| -> soulgen_core::Result<[BlockId; 4]> {
            let mut out = [BlockId(0); 4];
            for (o, thickness) in out.iter_mut().zip(["tip", "frustum", "middle", "base"]) {
                *o = b(
                    "pointed_dripstone",
                    &format!(
                        "thickness={thickness},vertical_direction={direction},waterlogged=false"
                    ),
                )?;
            }
            Ok(out)
        };
        let lichen = |face: &str, waterlogged: bool| {
            let side = |s: &str| if s == face { "true" } else { "false" };
            b(
                "glow_lichen",
                &format!(
                    "down={},east=false,north=false,south=false,up={},waterlogged={waterlogged},\
                     west=false",
                    side("down"),
                    side("up")
                ),
            )
        };
        let mut pickles = [BlockId(0); 4];
        for (n, p) in pickles.iter_mut().enumerate() {
            *p = b("sea_pickle", &format!("pickles={},waterlogged=true", n + 1))?;
        }
        Ok(Self {
            air: b("air", "")?,
            water: b("water", "level=0")?,
            amethyst: b("amethyst_block", "")?,
            calcite: b("calcite", "")?,
            tuff: b("tuff", "")?,
            smooth_basalt: b("smooth_basalt", "")?,
            dripstone: b("dripstone_block", "")?,
            moss: b("moss_block", "")?,
            moss_carpet: b("moss_carpet", "")?,
            shroomlight: b("shroomlight", "")?,
            crystals: [
                crystal("small_amethyst_bud")?,
                crystal("medium_amethyst_bud")?,
                crystal("large_amethyst_bud")?,
                crystal("amethyst_cluster")?,
            ],
            drips: [drip("down")?, drip("up")?],
            lichen: [lichen("up", false)?, lichen("down", false)?],
            lichen_wet: lichen("down", true)?,
            pickles,
        })
    }

    /// The spots of the blocks placed here beyond the trees' and rocks' own: the minerals are
    /// rock, the crystals, drips, lichen and pickles decorations.
    fn add_kinds(&self, kinds: &mut Kinds) {
        for rock in [
            self.amethyst,
            self.smooth_basalt,
            self.dripstone,
            self.shroomlight,
        ] {
            kinds.add(rock, Spot::Rock, 0);
        }
        let decor = self
            .crystals
            .iter()
            .flatten()
            .chain(self.drips.iter().flatten())
            .chain(&self.lichen)
            .chain(&self.pickles)
            .chain([&self.lichen_wet]);
        for block in decor {
            kinds.add(*block, Spot::Decor, 0);
        }
    }

    /// A bud or cluster pointing to `face`, its size from `u` in `[0, 1)`: mostly buds.
    fn crystal(&self, u: f64, face: usize) -> Option<BlockId> {
        let size = match u {
            u if u < 0.35 => 0,
            u if u < 0.6 => 1,
            u if u < 0.8 => 2,
            _ => 3,
        };
        self.crystals.get(size)?.get(face).copied()
    }
}

/// The crystals and glow of a world as one kind of large object.
#[derive(Debug)]
struct Crystals {
    wonders: Arc<Wonders>,
    blocks: Blocks,
    /// The wonder kinds drawn here.
    crystal_fields: Option<u16>,
    glowing_lakes: Option<u16>,
    dripstone_grottos: Option<u16>,
}

impl LargeObject for Crystals {
    fn name(&self) -> &'static str {
        "crystals"
    }

    fn objects(&self, area: [i32; 4], model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
        let mut near = Vec::new();
        self.wonders.around(area, &mut near);
        for w in &near {
            let kind = Some(w.kind);
            if kind == self.crystal_fields {
                field::objects(w, area, model, found);
            } else if kind == self.glowing_lakes {
                lake::objects(w, found);
            } else if kind == self.dripstone_grottos {
                grotto::objects(w, model, found);
            }
        }
    }

    fn draw(&self, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
        draw(&self.blocks, object, ground, canvas);
    }
}

/// Draws `object` with `blocks`.
fn draw(blocks: &Blocks, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
    match Role::of(&object.params) {
        Some(Role::Floor) => field::floor(blocks, object, ground, canvas),
        Some(Role::Spire) => field::spire(blocks, object, canvas),
        Some(Role::Geode) => field::geode(blocks, object, ground, canvas),
        Some(Role::CrystalGrotto) => grotto::draw(blocks, object, false, (ground, canvas)),
        Some(Role::DripstoneGrotto) => grotto::draw(blocks, object, true, (ground, canvas)),
        Some(Role::Lake) => lake::draw(blocks, object, ground, canvas),
        None => {}
    }
}

/// The populate hook drawing the crystal fields, glowing lakes and dripstone grottos of
/// `wonders` on the ground of `model`; `None` when none of them can stand.
pub(crate) fn build(
    wonders: Option<&Arc<Wonders>>,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
) -> soulgen_core::Result<Option<Box<dyn Hook>>> {
    let Some(wonders) = wonders else {
        return Ok(None);
    };
    let standing = |name: &str| Wonders::kind_index(name).filter(|&k| wonders.stands(k));
    let crystals = Crystals {
        wonders: wonders.clone(),
        blocks: Blocks::new(resolver)?,
        crystal_fields: standing("crystal_fields"),
        glowing_lakes: standing("glowing_lakes"),
        dripstone_grottos: standing("dripstone_grottos"),
    };
    if crystals.crystal_fields.is_none()
        && crystals.glowing_lakes.is_none()
        && crystals.dripstone_grottos.is_none()
    {
        return Ok(None);
    }
    let mut kinds = crate::nature::kinds(resolver)?;
    crystals.blocks.add_kinds(&mut kinds);
    Ok(Some(Box::new(Objects::new(
        vec![Box::new(crystals)],
        kinds,
        model,
    ))))
}

#[cfg(test)]
mod tests;
