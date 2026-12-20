//! Giants: the wonders made of trees and mushrooms (`docs/design/fantasy-nature.md`, F2, F3
//! and F9), drawn as large objects across chunks ([`soulgen_core::object`]).
//!
//! - **Giant trees** (`giant_trees`): one tree of 30–60 blocks on a trunk 5–9 blocks wide,
//!   standing on arching roots over a small cave dug under its trunk. The species follows the
//!   climate of its place (oak, birch, spruce, jungle, acacia, dark oak, pale oak, cherry); in
//!   mangrove climates it is a **mangrove cathedral**, its crown high on a hall of arching
//!   roots.
//! - **The world tree** (`world_tree`, legendary): an oak of 80 blocks and more, with a root
//!   hall, blossoming leaves and glow berries hanging from its crown.
//! - **Giant mushroom forests** (`mushroom_forests`): red domes and brown flat caps 15–40
//!   blocks high, some with side caps, shroomlight gills under the caps, on mycelium, podzol
//!   and moss.
//!
//! Where they stand is the wonders' business ([`Wonders`]); each wonder becomes one object per
//! tree or mushroom, so a chunk draws only the giants reaching into it. Everything of an object
//! comes from its seed and the model's ground (at its anchor, and along its roots, which creep
//! over the ground as the terrain has it); what a drawing reads from the blocks (how far a
//! root or stem reaches down to the ground) decides only the column it was read in, so the
//! parts drawn by different chunks meet.

mod mushroom;
mod tree;

use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::field::{Field, FieldSet, WorldModel};
use soulgen_core::hook::Hook;
use soulgen_core::object::{Extent, Ground, LargeObject, OBJECT_PARAMS, Object, Objects};
use soulgen_core::tree::{Canvas, Spot};
use soulgen_noise::hash::{self, PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};

use super::blocks::{self, Decor, Wood};
use crate::wonders::Wonders;

/// The fields an anchor needs: its ground and water and the climate that picks the species.
const ANCHOR_FIELDS: FieldSet = FieldSet::of(&[
    Field::Height,
    Field::WaterLevel,
    Field::River,
    Field::Temperature,
    Field::Humidity,
    Field::Erosion,
    Field::Ridges,
]);

/// What one object is (its first parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A giant tree or the world tree.
    Tree,
    /// One giant mushroom.
    Mushroom,
    /// The floor of a mushroom forest.
    Floor,
}

/// The parameters of an object: what it is, its variant, height and anchor.
#[derive(Debug, Clone, Copy)]
struct Params {
    role: Role,
    /// The species or mushroom kind, by index.
    variant: usize,
    /// Its height in blocks.
    height: i32,
    /// Y of the ground at its anchor (the top ground block).
    ground: i32,
}

impl Params {
    fn encode(self) -> [f32; OBJECT_PARAMS] {
        let role = match self.role {
            Role::Tree => 0.0,
            Role::Mushroom => 1.0,
            Role::Floor => 2.0,
        };
        let mut out = [0.0; OBJECT_PARAMS];
        out[0] = role;
        out[1] = small(self.variant);
        out[2] = crate::as_f32(self.height);
        out[3] = crate::as_f32(self.ground);
        out
    }

    fn decode(p: &[f32; OBJECT_PARAMS]) -> Self {
        Self {
            role: match int(p[0]) {
                0 => Role::Tree,
                1 => Role::Mushroom,
                _ => Role::Floor,
            },
            variant: usize::try_from(int(p[1])).unwrap_or(0),
            height: int(p[2]),
            ground: int(p[3]),
        }
    }
}

/// A small index as a parameter.
fn small(v: usize) -> f32 {
    f32::from(u16::try_from(v).unwrap_or(0))
}

/// A whole-numbered parameter back as an integer.
#[expect(
    clippy::cast_possible_truncation,
    reason = "parameters hold block heights and small indices"
)]
fn int(v: f32) -> i32 {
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

/// The extent of an object around `(x, z)`: `reach` blocks to each side, from `low` to `high`.
fn extent((x, z): (i32, i32), reach: i32, (low, high): (i32, i32)) -> Extent {
    Extent {
        min: [x - reach, low, z - reach],
        max: [x + reach, high, z + reach],
    }
}

/// A hash of a block position under `seed`, for choices that must not depend on the order of
/// drawing.
fn at3(seed: u64, x: i32, y: i32, z: i32) -> u64 {
    mix64(seed ^ lattice(x, PRIME_X) ^ lattice(y, PRIME_Y) ^ lattice(z, PRIME_Z))
}

/// A value in `[0, 1)` for the block position, under `seed`.
fn chance(seed: u64, x: i32, y: i32, z: i32) -> f64 {
    hash::unit(at3(seed, x, y, z))
}

/// The blocks giants are made of, resolved once per world.
#[derive(Debug)]
struct Blocks {
    /// The wood of each species, in the order of [`tree::Species::ALL`].
    woods: Vec<Wood>,
    /// Blossoming azalea leaves among the world tree's.
    blossom: Wood,
    decor: Decor,
    air: BlockId,
    rooted_dirt: BlockId,
    podzol: BlockId,
    coarse_dirt: BlockId,
    moss: BlockId,
    pale_moss: BlockId,
    mycelium: BlockId,
    /// Mangrove roots: dry and waterlogged.
    roots: [BlockId; 2],
    muddy_roots: BlockId,
    stem: BlockId,
    /// Red and brown mushroom blocks.
    caps: [BlockId; 2],
    shroomlight: BlockId,
    /// Glow berry vines: the strand and its tip, each without and with berries.
    glow: [[BlockId; 2]; 2],
}

impl Blocks {
    fn new(r: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| blocks::block(r, name, properties);
        let woods = tree::Species::ALL
            .iter()
            .map(|s| {
                let (log, leaves) = s.wood();
                Wood::new(r, log, leaves)
            })
            .collect::<soulgen_core::Result<Vec<_>>>()?;
        Ok(Self {
            woods,
            blossom: Wood::new(r, "oak", "flowering_azalea")?,
            decor: Decor::new(r)?,
            air: b("air", "")?,
            rooted_dirt: b("rooted_dirt", "")?,
            podzol: b("podzol", "snowy=false")?,
            coarse_dirt: b("coarse_dirt", "")?,
            moss: b("moss_block", "")?,
            pale_moss: b("pale_moss_block", "")?,
            mycelium: b("mycelium", "snowy=false")?,
            roots: [
                b("mangrove_roots", "waterlogged=false")?,
                b("mangrove_roots", "waterlogged=true")?,
            ],
            muddy_roots: b("muddy_mangrove_roots", "axis=y")?,
            stem: b("mushroom_stem", "")?,
            caps: [b("red_mushroom_block", "")?, b("brown_mushroom_block", "")?],
            shroomlight: b("shroomlight", "")?,
            glow: [
                [
                    b("cave_vines_plant", "berries=false")?,
                    b("cave_vines_plant", "berries=true")?,
                ],
                [
                    b("cave_vines", "age=25,berries=false")?,
                    b("cave_vines", "age=25,berries=true")?,
                ],
            ],
        })
    }

    /// The spots of the blocks giants place beyond the trees' own.
    fn add_kinds(&self, kinds: &mut soulgen_core::tree::Kinds) {
        for block in self.glow.iter().flatten() {
            kinds.add(*block, Spot::Decor, 0);
        }
        kinds.add(self.shroomlight, Spot::Log, 0);
    }
}

/// The giants of a world as one kind of large object.
#[derive(Debug)]
struct Giants {
    wonders: Arc<Wonders>,
    blocks: Blocks,
    /// The ground roots follow.
    model: Arc<dyn WorldModel>,
    /// The wonder kinds drawn here: giant trees, the world tree and mushroom forests.
    giant_trees: Option<u16>,
    world_tree: Option<u16>,
    mushroom_forests: Option<u16>,
}

impl LargeObject for Giants {
    fn name(&self) -> &'static str {
        "giants"
    }

    fn objects(&self, area: [i32; 4], model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
        let mut near = Vec::new();
        self.wonders.around(area, &mut near);
        for w in &near {
            let kind = Some(w.kind);
            if kind == self.giant_trees || kind == self.world_tree {
                tree::objects(w, kind == self.world_tree, model, found);
            } else if kind == self.mushroom_forests {
                mushroom::objects(w, area, model, found);
            }
        }
    }

    fn draw(&self, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
        draw(&self.blocks, self.model.as_ref(), object, (ground, canvas));
    }
}

/// Draws giant `object` with `blocks` on the ground of `model`.
fn draw(
    blocks: &Blocks,
    model: &dyn WorldModel,
    object: &Object,
    (ground, canvas): (&Ground<'_>, &mut Canvas<'_, '_>),
) {
    let params = Params::decode(&object.params);
    match params.role {
        Role::Tree => tree::draw(blocks, model, object, params, (ground, canvas)),
        Role::Mushroom => mushroom::draw(blocks, object, params, canvas),
        Role::Floor => mushroom::floor(blocks, object, ground, canvas),
    }
}

/// The populate hook drawing the giants of `wonders` on the ground of `model`; `None` when no
/// giant can stand.
pub(crate) fn build(
    wonders: Option<&Arc<Wonders>>,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
) -> soulgen_core::Result<Option<Box<dyn Hook>>> {
    let Some(wonders) = wonders else {
        return Ok(None);
    };
    let standing = |name: &str| Wonders::kind_index(name).filter(|&k| wonders.stands(k));
    let giants = Giants {
        wonders: wonders.clone(),
        blocks: Blocks::new(resolver)?,
        model: model.clone(),
        giant_trees: standing("giant_trees"),
        world_tree: standing("world_tree"),
        mushroom_forests: standing("mushroom_forests"),
    };
    if giants.giant_trees.is_none()
        && giants.world_tree.is_none()
        && giants.mushroom_forests.is_none()
    {
        return Ok(None);
    }
    let mut kinds = blocks::kinds(resolver)?;
    giants.blocks.add_kinds(&mut kinds);
    Ok(Some(Box::new(Objects::new(
        vec![Box::new(giants)],
        kinds,
        model,
    ))))
}

/// Giant mushrooms for the caves' mushroom caverns: drawn as in a mushroom forest, standing on
/// a cave floor instead of the model's ground.
#[derive(Debug)]
pub(crate) struct GiantMushrooms(Blocks);

impl GiantMushrooms {
    /// Variant bits: a brown flat cap (else a red dome), side caps.
    pub(crate) const BROWN: usize = mushroom::BROWN_BIT;
    pub(crate) const MULTI: usize = mushroom::MULTI_BIT;

    pub(crate) fn new(resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        Blocks::new(resolver).map(Self)
    }

    /// The spots of the blocks mushrooms place beyond the trees' own.
    pub(crate) fn add_kinds(&self, kinds: &mut soulgen_core::tree::Kinds) {
        self.0.add_kinds(kinds);
    }

    /// How far a mushroom of `variant`, `height` blocks high, reaches from its stem's foot.
    pub(crate) fn reach(height: i32, variant: usize) -> i32 {
        mushroom::reach(height, variant)
    }

    /// Draws the mushroom of `variant`, `height` blocks high, whose stem stands on the block
    /// at Y `floor` in the middle of `object`'s extent; its shape comes from `object`'s seed.
    pub(crate) fn draw(
        &self,
        object: &Object,
        (variant, height, floor): (usize, i32, i32),
        canvas: &mut Canvas<'_, '_>,
    ) {
        let params = Params {
            role: Role::Mushroom,
            variant,
            height,
            ground: floor,
        };
        mushroom::draw(&self.0, object, params, canvas);
    }
}

/// Whether a sampled anchor column is dry land out of rivers.
fn dry(column: &soulgen_core::field::ColumnSample) -> bool {
    column.water_level <= column.height - 1.0 && column.river <= 0.0
}

#[cfg(test)]
mod tests;
