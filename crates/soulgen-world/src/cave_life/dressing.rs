//! Pocket dressing: one pass over the caves of a chunk ([`super`]).
//!
//! Each column of the chunk is read from its ground down; every run of air below the ground
//! is a piece of cave with a floor below it, a ceiling above it and walls beside it. What a
//! floor, ceiling or wall block becomes is decided from noise and hashes of its position and
//! from the blocks around it, so neighbouring chunks meet without seams in any order. Patches
//! come from 3D noise (ragged, never round), their richness from a regional noise with rich
//! stretches and bare ones.

use std::cell::RefCell;
use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::hook::{Hook, Step};
use soulgen_core::tree::{Canvas, Kinds, Layer, Spot};
use soulgen_noise::hash::{self, PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};
use soulgen_noise::{gradient2, gradient3};

use super::caverns::Caverns;
use super::{DressingOptions, Sources};
use crate::caves::{CavePlan, Sited};
use crate::flora::blocks::{self, block};
use crate::flora::shape::{DIRS, f};

/// Natural rock dressing may replace: name and properties.
const NATURAL: [(&str, &str); 6] = [
    ("stone", ""),
    ("granite", ""),
    ("diorite", ""),
    ("andesite", ""),
    ("tuff", ""),
    ("deepslate", "axis=y"),
];
/// The tag natural rock carries in the dressing's [`Kinds`].
const NATURAL_TAG: u8 = 2;

/// Cave biomes with a look of their own, and the surface biomes over root ceilings.
const LUSH: u8 = 1;
const DRIPSTONE: u8 = 2;
/// The deep dark keeps its sculk bare.
const BARE: u8 = 3;
/// Sulfur and ice caves: no moss, no puddles, no flowstone.
const DRY: u8 = 4;
const CAVE_BIOMES: [(&str, u8); 5] = [
    ("lush_caves", LUSH),
    ("dripstone_caves", DRIPSTONE),
    ("deep_dark", BARE),
    ("sulfur_caves", DRY),
    ("ice_caves", DRY),
];
/// Bit of a biome over which shallow cave ceilings grow roots.
const FOREST: u8 = 0x10;
const FORESTS: [&str; 19] = [
    "forest",
    "flower_forest",
    "birch_forest",
    "old_growth_birch_forest",
    "dark_forest",
    "pale_garden",
    "taiga",
    "snowy_taiga",
    "old_growth_pine_taiga",
    "old_growth_spruce_taiga",
    "windswept_forest",
    "grove",
    "jungle",
    "sparse_jungle",
    "bamboo_jungle",
    "swamp",
    "mangrove_swamp",
    "cherry_grove",
    "dappled_forest",
];

/// What each province character ([`soulgen_core::cave::Character::ALL`]) does to the
/// dressing: a factor on its richness, a shift of its humidity, a factor on dripstone tufts.
const CHARACTERS: [[f64; 3]; 8] = [
    [1.0, 0.0, 1.0],
    [1.0, 0.0, 1.0],
    [1.3, 0.25, 3.0],
    [1.2, 0.6, 1.0],
    [0.7, -0.7, 0.5],
    [0.6, -0.5, 0.5],
    [0.7, -0.9, 0.5],
    [0.0, 0.0, 1.0],
];

/// How far the dressing keeps off a dripstone cathedral's box, across and up and down: as far
/// as its columns reach.
const KEEP_OFF: i32 = 8;
const KEEP_OFF_Y: i32 = 26;

/// Wavelength of the regions of rich and bare caves, in blocks.
const REGION_WAVE: f64 = 640.0;
/// Size of floor patches (moss, clay, gravel) across and high, in blocks.
const PATCH_WAVE: [f64; 2] = [11.0, 5.0];
/// Size of the areas one floor material holds, across and high, in blocks.
const MATERIAL_WAVE: [f64; 2] = [26.0, 14.0];
/// How deep below the ground ceilings grow roots, in blocks.
const ROOT_DEPTH: i32 = 12;
/// The longest curtain of cave vines in a hanging garden, in blocks.
const LONGEST_CURTAIN: i32 = 12;
/// The tallest cave a stalactite tuft gets a stalagmite under it in, in blocks.
const TUFT_PAIR: i32 = 16;
/// Chances per block, at a richness of 1: glow lichen on a ceiling and on a wall, a cobweb
/// in a dry corner.
const LICHEN: f64 = 0.012;
const WALL_LICHEN: f64 = 0.003;
const COBWEB: f64 = 0.015;
/// Shares of the places that get each sight, at a richness of 1.
struct Shares {
    /// Rock floors with a patch of moss, clay or gravel.
    patches: f64,
    /// Floors of dripstone caves turned to dripstone blocks, and to rimstone pools.
    rimstone: f64,
    rimstone_pools: f64,
    /// Ceilings in a patch of tufts of pointed dripstone (about every second one grows one),
    /// elsewhere and in dripstone caves.
    tufts: f64,
    dripstone_tufts: f64,
    /// Walls in a flowstone streak, in caves of middling humidity.
    streaks: f64,
}

const SHARES: Shares = Shares {
    patches: 0.07,
    rimstone: 0.2,
    rimstone_pools: 0.05,
    tufts: 0.05,
    dripstone_tufts: 0.25,
    streaks: 0.025,
};

/// How far the floor patches' two octaves reach beyond one octave's values.
const PATCH_SPREAD: f64 = 1.07;

/// Humidity below which caves count as dry: cobwebs, no flowstone.
const DRY_HUMIDITY: f64 = -0.15;

/// Salts of the draws.
const REGION: u64 = 0x5e61;
const PATCH: u64 = 0x9a7c;
const MATERIAL: u64 = 0x3a7e;
const RIMSTONE: u64 = 0x5713;
const ROOTS: u64 = 0x5007;
const GARDEN: u64 = 0x6a5d;
const CRACK: u64 = 0xc5ac;
const TUFT: u64 = 0x7f75;
const LICHEN_PATCH: u64 = 0x11c4;
const STREAK: u64 = 0x57ea;
const BAND: u64 = 0xba4d;
const ROLL: u64 = 0x5011;

/// Floor materials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Material {
    Moss,
    Clay,
    Gravel,
}

/// What a block is to the dressing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// Air of a cave.
    Air,
    /// Natural rock it may replace.
    Rock,
    /// Other solid ground: holds water and carries what stands on it.
    Firm,
    /// Plants, trees and decorations: passed on the way down to the ground.
    Open,
    Water,
    /// Anything else (ores, lava, structures, blocks it does not know).
    Other,
}

impl Class {
    const fn solid(self) -> bool {
        matches!(self, Self::Rock | Self::Firm)
    }

    /// Air or what hangs and stands in it: dressing never changes a block between open and
    /// closed, so decisions that read beyond the chunk ask this.
    const fn open(self) -> bool {
        matches!(self, Self::Air | Self::Open)
    }
}

/// The blocks it places.
#[derive(Debug)]
struct Blocks {
    moss: BlockId,
    moss_carpet: BlockId,
    clay: BlockId,
    gravel: BlockId,
    calcite: BlockId,
    dripstone: BlockId,
    rooted_dirt: BlockId,
    hanging_roots: BlockId,
    water: BlockId,
    cobweb: BlockId,
    spore_blossom: BlockId,
    /// Glow lichen on a ceiling (`up`), then on the north, east, south and west wall.
    lichen: [BlockId; 5],
    /// Pointed dripstone hanging and standing: tip, frustum, middle, base.
    drips: [[BlockId; 4]; 2],
    /// Cave vines: the part above, the tip; without and with glow berries.
    vines: [[BlockId; 2]; 2],
}

impl Blocks {
    fn new(r: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| block(r, name, properties);
        let lichen = |face: &str| {
            let on = |s: &str| if s == face { "true" } else { "false" };
            b(
                "glow_lichen",
                &format!(
                    "down=false,east={},north={},south={},up={},waterlogged=false,west={}",
                    on("east"),
                    on("north"),
                    on("south"),
                    on("up"),
                    on("west")
                ),
            )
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
        let vines = |berries: &str| -> soulgen_core::Result<[BlockId; 2]> {
            Ok([
                b("cave_vines_plant", &format!("berries={berries}"))?,
                b("cave_vines", &format!("age=25,berries={berries}"))?,
            ])
        };
        Ok(Self {
            moss: b("moss_block", "")?,
            moss_carpet: b("moss_carpet", "")?,
            clay: b("clay", "")?,
            gravel: b("gravel", "")?,
            calcite: b("calcite", "")?,
            dripstone: b("dripstone_block", "")?,
            rooted_dirt: b("rooted_dirt", "")?,
            hanging_roots: b("hanging_roots", "waterlogged=false")?,
            water: b("water", "level=0")?,
            cobweb: b("cobweb", "")?,
            spore_blossom: b("spore_blossom", "")?,
            lichen: [
                lichen("up")?,
                lichen("north")?,
                lichen("east")?,
                lichen("south")?,
                lichen("west")?,
            ],
            drips: [drip("down")?, drip("up")?],
            vines: [vines("false")?, vines("true")?],
        })
    }

    /// The spots of what it places beyond the trees' own blocks.
    fn add_kinds(&self, kinds: &mut Kinds) {
        kinds.add(self.dripstone, Spot::Rock, 0);
        let decor = self
            .lichen
            .iter()
            .chain(self.drips.iter().flatten())
            .chain(self.vines.iter().flatten())
            .chain([&self.cobweb, &self.spore_blossom]);
        for block in decor {
            kinds.add(*block, Spot::Decor, 0);
        }
    }
}

/// The pocket dressing of a world: a populate hook.
#[derive(Debug)]
pub(super) struct Dressing {
    seed: u64,
    density: f64,
    puddles: bool,
    roots: bool,
    kinds: Kinds,
    /// Per biome id: its cave look ([`LUSH`], ...) and [`FOREST`].
    biomes: Vec<u8>,
    blocks: Blocks,
    model: Arc<dyn WorldModel>,
    /// The cave plan whose provinces change the dressing, if any.
    plan: Option<Arc<CavePlan>>,
    /// The caverns and kind of dripstone cathedrals it keeps off, if any.
    cathedrals: Option<(Arc<dyn Caverns>, u16)>,
}

/// One block to place.
#[derive(Debug, Clone, Copy)]
struct Place {
    at: [i32; 3],
    block: BlockId,
    layer: Layer,
}

/// A thread's buffers, kept for the life of the thread: what one chunk places (a few
/// thousand entries at most, about 100 KiB).
#[derive(Debug, Default)]
struct Buffers {
    places: Vec<Place>,
    /// Floor blocks that become water if they turn out closed on all sides.
    pools: Vec<[i32; 3]>,
    /// Richness, humidity and dripstone factor of the chunk's columns, row by row.
    rich: Vec<f64>,
    wet: Vec<f64>,
    drip: Vec<f64>,
    /// The caverns near the chunk, and the boxes it keeps off: `x0, y0, z0, x1, y1, z1`.
    caverns: Vec<Sited>,
    keep_off: Vec<[i32; 6]>,
}

thread_local! {
    static BUFFERS: RefCell<Buffers> = RefCell::default();
}

/// The blocks and biomes of a populate area, read by absolute coordinates.
struct Area<'a> {
    blocks: &'a [u32],
    biomes: &'a [u32],
    /// The area's lowest corner, X and Z.
    x0: i32,
    z0: i32,
    width: usize,
    min_y: i32,
    max_y: i32,
}

impl Area<'_> {
    #[inline(always)]
    fn index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let dx = usize::try_from(x - self.x0).ok()?;
        let dz = usize::try_from(z - self.z0).ok()?;
        let dy = usize::try_from(y - self.min_y).ok()?;
        (dx < self.width && dz < self.width && y <= self.max_y)
            .then_some((dy * self.width + dz) * self.width + dx)
    }

    #[inline(always)]
    fn block(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        self.index(x, y, z)
            .and_then(|i| self.blocks.get(i))
            .map(|&b| BlockId(b))
    }

    fn biome(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        let q = self.width / 4;
        let dx = usize::try_from(x - self.x0).ok()? / 4;
        let dz = usize::try_from(z - self.z0).ok()? / 4;
        let dy = usize::try_from(y - self.min_y).ok()? / 4;
        self.biomes.get((dy * q + dz) * q + dx).copied()
    }
}

/// One column of the chunk being dressed.
#[derive(Debug, Clone, Copy)]
struct Column {
    x: i32,
    z: i32,
    /// How richly it is dressed (0: bare), how wet it is (the climate's humidity, shifted by
    /// the provinces) and the factor on its dripstone tufts.
    rich: f64,
    wet: f64,
    drip: f64,
    /// Y of its ground's top block.
    ground: i32,
    /// Whether a forest grows above.
    forest: bool,
}

/// What a run of air holds already, so that nothing placed later cuts it.
#[derive(Debug, Clone, Copy)]
struct Taken {
    /// The highest block standing on the floor (the floor's Y if none).
    stand: i32,
    /// The lowest block hanging from the ceiling (the ceiling's Y if none).
    hang: i32,
}

impl Dressing {
    pub(super) fn new(
        options: &DressingOptions,
        seed: u64,
        resolver: &dyn Resolver,
        model: Arc<dyn WorldModel>,
        sources: Sources,
    ) -> soulgen_core::Result<Self> {
        let blocks = Blocks::new(resolver)?;
        let mut kinds = blocks::kinds(resolver)?;
        blocks.add_kinds(&mut kinds);
        for (name, properties) in NATURAL {
            kinds.add(block(resolver, name, properties)?, Spot::Rock, NATURAL_TAG);
        }
        let mut biomes = Vec::new();
        let mut mark = |name: &str, bits: u8| -> soulgen_core::Result<()> {
            let id = resolver.biome(&format!("minecraft:{name}"))?.0 as usize;
            if biomes.len() <= id {
                biomes.resize(id + 1, 0);
            }
            if let Some(b) = biomes.get_mut(id) {
                *b |= bits;
            }
            Ok(())
        };
        for (name, look) in CAVE_BIOMES {
            mark(name, look)?;
        }
        for name in FORESTS {
            mark(name, FOREST)?;
        }
        Ok(Self {
            seed,
            density: options.density,
            puddles: options.puddles,
            roots: options.root_ceilings,
            kinds,
            biomes,
            blocks,
            model,
            plan: sources.provinces,
            cathedrals: sources.cathedrals,
        })
    }

    #[inline(always)]
    fn class(&self, block: Option<BlockId>) -> Class {
        let Some(block) = block else {
            return Class::Other;
        };
        match self.kinds.spot(block) {
            Spot::Air => Class::Air,
            Spot::Rock if self.kinds.tag(block) == NATURAL_TAG => Class::Rock,
            Spot::Rock | Spot::Soil | Spot::Mud | Spot::Sand => Class::Firm,
            Spot::Plant | Spot::Log | Spot::Leaves | Spot::Decor => Class::Open,
            Spot::Water => Class::Water,
            Spot::Other => Class::Other,
        }
    }

    #[inline(always)]
    fn class_at(&self, area: &Area<'_>, x: i32, y: i32, z: i32) -> Class {
        self.class(area.block(x, y, z))
    }

    fn biome_bits(&self, biome: Option<u32>) -> u8 {
        biome
            .and_then(|b| self.biomes.get(b as usize))
            .copied()
            .unwrap_or(0)
    }

    /// How richly the caves at `(x, z)` are dressed: about `density` in the mean, regions
    /// from bare to twice as rich.
    fn richness(&self, x: i32, z: i32) -> f64 {
        let (fx, fz) = (f(x) / REGION_WAVE, f(z) / REGION_WAVE);
        let n = gradient2(self.seed ^ REGION, fx, fz)
            + 0.35 * gradient2(self.seed ^ REGION ^ 1, fx * 2.7, fz * 2.7);
        (self.density * (1.0 + 0.9 * n)).clamp(0.0, 2.0 * self.density)
    }

    /// A value in `[0, 1)` for the block `(x, y, z)` and `salt`.
    fn roll(&self, [x, y, z]: [i32; 3], salt: u64) -> f64 {
        hash::unit(mix64(
            self.seed ^ salt ^ lattice(x, PRIME_X) ^ lattice(y, PRIME_Y) ^ lattice(z, PRIME_Z),
        ))
    }

    fn noise(&self, salt: u64, [x, y, z]: [i32; 3], [across, high]: [f64; 2]) -> f64 {
        gradient3(self.seed ^ salt, f(x) / across, f(y) / high, f(z) / across)
    }

    /// Dresses the caves under the columns of `chunk`'s own chunk.
    fn dress(&self, chunk: &mut ChunkData<'_>) {
        BUFFERS.with_borrow_mut(|b| {
            b.places.clear();
            b.pools.clear();
            let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
            self.climate(b, x0, z0);
            if b.rich.iter().all(|&r| r <= 0.0) {
                return;
            }
            self.keep_off(b, x0, z0);
            let r = i32::try_from(chunk.radius).unwrap_or(0);
            let area = Area {
                blocks: &*chunk.blocks,
                biomes: &*chunk.biomes,
                x0: x0 - 16 * r,
                z0: z0 - 16 * r,
                width: chunk.width(),
                min_y: chunk.min_y,
                max_y: chunk.min_y + i32::try_from(chunk.height).unwrap_or(0) - 1,
            };
            for dz in 0..16 {
                for dx in 0..16 {
                    let i = usize::try_from(dz * 16 + dx).unwrap_or(0);
                    let [rich, wet, drip] =
                        [&b.rich, &b.wet, &b.drip].map(|v| v.get(i).copied().unwrap_or(0.0));
                    if rich > 0.0 {
                        self.column(&area, [x0 + dx, z0 + dz], [rich, wet, drip], b);
                    }
                }
            }
            self.close_pools(&area, b);
            let mut canvas = Canvas::new(chunk, &self.kinds).clipped([x0, z0, x0 + 15, z0 + 15]);
            for p in &b.places {
                let [x, y, z] = p.at;
                canvas.place(x, y, z, p.block, p.layer);
            }
        });
    }

    /// The boxes around the dripstone cathedrals near chunk `(x0, z0)` into the buffers: their
    /// columns close air another chunk's dressing may read, so the dressing keeps off them.
    fn keep_off(&self, b: &mut Buffers, x0: i32, z0: i32) {
        b.keep_off.clear();
        let Some((caverns, kind)) = &self.cathedrals else {
            return;
        };
        b.caverns.clear();
        let m = KEEP_OFF;
        let area = [x0 - m, z0 - m, x0 + 15 + m, z0 + 15 + m];
        caverns.caverns(self.model.as_ref(), area, &mut b.caverns);
        for s in &b.caverns {
            if s.cavern.kind == *kind {
                let [x0, y0, z0, x1, y1, z1] = s.shape.bounds();
                let r = KEEP_OFF_Y;
                b.keep_off
                    .push([x0 - m, y0 - r, z0 - m, x1 + m, y1 + r, z1 + m]);
            }
        }
    }

    /// The richness, humidity and dripstone factor of the chunk's columns into the buffers:
    /// the climate's humidity and the provinces' factors at the chunk's corners, interpolated.
    fn climate(&self, b: &mut Buffers, x0: i32, z0: i32) {
        let corners = [[x0, z0], [x0 + 16, z0], [x0, z0 + 16], [x0 + 16, z0 + 16]];
        let mut samples = [ColumnSample::default(); 4];
        self.model
            .sample(&corners, FieldSet::of(&[Field::Humidity]), &mut samples);
        let corner: [[f64; 3]; 4] = std::array::from_fn(|i| {
            let humidity = samples
                .get(i)
                .map_or(0.0, |s| f64::from(s.climate.humidity));
            let [rich, wet, drip] = corners
                .get(i)
                .map_or([1.0, 0.0, 1.0], |&[x, z]| self.provinces(x, z));
            [rich, humidity + wet, drip]
        });
        b.rich.clear();
        b.wet.clear();
        b.drip.clear();
        for dz in 0..16 {
            for dx in 0..16 {
                let (u, v) = (f(dx) / 16.0, f(dz) / 16.0);
                let [rich, wet, drip]: [f64; 3] = std::array::from_fn(|k| {
                    let top = corner[0][k] * (1.0 - u) + corner[1][k] * u;
                    let bottom = corner[2][k] * (1.0 - u) + corner[3][k] * u;
                    top * (1.0 - v) + bottom * v
                });
                b.wet.push(wet);
                b.drip.push(drip);
                b.rich.push(rich * self.richness(x0 + dx, z0 + dz));
            }
        }
    }

    /// The provinces' factor on richness, shift of humidity and factor on dripstone at
    /// `(x, z)`, by the share of each character and the provinces' strength.
    fn provinces(&self, x: i32, z: i32) -> [f64; 3] {
        let Some(plan) = &self.plan else {
            return [1.0, 0.0, 1.0];
        };
        let mix = plan.province(self.model.as_ref(), x, z);
        let mut sum = [0.0; 3];
        for (weight, factors) in mix.weights.iter().zip(CHARACTERS) {
            for (s, v) in sum.iter_mut().zip(factors) {
                *s += f64::from(*weight) * v;
            }
        }
        let strength = f64::from(mix.strength);
        [
            1.0 + strength * (sum[0] - 1.0),
            strength * sum[1],
            1.0 + strength * (sum[2] - 1.0),
        ]
    }

    /// Dresses every run of cave air in the column `(x, z)`.
    fn column(
        &self,
        area: &Area<'_>,
        [x, z]: [i32; 2],
        [rich, wet, drip]: [f64; 3],
        b: &mut Buffers,
    ) {
        let mut y = area.max_y;
        while y > area.min_y
            && matches!(
                self.class_at(area, x, y, z),
                Class::Air | Class::Open | Class::Water
            )
        {
            y -= 1;
        }
        let forest = self.biome_bits(area.biome(x, y + 1, z)) & FOREST != 0;
        let column = Column {
            x,
            z,
            rich,
            wet,
            drip,
            ground: y,
            forest,
        };
        // Walls on the chunk's edge whose cave lies beyond it are dressed from this side.
        let (ex, ez) = (x.rem_euclid(16), z.rem_euclid(16));
        let edge = [ex == 0, ez == 0, ex == 15, ez == 15];
        let on_edge = edge.iter().any(|&e| e);
        y -= 1;
        while y > area.min_y {
            let class = self.class_at(area, x, y, z);
            if class != Class::Air {
                if on_edge && class == Class::Rock && !kept_off(b, [x, y, z]) {
                    self.edge_wall(area, &column, y, edge, b);
                }
                y -= 1;
                continue;
            }
            let top = y;
            while y - 1 > area.min_y && self.class_at(area, x, y - 1, z) == Class::Air {
                y -= 1;
            }
            if !kept_off(b, [x, y, z]) && !kept_off(b, [x, top, z]) {
                self.run(area, &column, [y, top], b);
            }
            y -= 1;
        }
    }

    /// Dresses one run of air `bottom..=top` in a column: its floor, ceiling and walls.
    fn run(&self, area: &Area<'_>, c: &Column, [bottom, top]: [i32; 2], b: &mut Buffers) {
        let look = self.biome_bits(area.biome(c.x, bottom, c.z)) & !FOREST;
        if look == BARE {
            return;
        }
        let mut taken = Taken {
            stand: bottom - 1,
            hang: top + 1,
        };
        let floor = self.class_at(area, c.x, bottom - 1, c.z);
        let mut free = floor.solid();
        if floor == Class::Rock {
            free = self.floor(area, c, bottom, look, b);
        }
        if self.class_at(area, c.x, top + 1, c.z) == Class::Rock {
            taken = self.ceiling(area, c, [bottom, top], [look, u8::from(free)], b);
        }
        self.walls(area, c, (bottom, top, look), taken, b);
    }

    /// Dresses the floor under the air from `bottom` up; returns whether the floor stays free
    /// for a stalagmite.
    fn floor(&self, area: &Area<'_>, c: &Column, bottom: i32, look: u8, b: &mut Buffers) -> bool {
        let (x, z) = (c.x, c.z);
        let at = [x, bottom - 1, z];
        if look == DRIPSTONE {
            let q = self.noise(RIMSTONE, at, [5.5, 3.0]);
            if q > above(SHARES.rimstone * c.rich) {
                push(b, at, self.blocks.dripstone, Layer::Rock);
                if q > above(SHARES.rimstone_pools * c.rich) && self.puddles {
                    b.pools.push(at);
                    return false;
                }
                return true;
            }
        }
        let patch =
            self.noise(PATCH, at, PATCH_WAVE) + 0.35 * self.noise(PATCH ^ 1, at, [3.5, 3.0]);
        if patch <= PATCH_SPREAD * above(SHARES.patches * c.rich) {
            return true;
        }
        let roll = self.roll(at, ROLL);
        let below = self.class_at(area, x, bottom - 2, z);
        match self.material(at, c.wet, look, roll) {
            Material::Moss => {
                push(b, at, self.blocks.moss, Layer::Rock);
                if self.puddles && roll < 0.1 {
                    b.pools.push(at);
                    return false;
                }
                if roll > 0.55 {
                    push(b, [x, bottom, z], self.blocks.moss_carpet, Layer::Decor);
                    return false;
                }
            }
            Material::Clay => {
                push(b, at, self.blocks.clay, Layer::Rock);
                if below == Class::Rock && roll > 0.5 {
                    push(b, [x, bottom - 2, z], self.blocks.clay, Layer::Rock);
                }
                if self.puddles && roll < 0.05 {
                    b.pools.push(at);
                    return false;
                }
            }
            Material::Gravel => {
                if below.solid() {
                    push(b, at, self.blocks.gravel, Layer::Rock);
                }
            }
        }
        true
    }

    /// The floor material at `at`: moss where wet, gravel where dry, clay between.
    fn material(&self, at: [i32; 3], wet: f64, look: u8, roll: f64) -> Material {
        let k = self.noise(MATERIAL, at, MATERIAL_WAVE) + 0.7 * wet;
        if look == DRY {
            return Material::Gravel;
        }
        if k > 0.15 {
            Material::Moss
        } else if k > -0.3 && roll < 0.6 {
            Material::Clay
        } else {
            Material::Gravel
        }
    }

    /// Dresses the ceiling over the air `bottom..=top`, standing a stalagmite on the floor if
    /// `floor_free`; returns what the run holds then.
    fn ceiling(
        &self,
        area: &Area<'_>,
        c: &Column,
        [bottom, top]: [i32; 2],
        [look, floor_free]: [u8; 2],
        b: &mut Buffers,
    ) -> Taken {
        let (x, z) = (c.x, c.z);
        let at = [x, top + 1, z];
        let height = top - bottom + 1;
        let mut taken = Taken {
            stand: bottom - 1,
            hang: top + 1,
        };
        if let Some(hang) = self.roots(c, at, height, look, b) {
            taken.hang = hang;
            return taken;
        }
        if look == LUSH
            && let Some(hang) = self.garden(at, height, b)
        {
            taken.hang = hang;
            return taken;
        }
        let roll = self.roll(at, ROLL);
        let crack = look == DRIPSTONE && self.noise(CRACK, at, [15.0, 9.0]).abs() < 0.05;
        let share = c.drip
            * if look == DRIPSTONE {
                SHARES.dripstone_tufts
            } else {
                SHARES.tufts
            };
        let tuft = self.noise(TUFT, at, [10.0, 7.0]) > above(share * c.rich) && roll < 0.45;
        if (crack || tuft) && height >= 3 {
            let longest = if crack { 4 } else { 3 };
            let len = 1 + int(roll * 7.0) % longest.min(height - 2);
            if crack {
                push(b, at, self.blocks.dripstone, Layer::Rock);
            }
            self.drip(b, [x, top, z], len, 0);
            taken.hang = top - len + 1;
            let pair = self.roll(at, ROLL ^ 1);
            let room = height - len - 1;
            if floor_free == 1 && height <= TUFT_PAIR && room >= 1 && pair < 0.5 {
                let up = 1 + int(pair * 4.0) % room.min(2);
                self.drip(b, [x, bottom, z], up, 1);
                taken.stand = bottom + up - 1;
            }
            return taken;
        }
        let speckle = (1.0 + self.noise(LICHEN_PATCH, at, [14.0, 9.0])).max(0.0);
        let chance = LICHEN * c.rich * (0.6 + 0.6 * c.wet.max(0.0)) * speckle;
        if self.roll(at, ROLL ^ 2) < chance {
            push(b, [x, top, z], self.blocks.lichen[0], Layer::Decor);
            taken.hang = top;
        } else if (c.wet < DRY_HUMIDITY || look == DRY)
            && self.roll(at, ROLL ^ 3) < COBWEB * c.rich
            && self.corner(area, [x, top, z])
        {
            push(b, [x, top, z], self.blocks.cobweb, Layer::Decor);
            taken.hang = top;
        }
        taken
    }

    /// A root ceiling at `at` under a forest: rooted dirt and hanging roots. Returns the
    /// lowest block it hangs down to.
    fn roots(
        &self,
        c: &Column,
        at: [i32; 3],
        height: i32,
        look: u8,
        b: &mut Buffers,
    ) -> Option<i32> {
        let depth = c.ground - at[1];
        if !self.roots || !c.forest || look == DRY || depth > ROOT_DEPTH {
            return None;
        }
        let near = 1.0 - f(depth) / f(ROOT_DEPTH);
        if self.noise(ROOTS, at, [7.0, 5.0]) <= 0.15 - 0.3 * near {
            return None;
        }
        push(b, at, self.blocks.rooted_dirt, Layer::Root);
        if height >= 2 && self.roll(at, ROLL) < 0.6 {
            push(
                b,
                [at[0], at[1] - 1, at[2]],
                self.blocks.hanging_roots,
                Layer::Decor,
            );
            return Some(at[1] - 1);
        }
        Some(at[1])
    }

    /// A hanging garden on a lush cave's ceiling at `at`: moss, curtains of cave vines and
    /// spore blossoms. Returns the lowest block it hangs down to.
    fn garden(&self, at: [i32; 3], height: i32, b: &mut Buffers) -> Option<i32> {
        if self.noise(GARDEN, at, [9.0, 6.0]) <= 0.15 {
            return None;
        }
        let [x, y, z] = at;
        push(b, at, self.blocks.moss, Layer::Rock);
        let roll = self.roll(at, ROLL);
        if roll < 0.3 && height >= 4 {
            let len = 1 + int(self.roll(at, ROLL ^ 4) * 64.0) % (height - 3).min(LONGEST_CURTAIN);
            let berries = usize::from(self.roll(at, ROLL ^ 5) < 0.4);
            let vines = self.blocks.vines[berries];
            for d in 1..=len {
                let part = vines[usize::from(d == len)];
                push(b, [x, y - d, z], part, Layer::Decor);
            }
            return Some(y - len);
        }
        if roll < 0.36 {
            push(b, [x, y - 1, z], self.blocks.spore_blossom, Layer::Decor);
            return Some(y - 1);
        }
        Some(y)
    }

    /// Pointed dripstone `len` blocks long from `at`, hanging down (`direction` 0) or standing
    /// up (1): its base at `at`, its tip at the far end.
    fn drip(&self, b: &mut Buffers, [x, y, z]: [i32; 3], len: i32, direction: usize) {
        let Some(drips) = self.blocks.drips.get(direction) else {
            return;
        };
        let step = if direction == 0 { -1 } else { 1 };
        for i in 0..len {
            let thickness = match len - 1 - i {
                0 => 0,
                1 => 1,
                _ if i == 0 => 3,
                _ => 2,
            };
            push(b, [x, y + i * step, z], drips[thickness], Layer::Decor);
        }
    }

    /// Whether the air at `(x, y, z)` lies in a corner: two of its sides are closed.
    fn corner(&self, area: &Area<'_>, [x, y, z]: [i32; 3]) -> bool {
        DIRS.iter()
            .filter(|[dx, dz]| !self.class_at(area, x + dx, y, z + dz).open())
            .count()
            >= 2
    }

    /// Dresses the walls beside the air `bottom..=top`: flowstone streaks on the walls of
    /// this chunk, glow lichen on any between what stands and what hangs.
    fn walls(
        &self,
        area: &Area<'_>,
        c: &Column,
        (bottom, top, look): (i32, i32, u8),
        taken: Taken,
        b: &mut Buffers,
    ) {
        for y in bottom..=top {
            for (side, [dx, dz]) in DIRS.iter().enumerate() {
                let (nx, nz) = (c.x + dx, c.z + dz);
                let class = self.class_at(area, nx, y, nz);
                let inside = nx >> 4 == c.x >> 4 && nz >> 4 == c.z >> 4;
                if inside && class == Class::Rock && self.streak(b, [nx, y, nz], look) {
                    push(b, [nx, y, nz], self.blocks.calcite, Layer::Rock);
                    continue;
                }
                // Lichen holds on solid walls, not on floors (which may turn into a pool).
                if class.solid()
                    && !self.class_at(area, nx, y + 1, nz).open()
                    && y > taken.stand
                    && y < taken.hang
                    && self.roll([c.x, y, c.z], ROLL ^ 6) < WALL_LICHEN * c.rich
                {
                    // DIRS run north, east, south, west, as the lichen's faces after `up`.
                    push(b, [c.x, y, c.z], self.blocks.lichen[side + 1], Layer::Decor);
                    break;
                }
            }
        }
    }

    /// Dresses the rock at `(x, y, z)` on the chunk's `edge` (west, north, east, south) where
    /// a cave beyond the chunk lies beside it.
    fn edge_wall(&self, area: &Area<'_>, c: &Column, y: i32, edge: [bool; 4], b: &mut Buffers) {
        let (x, z) = (c.x, c.z);
        let beyond = [[-1, 0], [0, -1], [1, 0], [0, 1]];
        let open = edge
            .iter()
            .zip(beyond)
            .any(|(&e, [dx, dz])| e && self.class_at(area, x + dx, y, z + dz).open());
        if open {
            let look = self.biome_bits(area.biome(x, y, z)) & !FOREST;
            if look != BARE && self.streak(b, [x, y, z], look) {
                push(b, [x, y, z], self.blocks.calcite, Layer::Rock);
            }
        }
    }

    /// Whether the wall block `at` of this chunk is part of a flowstone streak: vertical
    /// streaks in wet caves, from the richness and humidity of its own column.
    fn streak(&self, b: &Buffers, [x, y, z]: [i32; 3], look: u8) -> bool {
        let i = usize::try_from((z & 15) * 16 + (x & 15)).unwrap_or(0);
        let (rich, wet) = (
            b.rich.get(i).copied().unwrap_or(0.0),
            b.wet.get(i).copied().unwrap_or(0.0),
        );
        if rich <= 0.0 || wet < DRY_HUMIDITY || look == DRY || look == BARE {
            return false;
        }
        let share = SHARES.streaks * rich * (1.0 + wet).min(1.5);
        gradient2(self.seed ^ STREAK, f(x) / 1.7, f(z) / 1.7) > above(share)
            && gradient2(self.seed ^ BAND, f(x + 3 * z) / 5.0, f(y) / 9.0) > -0.1
    }

    /// Turns the pool candidates closed on all sides into water: below them solid ground,
    /// beside them solid ground, water or other candidates (which stay rock if they fail).
    fn close_pools(&self, area: &Area<'_>, b: &mut Buffers) {
        b.pools.sort_unstable();
        for &[x, y, z] in &b.pools {
            let closed = self.class_at(area, x, y - 1, z).solid()
                && self.class_at(area, x, y + 1, z) == Class::Air
                && DIRS.iter().all(|[dx, dz]| {
                    let n = [x + dx, y, z + dz];
                    let side = self.class_at(area, n[0], n[1], n[2]);
                    // Water beside: another chunk's pool where this one saw rock.
                    b.pools.binary_search(&n).is_ok() || side.solid() || side == Class::Water
                });
            if closed {
                b.places.push(Place {
                    at: [x, y, z],
                    block: self.blocks.water,
                    layer: Layer::Fill,
                });
            }
        }
    }
}

impl Hook for Dressing {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        self.dress(chunk);
    }
}

/// Whether `(x, y, z)` lies in a box the dressing keeps off.
fn kept_off(b: &Buffers, [x, y, z]: [i32; 3]) -> bool {
    b.keep_off.iter().any(|&[x0, y0, z0, x1, y1, z1]| {
        (x0..=x1).contains(&x) && (y0..=y1).contains(&y) && (z0..=z1).contains(&z)
    })
}

fn push(b: &mut Buffers, at: [i32; 3], block: BlockId, layer: Layer) {
    b.places.push(Place { at, block, layer });
}

/// The value 3D gradient noise lies above at a `share` of the places (`0..=0.5`): its
/// measured quantiles, interpolated.
fn above(share: f64) -> f64 {
    const QUANTILES: [(f64, f64); 7] = [
        (0.0, 1.0),
        (0.01, 0.59),
        (0.02, 0.536),
        (0.05, 0.449),
        (0.1, 0.356),
        (0.2, 0.243),
        (0.5, 0.0),
    ];
    let share = share.clamp(0.0, 0.5);
    QUANTILES
        .windows(2)
        .find_map(|pair| match *pair {
            [(s0, v0), (s1, v1)] if share <= s1 => Some(v0 + (v1 - v0) * (share - s0) / (s1 - s0)),
            _ => None,
        })
        .unwrap_or(0.0)
}

/// A small whole number from a value in `[0, 64)`.
#[expect(clippy::cast_possible_truncation, reason = "a small value")]
fn int(v: f64) -> i32 {
    v as i32
}
