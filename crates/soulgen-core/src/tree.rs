//! Trees: the [`TreeSpecies`] role and the [`Canvas`] a species grows a tree on.
//!
//! A species is a module that knows the shape of its trees (trunk, branches, crown, roots,
//! decorations) and the blocks they are made of. Where trees stand, how many and of which size
//! is the flora module's concern; it hands each species a [`Tree`] and a canvas over the area
//! of the populate step.
//!
//! The canvas decides what a placed block may replace, by layer: logs over leaves over
//! decorations over air and plants; within a layer the nearer leaf, else the lower block id.
//! These rules are a total order, so the blocks of trees meeting each other are the same
//! whichever tree grows first: trees of neighbouring chunks meet the same way in any generation
//! order. Blocks the canvas does not know (stone, structures) are never replaced, and nothing is
//! placed in or next to the host's structure pieces, also where the host places them later.

use std::fmt;

use soulgen_noise::{Lobes, gradient2};

use crate::block::BlockId;
use crate::chunk::ChunkData;
use crate::object::Extent;

/// Blocks around a structure piece kept free of everything a canvas places.
pub const STRUCTURE_MARGIN: i32 = 2;

/// What occupies a block, as trees see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Spot {
    /// Nothing that matters: anything not listed.
    Other = 0,
    /// Air.
    Air,
    /// Low plants and snow layers: replaced by anything a tree places.
    Plant,
    /// Water, or a block holding water a tree may grow through (waterlogged roots).
    Water,
    /// Soil trees root in: grass, dirt, podzol, moss.
    Soil,
    /// Mud and clay: the ground of swamps.
    Mud,
    /// Sand and gravel.
    Sand,
    /// Stone, ice and other hard ground: no tree roots in it.
    Rock,
    /// A log, wood, roots or mushroom stem of any tree.
    Log,
    /// Leaves of any tree; their distance is kept with them ([`Kinds::tag`]).
    Leaves,
    /// What trees hang or lay on and around themselves: vines, cocoa, propagules, nests, moss,
    /// mushrooms, leaf litter.
    Decor,
}

impl Spot {
    const ALL: [Self; 11] = [
        Self::Other,
        Self::Air,
        Self::Plant,
        Self::Water,
        Self::Soil,
        Self::Mud,
        Self::Sand,
        Self::Rock,
        Self::Log,
        Self::Leaves,
        Self::Decor,
    ];

    /// Whether a tree can pass through it to the ground below (scanning down from the sky).
    pub const fn is_open(self) -> bool {
        matches!(
            self,
            Self::Air | Self::Plant | Self::Log | Self::Leaves | Self::Decor
        )
    }

    /// Whether it is ground a root can grow in.
    pub const fn is_ground(self) -> bool {
        matches!(self, Self::Soil | Self::Mud | Self::Sand)
    }
}

/// How a placed block ranks against what is there ([`Canvas::place`]). Where two trees place
/// blocks of the same layer, the lower block id wins (leaves: the nearer leaf first), so the
/// outcome never depends on which tree grew first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// Ground under and around a tree (dirt under the trunk, podzol, muddy roots): replaces
    /// soil, mud and sand.
    Ground,
    /// Roots reaching down through the ground (rooted dirt): replace soil, mud, sand and rock.
    Root,
    /// Logs, wood, roots and stems: replace air, plants, water, decorations and leaves.
    Log,
    /// A block set into a trunk (a creaking heart): replaces logs as well, and no log replaces
    /// it.
    Core,
    /// Leaves at their distance from the nearest log (1..=6): replace air, plants and
    /// decorations.
    Leaves(u8),
    /// Decorations: replace air and plants.
    Decor,
    /// Rock of natural features (boulders, spires, arches, scree): replaces everything trees
    /// place and the natural ground, never water or unknown blocks. No tree block replaces it.
    Rock,
    /// Air placed to clear plants and decorations off the ground: replaces plants and
    /// decorations.
    Clear,
    /// Air carved into the ground (the cave under a giant tree's roots): replaces soil, mud,
    /// sand and rock, never what trees or features placed above the ground. Rock features keep
    /// off the ground of what carves, so the two never meet.
    Carve,
    /// The tread of a path: replaces soil, mud and sand, whoever placed them.
    Tread,
    /// Air cut over a path ([`Lanes`]): replaces plants, decorations and leaves, never logs.
    Cut,
    /// Water filling a basin dug or walled for it (a hot spring's pool): replaces air, plants,
    /// decorations and the natural ground, never trees, water or unknown blocks.
    Fill,
    /// Decorations under water (sea pickles, glow lichen on a lake bed): replace water only.
    Submerged,
}

/// The [`Spot`] of every block state a world's trees care about; every other state is
/// [`Spot::Other`]. Built once per world, shared by every thread.
#[derive(Debug, Clone, Default)]
pub struct Kinds {
    /// Per block state id: the spot in the low nibble, a leaf distance in the high one.
    table: Vec<u8>,
}

/// Block state ids above this are [`Spot::Other`]: hosts number states densely from 0, so the
/// table stays small (one byte per state).
const MAX_STATES: u32 = 1 << 20;

impl Kinds {
    /// Records the spot of `block` with a `tag`: for leaves their distance, for ground and logs
    /// 1 if trees place them ([`Kinds::GROWN`]), else 0.
    pub fn add(&mut self, block: BlockId, spot: Spot, tag: u8) {
        if block.0 >= MAX_STATES {
            return;
        }
        let i = block.0 as usize;
        if self.table.len() <= i {
            self.table.resize(i + 1, 0);
        }
        self.table[i] = spot as u8 | (tag.min(15) << 4);
    }

    /// The number of block states recorded: every state from it on is [`Spot::Other`].
    pub fn states(&self) -> usize {
        self.table.len()
    }

    /// The spot of `block`.
    #[inline(always)]
    pub fn spot(&self, block: BlockId) -> Spot {
        let entry = self.table.get(block.0 as usize).copied().unwrap_or(0);
        Spot::ALL
            .get(usize::from(entry & 15))
            .copied()
            .unwrap_or(Spot::Other)
    }

    /// The tag of a ground or log block placed by trees: tree-made ground yields to other
    /// tree-made ground by id only; a tree-made log (a creaking heart) yields to no log.
    pub const GROWN: u8 = 1;

    /// The tag recorded for `block`: a leaf distance, [`Kinds::GROWN`] or 0.
    #[inline(always)]
    pub fn tag(&self, block: BlockId) -> u8 {
        self.table.get(block.0 as usize).copied().unwrap_or(0) >> 4
    }
}

/// The shape a tree grows in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// A standing tree of its size.
    Standing,
    /// An exceptional old tree, far beyond the usual size.
    Giant,
    /// A tree that fell: a stump and its trunk lying on the ground.
    Fallen,
}

/// One tree to grow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tree {
    /// Block X of the trunk (its north-west column for wider trunks).
    pub x: i32,
    /// Y of the first block above the ground (above the water for trees standing in it).
    pub y: i32,
    /// Block Z of the trunk.
    pub z: i32,
    /// Blocks of water between the ground and [`Tree::y`] (0 on dry land).
    pub water: u8,
    /// The seed of this tree: everything random about it comes from here.
    pub seed: u64,
    /// Where it lies in the species' size range, `0..=1`: young trees low, old ones high.
    pub size: f32,
    /// Its form.
    pub form: Form,
    /// The biome it stands in (the host's id).
    pub biome: u32,
}

/// A kind of tree: its shapes and blocks. Called from many threads at once, once per tree.
pub trait TreeSpecies: Send + Sync + fmt::Debug {
    /// The species' name in the configuration (`oak`).
    fn name(&self) -> &str;
    /// Grows `tree` on `canvas`.
    fn grow(&self, tree: &Tree, canvas: &mut Canvas<'_, '_>);
}

/// A disc of ground with a ragged edge: its centre and radius, in blocks, and the seed of its
/// edge, which wanders out beyond the radius by up to [`Disc::spread`] blocks in random lobes
/// and bays, so that a clearing never looks drawn with compasses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Disc {
    /// Block X of the centre.
    pub x: i32,
    /// Block Z of the centre.
    pub z: i32,
    /// Radius in blocks: the disc covers at least this.
    pub r: i32,
    /// The seed of its ragged edge.
    pub seed: u64,
}

impl Disc {
    /// The most blocks a disc's edge wanders beyond the radius of any disc.
    pub const MAX_SPREAD: i32 = 12;

    /// Blocks its edge wanders beyond its radius at most: a third of it, at most
    /// [`Self::MAX_SPREAD`].
    pub const fn spread(&self) -> i32 {
        let spread = self.r / 3;
        if spread < Self::MAX_SPREAD {
            spread
        } else {
            Self::MAX_SPREAD
        }
    }

    /// Whether `(x, z)` lies within `margin` blocks of the disc's ragged edge.
    pub fn near(&self, x: i32, z: i32, margin: i32) -> bool {
        let (dx, dz, r) = (x - self.x, z - self.z, self.r + margin);
        let d2 = dx * dx + dz * dz;
        let outer = r + self.spread();
        if d2 <= r * r || d2 > outer * outer {
            return d2 <= r * r;
        }
        let (fx, fz) = (f64::from(dx), f64::from(dz));
        // Broad lobes around the disc, small bays along the edge.
        let lobes = Lobes::new(self.seed, 2, 6).towards(fx, fz);
        let bays = gradient2(self.seed, f64::from(x) / 7.0, f64::from(z) / 7.0);
        let out = (0.5 + 0.35 * lobes + 0.25 * bays).clamp(0.0, 1.0);
        fx.hypot(fz) <= f64::from(r) + f64::from(self.spread()) * out
    }
}

/// Ground trees keep clear of: the sites of rock features, a pure function of the position so
/// that trees and rocks meet the same way whichever chunk is populated first.
pub trait Clearings: Send + Sync + fmt::Debug {
    /// Writes the discs whose ragged edges ([`Disc::spread`]) may reach into the blocks
    /// `x0..=x1` by `z0..=z1` into `out` and returns how many it wrote (at most `out.len()`).
    fn discs(&self, area: [i32; 4], out: &mut [Disc]) -> usize;
}

/// Paths through an area that trees keep their trunks and bushes off, a pure function of the
/// position like [`Clearings`].
pub trait Lanes: fmt::Debug {
    /// How far `(x, z)` lies beyond the edge of the nearest lane, in blocks: 0 or less on a
    /// lane, [`f32::MAX`] where none is near.
    fn edge(&self, x: i32, z: i32) -> f32;
}

/// The blocks of a populate area as trees see and change them: absolute block coordinates,
/// writes outside the area ignored, replacement by [`Layer`].
#[derive(Debug)]
pub struct Canvas<'c, 'd> {
    chunk: &'c mut ChunkData<'d>,
    kinds: &'c Kinds,
    /// The lowest block X and Z of the area.
    x0: i32,
    z0: i32,
    width: i32,
    max_y: i32,
    /// The columns it reads and writes: `x0, z0, x1, z1`, inclusive.
    clip: [i32; 4],
    /// Ground trees keep clear of ([`Clearings`]).
    clearings: &'c [Disc],
    /// Paths trees keep off, if any.
    lanes: Option<&'c dyn Lanes>,
    /// The boxes of the area's structure pieces ([`ChunkData::structures`]): nothing is placed
    /// in them or within [`STRUCTURE_MARGIN`] of them.
    structures: &'c [Extent],
    /// While probing ([`Self::grow_clear`]): whether a write reached a structure. Nothing is
    /// written then.
    probe: Option<bool>,
}

impl<'c, 'd> Canvas<'c, 'd> {
    /// A canvas over `chunk` (an area or a single chunk) with the spots of `kinds`.
    pub fn new(chunk: &'c mut ChunkData<'d>, kinds: &'c Kinds) -> Self {
        let r = i32::try_from(chunk.radius).unwrap_or(0);
        let x0 = (chunk.pos.x - r) * 16;
        let z0 = (chunk.pos.z - r) * 16;
        let width = i32::try_from(chunk.width()).unwrap_or(0);
        let max_y = chunk.min_y + i32::try_from(chunk.height).unwrap_or(0) - 1;
        let structures = chunk.structures;
        Self {
            chunk,
            kinds,
            x0,
            z0,
            width,
            max_y,
            clip: [x0, z0, x0 + width - 1, z0 + width - 1],
            clearings: &[],
            lanes: None,
            structures,
            probe: None,
        }
    }

    /// The canvas limited to the columns `x0..=x1` by `z0..=z1` of its area: it reads and
    /// writes nothing beside them. Large objects draw on a canvas clipped to the chunk in hand,
    /// so each block of an object is written by its own chunk only ([`crate::object`]).
    #[must_use]
    pub fn clipped(mut self, [x0, z0, x1, z1]: [i32; 4]) -> Self {
        let c = &mut self.clip;
        *c = [c[0].max(x0), c[1].max(z0), c[2].min(x1), c[3].min(z1)];
        self
    }

    /// The columns it reads and writes: `x0, z0, x1, z1`, inclusive.
    pub fn clip(&self) -> [i32; 4] {
        self.clip
    }

    /// The canvas with the clearings trees keep clear of.
    #[must_use]
    pub fn with_clearings(mut self, clearings: &'c [Disc]) -> Self {
        self.clearings = clearings;
        self
    }

    /// Whether `(x, z)` lies within `margin` blocks of a clearing.
    pub fn cleared(&self, x: i32, z: i32, margin: i32) -> bool {
        self.clearings.iter().any(|d| d.near(x, z, margin))
    }

    /// The canvas with the paths trees keep off.
    #[must_use]
    pub fn with_lanes(mut self, lanes: &'c dyn Lanes) -> Self {
        self.lanes = Some(lanes);
        self
    }

    /// Whether `(x, z)` lies on a path or within `margin` blocks of one.
    pub fn on_lane(&self, x: i32, z: i32, margin: f32) -> bool {
        self.lanes.is_some_and(|l| l.edge(x, z) <= margin)
    }

    /// Runs `grow` (a tree, a rock: a shape drawn whole by one chunk) only if none of the blocks
    /// it places would reach a structure: a dry run first finds out where structures are near.
    /// Returns whether it grew. Shapes drawn by several chunks ([`crate::object`]) cannot ask
    /// this the same way in each of them; [`Self::place`] keeps their blocks out alone.
    pub fn grow_clear(&mut self, grow: impl Fn(&mut Self)) -> bool {
        if !self.structures.is_empty() {
            self.probe = Some(false);
            grow(self);
            if self.probe.take() == Some(true) {
                return false;
            }
        }
        grow(self);
        true
    }

    /// Whether `(x, y, z)` lies in a structure piece or within [`STRUCTURE_MARGIN`] of one.
    fn in_structure(&self, x: i32, y: i32, z: i32) -> bool {
        let m = STRUCTURE_MARGIN;
        self.structures.iter().any(|b| {
            (b.min[0] - m..=b.max[0] + m).contains(&x)
                && (b.min[2] - m..=b.max[2] + m).contains(&z)
                && (b.min[1] - m..=b.max[1] + m).contains(&y)
        })
    }

    /// The lowest and highest block Y.
    pub fn y_range(&self) -> (i32, i32) {
        (self.chunk.min_y, self.max_y)
    }

    /// The lowest block X and Z of the area and its width.
    pub fn bounds(&self) -> (i32, i32, i32) {
        (self.x0, self.z0, self.width)
    }

    /// The block at `(x, y, z)`, `None` outside the area or its clip.
    #[inline(always)]
    pub fn get(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        let (lx, lz) = self.local(x, y, z)?;
        self.chunk.get(lx, y, lz)
    }

    /// What is at `(x, y, z)`; [`Spot::Other`] outside the area.
    #[inline(always)]
    pub fn spot(&self, x: i32, y: i32, z: i32) -> Spot {
        self.get(x, y, z)
            .map_or(Spot::Other, |b| self.kinds.spot(b))
    }

    /// The leaf distance of the leaves at `(x, y, z)` (0 if there are none).
    pub fn leaf_distance(&self, x: i32, y: i32, z: i32) -> u8 {
        self.get(x, y, z).map_or(0, |b| match self.kinds.spot(b) {
            Spot::Leaves => self.kinds.tag(b),
            _ => 0,
        })
    }

    /// The biome id at `(x, y, z)`, `None` outside the area.
    pub fn biome(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        let (lx, lz) = self.local(x, y, z)?;
        let q = self.chunk.width() / 4;
        let qy = usize::try_from((y - self.chunk.min_y) / 4).ok()?;
        self.chunk
            .biomes
            .get((qy * q + lz / 4) * q + lx / 4)
            .copied()
    }

    /// Places `block` at `(x, y, z)` if `layer` may replace what is there and no structure is
    /// near ([`STRUCTURE_MARGIN`]); returns whether it did.
    #[inline(always)]
    pub fn place(&mut self, x: i32, y: i32, z: i32, block: BlockId, layer: Layer) -> bool {
        let Some((lx, lz)) = self.local(x, y, z) else {
            return false;
        };
        let Some(old) = self.chunk.get(lx, y, lz) else {
            return false;
        };
        let spot = self.kinds.spot(old);
        let lower = block.0 < old.0;
        let grown = self.kinds.tag(old) == Kinds::GROWN;
        let replace = match (layer, spot) {
            (Layer::Ground, s) if s.is_ground() => !grown || lower,
            (Layer::Root, s) if s.is_ground() || s == Spot::Rock => !grown || lower,
            (
                Layer::Log | Layer::Core,
                Spot::Air | Spot::Plant | Spot::Water | Spot::Decor | Spot::Leaves,
            )
            | (Layer::Leaves(_) | Layer::Decor, Spot::Air | Spot::Plant)
            | (Layer::Leaves(_), Spot::Decor)
            | (
                Layer::Rock,
                Spot::Air
                | Spot::Plant
                | Spot::Decor
                | Spot::Leaves
                | Spot::Log
                | Spot::Soil
                | Spot::Mud
                | Spot::Sand
                | Spot::Rock,
            )
            | (Layer::Clear, Spot::Plant | Spot::Decor)
            | (Layer::Cut, Spot::Plant | Spot::Decor | Spot::Leaves)
            | (Layer::Submerged, Spot::Water) => true,
            (Layer::Carve, s) => s.is_ground() || s == Spot::Rock,
            (Layer::Tread, s) => s.is_ground(),
            (Layer::Fill, s) => {
                s.is_ground() || matches!(s, Spot::Air | Spot::Plant | Spot::Decor | Spot::Rock)
            }
            (Layer::Log, Spot::Log) => !grown && lower,
            (Layer::Core, Spot::Log) => !grown || lower,
            (Layer::Leaves(distance), Spot::Leaves) => {
                (distance, block.0) < (self.kinds.tag(old), old.0)
            }
            (Layer::Decor, Spot::Decor) => lower,
            _ => false,
        };
        if !replace {
            return false;
        }
        if !self.structures.is_empty() && self.in_structure(x, y, z) {
            if let Some(hit) = &mut self.probe {
                *hit = true;
            }
            return false;
        }
        if self.probe.is_none() {
            self.chunk.set(lx, y, lz, block);
        }
        true
    }

    /// The highest ground block (soil, mud, sand or rock) at column `(x, z)` from `top` down
    /// to `bottom`, passing open spots; `None` if water or anything else comes first, or none
    /// is found.
    pub fn ground(&self, x: i32, z: i32, top: i32, bottom: i32) -> Option<(i32, Spot)> {
        let mut y = top.min(self.max_y);
        while y >= bottom.max(self.chunk.min_y) {
            let spot = self.spot(x, y, z);
            if spot.is_ground() || spot == Spot::Rock {
                return Some((y, spot));
            }
            if !spot.is_open() {
                return None;
            }
            y -= 1;
        }
        None
    }

    /// Area coordinates of `(x, z)`, if inside the clip and `y` inside the height.
    #[inline(always)]
    fn local(&self, x: i32, y: i32, z: i32) -> Option<(usize, usize)> {
        let [x0, z0, x1, z1] = self.clip;
        if x < x0 || z < z0 || x > x1 || z > z1 || y > self.max_y {
            return None;
        }
        let (dx, dz) = (x - self.x0, z - self.z0);
        Some((usize::try_from(dx).ok()?, usize::try_from(dz).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pos::ChunkPos;

    const AIR: BlockId = BlockId(0);
    const LOG: BlockId = BlockId(1);
    const NEAR: BlockId = BlockId(2);
    const FAR: BlockId = BlockId(3);
    const STONE: BlockId = BlockId(4);
    const VINE: BlockId = BlockId(5);
    const OTHER_LOG: BlockId = BlockId(6);
    const OTHER_NEAR: BlockId = BlockId(7);
    const LITTER: BlockId = BlockId(8);
    const HEART: BlockId = BlockId(9);
    const ROCK: BlockId = BlockId(10);

    fn kinds() -> Kinds {
        let mut kinds = Kinds::default();
        kinds.add(AIR, Spot::Air, 0);
        kinds.add(LOG, Spot::Log, 0);
        kinds.add(OTHER_LOG, Spot::Log, 0);
        kinds.add(NEAR, Spot::Leaves, 1);
        kinds.add(OTHER_NEAR, Spot::Leaves, 1);
        kinds.add(FAR, Spot::Leaves, 4);
        kinds.add(VINE, Spot::Decor, 0);
        kinds.add(LITTER, Spot::Decor, 0);
        kinds.add(HEART, Spot::Log, Kinds::GROWN);
        kinds.add(ROCK, Spot::Rock, 0);
        kinds.add(BlockId(MAX_STATES + 3), Spot::Log, 0);
        kinds
    }

    /// Places the blocks in `order` on a fresh chunk at `(17, 2, 3)` and returns what stays.
    fn place_in(order: &[(BlockId, Layer)]) -> u32 {
        let kinds = kinds();
        let mut blocks = vec![0; 16 * 16 * 8];
        let (mut biomes, mut marks) = (vec![0; 32], Vec::new());
        let mut chunk = ChunkData {
            pos: ChunkPos { x: 1, z: 0 },
            radius: 0,
            min_y: 0,
            height: 8,
            blocks: &mut blocks,
            biomes: &mut biomes,
            marks: &mut marks,
            structures: &[],
        };
        let mut canvas = Canvas::new(&mut chunk, &kinds);
        for &(block, layer) in order {
            canvas.place(17, 2, 3, block, layer);
        }
        canvas.get(17, 2, 3).unwrap().0
    }

    /// Every order of `items` (Heap's algorithm).
    fn orders<T: Copy>(items: &mut [T], k: usize, out: &mut Vec<Vec<T>>) {
        if k <= 1 {
            out.push(items.to_vec());
            return;
        }
        for i in 0..k {
            orders(items, k - 1, out);
            items.swap(if k.is_multiple_of(2) { i } else { 0 }, k - 1);
        }
    }

    #[test]
    fn placement_does_not_depend_on_the_order() {
        let sets: [&[(BlockId, Layer)]; 5] = [
            &[
                (NEAR, Layer::Leaves(1)),
                (FAR, Layer::Leaves(4)),
                (OTHER_NEAR, Layer::Leaves(1)),
                (VINE, Layer::Decor),
                (LITTER, Layer::Decor),
            ],
            &[
                (LOG, Layer::Log),
                (OTHER_LOG, Layer::Log),
                (NEAR, Layer::Leaves(1)),
            ],
            &[
                (HEART, Layer::Core),
                (LOG, Layer::Log),
                (OTHER_LOG, Layer::Log),
            ],
            &[
                (VINE, Layer::Decor),
                (LITTER, Layer::Decor),
                (FAR, Layer::Leaves(4)),
            ],
            &[
                (ROCK, Layer::Rock),
                (LOG, Layer::Log),
                (NEAR, Layer::Leaves(1)),
                (VINE, Layer::Decor),
            ],
        ];
        let winners = [NEAR, LOG, HEART, FAR, ROCK];
        for (set, winner) in sets.iter().zip(winners) {
            let mut all = Vec::new();
            orders(&mut set.to_vec(), set.len(), &mut all);
            for order in all {
                assert_eq!(place_in(&order), winner.0, "{order:?}");
            }
        }
    }

    #[test]
    fn unknown_blocks_and_outside_positions_stay() {
        let kinds = kinds();
        let mut blocks = vec![STONE.0; 16 * 16 * 8];
        let (mut biomes, mut marks) = (vec![7; 32], Vec::new());
        let mut chunk = ChunkData {
            pos: ChunkPos { x: 0, z: 0 },
            radius: 0,
            min_y: 0,
            height: 8,
            blocks: &mut blocks,
            biomes: &mut biomes,
            marks: &mut marks,
            structures: &[],
        };
        let mut canvas = Canvas::new(&mut chunk, &kinds);
        assert!(!canvas.place(3, 3, 3, LOG, Layer::Log));
        assert!(!canvas.place(-1, 3, 3, LOG, Layer::Log));
        assert!(!canvas.place(3, 8, 3, LOG, Layer::Log));
        assert_eq!(canvas.spot(3, 3, 3), Spot::Other);
        assert_eq!(canvas.biome(15, 7, 15), Some(7));
        assert_eq!(kinds.spot(BlockId(MAX_STATES + 3)), Spot::Other);
    }
}
