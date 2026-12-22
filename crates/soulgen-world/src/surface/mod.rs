//! Surface: what SoulGen paints over the built-in surface rules, right after them in the same
//! step (`docs/ARCHITECTURE.md`, "Who does what"): beaches where the land meets the sea low
//! and gently, bare layered rock on steep slopes and cliffs, beds of gravel, sand, clay or mud
//! under rivers and lakes, and patches of them on river banks, red sand on the flats of badlands.
//! Inside every biome, the ground of its patches ([`patches`]): heath, moss, salt flats, snow
//! drifts and frozen ponds. Where the landscape turns spectacular, the wonder surfaces
//! ([`materials`]): vivid strata, glacier tongues, basalt coasts and the rock of the wonders.
//!
//! The hook reads the chunk's blocks as the built-in steps left them (the ground's top, water
//! above it, slopes between columns) and the world model's fields on the terrain's 4-block
//! lattice (coast distance, climate, rivers and their levels). It replaces only the soil, sand
//! and stone the built-in rules laid at the surface, so every biome keeps its own blocks
//! (mycelium, mud, terracotta, snow, ...) and every block it had.

mod beach;
mod materials;
mod palette;
mod patches;
mod rifts;
#[cfg(test)]
mod tests;

pub(crate) use self::materials::Materials;
pub use self::materials::MaterialsConfig;
pub(crate) use self::patches::{Kind, Patch, Patches};
pub use self::patches::{PatchOptions, PatchesConfig};

use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::{Field, WorldModel};
use soulgen_core::hook::{Hook, Step};
use soulgen_core::pos::ChunkPos;
use soulgen_core::scratch::{ColumnOwner, LATTICE_FIELDS};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::gradient::gradient2;
use soulgen_noise::hash;

use self::materials::{Near, Strata};
use self::palette::{Blocks, Rock};
use crate::climate::VALLEY;
use crate::model::Model;
use crate::terrain::{self, HEIGHT, LATTICE_SHIFT, RIVER, WATER_LEVEL};

soulgen_config::options! {
    /// The surface: beaches along the coasts, bare rock on steep slopes and cliffs, beds and
    /// banks of rivers and lakes. SoulGen paints them over the biomes' own surface, which
    /// stays everywhere else.
    pub struct SurfaceConfig {
        /// Whether coasts get beaches: sand, gravel in cold climates, where the land meets the
        /// sea low and gently.
        pub beaches: bool = true;
        /// How far beaches reach inland at most, in blocks; it varies along the coast.
        pub beach_width_blocks: u32 = 32, 4..=96;
        /// How high above the sea beaches reach at most, in blocks: steeper coasts get
        /// narrower beaches, and none where they would be thinner than 3 blocks.
        pub beach_height_blocks: u32 = 3, 1..=8;
        /// Height of the tallest dunes behind the strand of sandy beaches, blocks; they vary
        /// along the coast. 0 leaves beaches flat.
        pub dune_blocks: u32 = 4, 0..=8;
        /// About the share of the strand right at the sea's level that holds shallow tide
        /// pools with ragged rims.
        pub tide_pools: f64 = 0.15, 0.0..=0.6;
        /// Whether the beach biome's ground behind the beach frays from sand into grass and
        /// coarse dirt, as the land takes over, instead of staying sand up to the neighbouring
        /// biome's edge; hot dry coasts keep their sand.
        pub backshore: bool = true;
        /// Whether the ground closes over ravines and caves that open at the sea's level in low
        /// land by the coast: full of water, they look like rivers that never reach the sea.
        pub close_flooded_rifts: bool = true;
        /// The slope from which the ground shows bare rock instead of soil, in blocks of rise
        /// per block (1 is 45°, 1.7 is 60°); it varies a little, so rock fades in patches.
        pub rock_slope: f64 = 1.2, 0.5..=4.0;
        /// Whether bare rock shows natural layers (andesite, tuff, diorite, granite; calcite
        /// and packed ice where cold, sandstone in deserts) rather than plain stone.
        pub strata: bool = true;
        /// Whether the beds of rivers and lakes get gravel, sand, clay or mud.
        pub beds: bool = true;
        /// Whether river banks get patches of sand, gravel or mud by the water.
        pub banks: bool = true;
        /// Whether the green ground rivers bring into deserts frays at its edge: grass thins
        /// out into coarse dirt and sand, with tufts of grass beyond, instead of a sharp line.
        pub river_rims: bool = true;
        /// About the share of the badlands' ground that is red sand: their flats, washes and
        /// shores, as below Vanilla's terracotta bands; slopes and cliffs show the bands. 0
        /// leaves the bands everywhere.
        pub badlands_sand: f64 = 0.35, 0.0..=0.9;
        /// Patches of variety inside every biome.
        pub patches: PatchesConfig = PatchesConfig::default();
        /// Wonder surfaces: vivid strata, glacier tongues, basalt coasts, the wonders' rock.
        pub materials: MaterialsConfig = MaterialsConfig::default();
    }
}

impl Section for SurfaceConfig {
    const NAME: &'static str = "surface";

    fn rules(&self, _: &mut Problems) {}
}

/// Columns of a chunk.
const COLUMNS: usize = 16 * 16;
/// No ground found in a column.
const NONE: i32 = i32::MIN;
/// Lattice points per chunk side, including the far edge: the terrain's 4-block lattice.
const SIDE: usize = 5;
/// Indices of the lattice fields the hook reads in [`terrain::FIELDS`].
const TEMPERATURE: usize = 1;
const HUMIDITY: usize = 2;
const CONTINENTALNESS: usize = 3;
const RIDGES: usize = 5;
const _: () = assert!(
    matches!(terrain::FIELDS[TEMPERATURE], Field::Temperature)
        && matches!(terrain::FIELDS[HUMIDITY], Field::Humidity)
        && matches!(terrain::FIELDS[CONTINENTALNESS], Field::Continentalness)
        && matches!(terrain::FIELDS[RIDGES], Field::Ridges)
);

/// Below this temperature beaches are gravel and rock is the cold kind: Vanilla's two coldest
/// temperature levels (snowy and taiga biomes).
const COLD: f32 = -0.45;
/// Above this temperature and below [`DRY`] humidity, rock is sandstone: deserts.
const HOT: f32 = 0.55;
/// See [`HOT`].
const DRY: f32 = 0.1;
/// Above this temperature and humidity, beds and banks are mud: swamps, jungles.
const WARM_HUMID: (f32, f32) = (0.2, 0.3);
/// Blocks above the sea from which rock is the cold kind (calcite, ice) in any climate.
const ALPINE_BLOCKS: i32 = 110;
/// Blocks a column's top lies above the model's ground where a sculpture makes it.
const SCULPTED_BLOCKS: f32 = 24.0;
/// Water this many blocks above the sea runs fast: its bed is gravel.
const MOUNTAIN_WATER_BLOCKS: f32 = 40.0;

/// How much the rock slope varies, in blocks per block.
const ROCK_VARIATION: f64 = 0.5;
/// Size of the patches the rock slope varies in, blocks (large, small).
const ROCK_PATCH_BLOCKS: (f64, f64) = (20.0, 5.0);
/// Ground less than this many blocks above the water stays soil on steep slopes.
const WATERLINE_BLOCKS: f32 = 1.0;
/// Ground up to this many blocks above the water of a neighbouring column stays soil on steep
/// slopes, where firefly bushes and sugar cane grow.
const SHORE_BLOCKS: i32 = 2;
/// The most blocks of soil and stone rock replaces down from a column's top.
const ROCK_DEPTH: i32 = 12;
/// Thickness of a layer of rock, blocks.
const LAYER_BLOCKS: f64 = 3.0;
/// How far layers tilt and bend, blocks up and down (broad, local).
const LAYER_TILT_BLOCKS: (f64, f64) = (8.0, 1.5);
/// Size of the tilts of [`LAYER_TILT_BLOCKS`], blocks.
const LAYER_TILT_SCALE: (f64, f64) = (160.0, 28.0);

/// Beaches narrower than this get none.
const MIN_BEACH_BLOCKS: f32 = 3.0;
/// Share of `along` (the beach noise, `0..=1`) below which coasts keep their soil down to the
/// water, where firefly bushes and sugar cane grow.
const SOIL_COAST: f64 = 0.3;
/// Blocks along the coast over which beaches change width and height.
const BEACH_SCALE_BLOCKS: f64 = 192.0;
/// How far a beach's inland edge frays, blocks.
const BEACH_FRAY_BLOCKS: f64 = 4.0;
/// How far up a river's banks a beach reaches ([`Field::River`]): the middle and how far it
/// swings, and the size of the clumps it frays in, blocks (large, small).
const BEACH_RIVER: (f64, f64) = (0.5, 0.75);
const BEACH_RIVER_BLOCKS: (f64, f64) = (13.0, 4.0);
/// Blocks of sand (or gravel) on a beach; sandstone below.
const BEACH_DEPTH: i32 = 3;
/// Size of the patches of the other material on beaches, beds and banks, blocks.
const PATCH_BLOCKS: f64 = 12.0;

/// Blocks of material a bed gets.
const BED_DEPTH: i32 = 2;
/// [`Field::River`] from which a column counts as part of a river (bed or bank).
const RIVER_MIN: f32 = 0.05;
/// [`Field::River`] from which banks get patches, and where they cover all.
const BANK_RIVER: (f32, f32) = (0.35, 0.9);
/// How high above the water a bank's patches reach, blocks.
const BANK_HEIGHT_BLOCKS: f32 = 2.0;
/// Size of the patches on banks, blocks (large, small).
const BANK_PATCH_BLOCKS: (f64, f64) = (9.0, 3.0);
/// How far out the rim of a river in a hot climate reaches, as a multiple of
/// [`VALLEY`]: the river biome lies where the ridges input is below it.
const RIM_REACH: f32 = 2.5;
/// How strongly the clumps' noise moves the rim's edge, in units of [`VALLEY`].
const RIM_NOISE: f32 = 1.6;
/// How far on the dry side of the edge coarse dirt lies (beyond it sand), in units of
/// [`VALLEY`], and the share of single tufts of grass there.
const RIM_COARSE: f32 = 0.35;
const RIM_TUFTS: f64 = 0.08;
/// Size of the clumps of grass and sand in a river's rim, blocks (large, small).
const RIM_CLUMP_BLOCKS: (f64, f64) = (7.0, 2.5);

/// Share of a patch's edge columns that get its ground; towards the core all do.
const PATCH_EDGE: f64 = 0.35;
/// Size of the clumps of podzol, coarse and rooted dirt in heath, blocks.
const HEATH_CLUMP_BLOCKS: f64 = 7.0;
/// The steepest ground salt flats lie on, in blocks of rise per block.
const SALT_SLOPE: f32 = 0.2;
/// Size of the polygons the cracks of salt flats draw, blocks, and the cracks' width in noise.
const SALT_CRACKS: (f64, f64) = (6.0, 0.07);
/// Size of the sheets of water on salt flats, of the frozen ponds in snow and of pools, blocks.
const POND_BLOCKS: f64 = 9.0;
/// Noise above which salt flats get a sheet of water, snow a frozen pond and pools water, in
/// their cores.
const POND_NOISE: f64 = 0.4;
/// Size of the washes of red sand in badlands, blocks (the detail octave is
/// [`patches::DETAIL`] times smaller, as in patches, so [`patches::threshold`] holds).
const WASH_BLOCKS: f64 = 80.0;
/// The steepest ground red sand lies on at a wash's edge, and how much steeper towards its core,
/// in blocks of rise per block.
const WASH_SLOPE: (f32, f32) = (0.3, 0.6);
/// How far above its threshold the wash noise reaches a wash's core.
const WASH_CORE: f64 = 0.25;
/// The badlands, whose terracotta gets red sand.
const BADLANDS: [&str; 3] = [
    "minecraft:badlands",
    "minecraft:wooded_badlands",
    "minecraft:eroded_badlands",
];
/// The index of wooded badlands in [`BADLANDS`]: their high ground is soil, which gets red sand
/// too.
const WOODED: usize = 1;

/// Salt of the draws of [`SurfaceHook::marsh`].
const MARSH: u64 = 0x6d61;

/// Paints beaches, rock, beds and banks after the built-in surface rules.
#[derive(Debug)]
pub(crate) struct SurfaceHook {
    model: Arc<Model>,
    owner: ColumnOwner,
    config: SurfaceConfig,
    sea_level: i32,
    blocks: Blocks,
    seeds: Seeds,
    patches: Option<Arc<Patches>>,
    materials: Option<Materials>,
    /// The ids of [`BADLANDS`].
    badlands: [u32; BADLANDS.len()],
    /// The ids of the river and the desert, whose meeting [`SurfaceHook::rim`] frays.
    rim_biomes: [u32; 2],
    /// The wash noise's threshold for [`SurfaceConfig::badlands_sand`].
    wash_threshold: f64,
    /// The ids of the beach and the snowy beach, whose built-in sand the back shore frays.
    beach_biomes: [u32; 2],
    /// The tide pool noise's threshold for [`SurfaceConfig::tide_pools`]; 1 without pools.
    tide_threshold: f64,
}

/// The seeds of the hook's noises.
#[derive(Debug)]
struct Seeds {
    rock: [u64; 2],
    layers: u64,
    tilt: [u64; 2],
    beach: [u64; 4],
    dunes: [u64; 2],
    patches: u64,
    bank: [u64; 2],
    rim: [u64; 2],
    variety: [u64; 3],
    wash: [u64; 2],
}

/// What the hook knows about one column.
#[derive(Debug, Clone, Copy)]
struct Column {
    /// Block X and Z.
    x: i32,
    z: i32,
    /// X and Z in the chunk.
    lx: usize,
    lz: usize,
    /// Y of the ground's highest block.
    top: i32,
    /// Rise per block towards the steepest neighbour.
    slope: f32,
    /// How many blocks the ground falls to its lowest neighbour: what a slope shows of its side.
    drop: i32,
    /// Y of the highest water surface over a neighbouring column (`NONE` without one).
    shore: i32,
    /// The lattice fields at the column ([`terrain::FIELDS`]).
    fields: [f32; LATTICE_FIELDS],
}

impl SurfaceHook {
    /// The hook of `model` with `config`, sharing the per-thread lattice of `owner` with the
    /// terrain's density functions, painting the ground of `patches`.
    pub(crate) fn new(
        model: &Arc<Model>,
        owner: ColumnOwner,
        config: SurfaceConfig,
        seed: WorldSeed,
        resolver: &dyn Resolver,
        patches: Option<Arc<Patches>>,
    ) -> soulgen_core::Result<Self> {
        let part = |name: &str| seed.derive(&format!("surface.{name}"));
        let mut badlands = [0; BADLANDS.len()];
        for (id, name) in badlands.iter_mut().zip(BADLANDS) {
            *id = resolver.biome(name)?.0;
        }
        let rim_biomes = [
            resolver.biome("minecraft:river")?.0,
            resolver.biome("minecraft:desert")?.0,
        ];
        let beach_biomes = [
            resolver.biome("minecraft:beach")?.0,
            resolver.biome("minecraft:snowy_beach")?.0,
        ];
        let tide_threshold = if config.tide_pools > 0.0 {
            patches::threshold(config.tide_pools)
        } else {
            1.0
        };
        Ok(Self {
            rim_biomes,
            beach_biomes,
            tide_threshold,
            wash_threshold: patches::threshold(config.badlands_sand),
            model: Arc::clone(model),
            owner,
            config,
            sea_level: model.sea_level(),
            blocks: Blocks::new(resolver)?,
            seeds: Seeds {
                rock: [part("rock"), part("rock.detail")],
                layers: part("layers"),
                tilt: [part("tilt"), part("tilt.detail")],
                beach: [
                    part("beach"),
                    part("beach.fray"),
                    part("beach.pools"),
                    part("beach.backshore"),
                ],
                dunes: [part("dunes"), part("dunes.region")],
                patches: part("patches"),
                bank: [part("bank"), part("bank.detail")],
                rim: [part("rim"), part("rim.detail")],
                variety: [
                    part("variety"),
                    part("variety.ponds"),
                    part("variety.cracks"),
                ],
                wash: [part("wash"), part("wash.detail")],
            },
            patches,
            materials: None,
            badlands,
        })
    }

    /// The hook, painting the wonder surfaces of `materials` too.
    pub(crate) fn with_materials(self, materials: Option<Materials>) -> Self {
        Self { materials, ..self }
    }

    /// The lattice fields of the chunk at `pos`: `SIDE × SIDE` points, X fastest.
    fn lattice(&self, pos: ChunkPos) -> [[f32; LATTICE_FIELDS]; SIDE * SIDE] {
        let (i0, j0) = (pos.x << 4 >> LATTICE_SHIFT, pos.z << 4 >> LATTICE_SHIFT);
        let mut out = [[0.0; LATTICE_FIELDS]; SIDE * SIDE];
        for (k, o) in (0..).zip(out.iter_mut()) {
            *o = terrain::lattice_point(&self.model, self.owner, [i0 + k % 5, j0 + k / 5]);
        }
        out
    }

    /// The highest non-air block of every column (`NONE` without one) and the Y of the water
    /// surface right above it (`NONE` without water). Scans the chunk layer by layer down from `start` (where the terrain
    /// and its water end: from the chunk's top if that layer is not empty), skipping empty
    /// layers.
    fn ground(&self, chunk: &ChunkData<'_>, start: i32) -> ([i32; COLUMNS], [i32; COLUMNS]) {
        let (air, water) = (self.blocks.air.0, self.blocks.water.0);
        let mut tops = [NONE; COLUMNS];
        let mut wet = [NONE; COLUMNS];
        let mut left = COLUMNS;
        let height = i32::try_from(chunk.height).unwrap_or(0);
        let layers = chunk.blocks.as_chunks::<COLUMNS>().0;
        let empty = usize::try_from(start - chunk.min_y)
            .ok()
            .and_then(|i| layers.get(i))
            .is_some_and(|layer| layer.iter().all(|&b| b == air));
        let end = if empty {
            start + 1
        } else {
            chunk.min_y + height
        };
        for (y, layer) in (chunk.min_y..end).zip(layers).rev() {
            if layer.iter().all(|&b| b == air) {
                wet.fill(NONE);
                continue;
            }
            for ((&b, top), wet) in layer.iter().zip(&mut tops).zip(&mut wet) {
                if *top != NONE {
                    continue;
                }
                if b == water {
                    if *wet == NONE {
                        *wet = y;
                    }
                } else if b == air {
                    *wet = NONE;
                } else {
                    *top = y;
                    left -= 1;
                }
            }
            if left == 0 {
                break;
            }
        }
        (tops, wet)
    }

    /// Bare layered rock on a steep column; whether it is one. The ground right at the water
    /// stays soil, where sugar cane grows.
    fn rock(&self, chunk: &mut ChunkData<'_>, c: &Column, near: &Near) -> bool {
        if crate::as_f32(c.top) < c.fields[WATER_LEVEL] + WATERLINE_BLOCKS
            || c.top <= c.shore + SHORE_BLOCKS
        {
            return false;
        }
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let variation =
            0.6 * gradient2(
                self.seeds.rock[0],
                x / ROCK_PATCH_BLOCKS.0,
                z / ROCK_PATCH_BLOCKS.0,
            ) + 0.4
                * gradient2(
                    self.seeds.rock[1],
                    x / ROCK_PATCH_BLOCKS.1,
                    z / ROCK_PATCH_BLOCKS.1,
                );
        if f64::from(c.slope) + ROCK_VARIATION * variation < self.config.rock_slope {
            return false;
        }
        let rock = self.rock_kind(c);
        let tilt = LAYER_TILT_BLOCKS.0
            * gradient2(
                self.seeds.tilt[0],
                x / LAYER_TILT_SCALE.0,
                z / LAYER_TILT_SCALE.0,
            )
            + LAYER_TILT_BLOCKS.1
                * gradient2(
                    self.seeds.tilt[1],
                    x / LAYER_TILT_SCALE.1,
                    z / LAYER_TILT_SCALE.1,
                );
        let strata: Option<(&Materials, Strata)> = self
            .materials
            .as_ref()
            .filter(|_| self.config.strata)
            .and_then(|m| Some((m, m.strata(c, rock, near)?)));
        let exposed = c.drop.max(1);
        for depth in 0..ROCK_DEPTH {
            let y = c.top - depth;
            let Some(block) = chunk.get(c.lx, y, c.lz) else {
                break;
            };
            if !(self.blocks.is_soil(block) || depth <= exposed && self.blocks.rock_covers(block)) {
                break;
            }
            let layer = if let Some((m, strata)) = strata {
                m.layer(strata, c, y, tilt)
            } else {
                let band = floor((f64::from(y) + tilt) / LAYER_BLOCKS);
                self.blocks
                    .rock(rock, self.config.strata, self.seeds.layers, band)
            };
            chunk.set(c.lx, y, c.lz, layer);
        }
        true
    }

    /// The kind of rock of a column: cold where the climate is cold or the mountains high, of
    /// deserts where it is hot and dry.
    fn rock_kind(&self, c: &Column) -> Rock {
        let (t, h) = (c.fields[TEMPERATURE], c.fields[HUMIDITY]);
        // A sculpture high over the ground (a floating island, an arch) has the rock of the
        // ground below, not of a mountain as high.
        let top = crate::as_f32(c.top);
        let ground = if top > c.fields[HEIGHT] + SCULPTED_BLOCKS {
            c.fields[HEIGHT]
        } else {
            top
        };
        if t < COLD || ground - crate::as_f32(self.sea_level) >= crate::as_f32(ALPINE_BLOCKS) {
            Rock::Cold
        } else if t > HOT && h < DRY {
            Rock::Hot
        } else {
            Rock::Temperate
        }
    }

    /// The bed of a river or lake under a column with water above (the sea's floor stays).
    fn bed(&self, chunk: &mut ChunkData<'_>, c: &Column) {
        let (level, river) = (c.fields[WATER_LEVEL], c.fields[RIVER]);
        if !self.config.beds || river < RIVER_MIN && level < crate::as_f32(self.sea_level) + 0.5 {
            return;
        }
        let patch = self.patch(c);
        let (t, h) = (c.fields[TEMPERATURE], c.fields[HUMIDITY]);
        let fast = level - crate::as_f32(self.sea_level) > MOUNTAIN_WATER_BLOCKS || c.slope > 1.0;
        let bed = if t < COLD || fast {
            if patch > 0.55 {
                self.blocks.sand
            } else {
                self.blocks.gravel
            }
        } else if t > WARM_HUMID.0 && h > WARM_HUMID.1 {
            match patch {
                p if p > 0.5 => self.blocks.clay,
                p if p < -0.55 => self.blocks.sand,
                _ => self.blocks.mud,
            }
        } else {
            match patch {
                p if p > 0.45 => self.blocks.clay,
                p if p < -0.3 => self.blocks.gravel,
                _ => self.blocks.sand,
            }
        };
        self.cover(chunk, c, BED_DEPTH, |_| bed, |b| self.blocks.bed_covers(b));
    }

    /// Patches of sand, gravel or mud on a river bank just above the water; soil stays between
    /// them, where sugar cane and firefly bushes grow. Whether the column got one.
    fn bank(&self, chunk: &mut ChunkData<'_>, c: &Column) -> bool {
        let (level, river) = (c.fields[WATER_LEVEL], c.fields[RIVER]);
        let above = crate::as_f32(c.top + 1) - level;
        if !self.config.banks
            || river < BANK_RIVER.0
            || !(-0.5..=BANK_HEIGHT_BLOCKS).contains(&above)
        {
            return false;
        }
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let noise =
            0.6 * gradient2(
                self.seeds.bank[0],
                x / BANK_PATCH_BLOCKS.0,
                z / BANK_PATCH_BLOCKS.0,
            ) + 0.4
                * gradient2(
                    self.seeds.bank[1],
                    x / BANK_PATCH_BLOCKS.1,
                    z / BANK_PATCH_BLOCKS.1,
                );
        let near = ((river - BANK_RIVER.0) / (BANK_RIVER.1 - BANK_RIVER.0)).clamp(0.0, 1.0);
        if crate::to_f32(noise) < 0.7 - 0.6 * near {
            return false;
        }
        let (t, h) = (c.fields[TEMPERATURE], c.fields[HUMIDITY]);
        let bank = if t < COLD {
            self.blocks.gravel
        } else if t > WARM_HUMID.0 && h > WARM_HUMID.1 {
            self.blocks.mud
        } else if self.patch(c) > 0.3 {
            self.blocks.gravel
        } else {
            self.blocks.sand
        };
        self.cover(chunk, c, 2, |_| bank, |b| self.blocks.is_soil(b));
        true
    }

    /// The edge of the green ground along a river in a hot climate (Vanilla's river biome
    /// lays grass, the desert sand): clumps of grass, coarse dirt and sand on both sides of the
    /// river biome's edge, so the green frays out instead of ending in a line.
    fn rim(&self, chunk: &mut ChunkData<'_>, c: &Column) {
        if !self.config.river_rims
            || c.fields[TEMPERATURE] <= HOT
            || c.fields[RIVER] <= 0.0
            || c.fields[RIDGES].abs() > RIM_REACH * VALLEY
        {
            return;
        }
        let b = &self.blocks;
        let Some(top) = chunk.get(c.lx, c.top, c.lz) else {
            return;
        };
        if top != b.sand && !b.is_soil(top)
            || !biome(chunk, c.lx, c.top, c.lz).is_some_and(|id| self.rim_biomes.contains(&id))
        {
            return;
        }
        // From the river biome's middle (1) through its edge (0) out into the desert.
        let inside = 1.0 - c.fields[RIDGES].abs() / VALLEY;
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let [large, small] = self.seeds.rim;
        let clumps = 0.65 * gradient2(large, x / RIM_CLUMP_BLOCKS.0, z / RIM_CLUMP_BLOCKS.0)
            + 0.35 * gradient2(small, x / RIM_CLUMP_BLOCKS.1, z / RIM_CLUMP_BLOCKS.1);
        let v = inside + RIM_NOISE * crate::to_f32(clumps);
        let tuft = hash::unit(hash::at2(large, c.x, c.z)) < RIM_TUFTS;
        if v > 0.0 || v > -RIM_COARSE && tuft {
            if top == b.sand {
                chunk.set(c.lx, c.top, c.lz, b.grass);
            }
        } else if b.is_soil(top) {
            let dry = if v > -RIM_COARSE {
                b.coarse_dirt
            } else {
                b.sand
            };
            self.cover(chunk, c, 1, |_| dry, |block| b.is_soil(block));
        }
    }

    /// Red sand on a badlands column of terracotta (or soil in wooded badlands) that lies on a
    /// flat or in a wash, or by the water (where sugar cane grows); whether it got some.
    /// Vanilla's badlands rules lay red sand only low down, which SoulGen's higher badlands
    /// hardly reach.
    fn wash(&self, chunk: &mut ChunkData<'_>, c: &Column) -> bool {
        if self.config.badlands_sand <= 0.0 {
            return false;
        }
        let Some(biome) = biome(chunk, c.lx, c.top, c.lz).filter(|b| self.badlands.contains(b))
        else {
            return false;
        };
        let wooded = biome == self.badlands[WOODED];
        let covers = |b| self.blocks.is_terracotta(b) || wooded && self.blocks.is_soil(b);
        if !chunk.get(c.lx, c.top, c.lz).is_some_and(covers) {
            return false;
        }
        let (x, z) = (f64::from(c.x) / WASH_BLOCKS, f64::from(c.z) / WASH_BLOCKS);
        let [broad, detail] = self.seeds.wash;
        let n = patches::BROAD * gradient2(broad, x, z)
            + (1.0 - patches::BROAD) * gradient2(detail, x * patches::DETAIL, z * patches::DETAIL);
        let core = crate::to_f32(((n - self.wash_threshold) / WASH_CORE).clamp(0.0, 1.0));
        let shore = c.top <= c.shore + SHORE_BLOCKS;
        if !shore && (n <= self.wash_threshold || c.slope > WASH_SLOPE.0 + WASH_SLOPE.1 * core) {
            return false;
        }
        let depth = if core > 0.7 { 2 } else { 1 };
        let red_sand = self.blocks.red_sand;
        self.cover(chunk, c, depth, |_| red_sand, covers);
        true
    }

    /// Lowers the ground of a shore in a reed bed that lies one block above the water of a
    /// neighbour to the water's height, so sugar cane grows on it.
    fn marsh(&self, chunk: &mut ChunkData<'_>, c: &mut Column) {
        let Some(patches) = &self.patches else {
            return;
        };
        if c.shore != c.top - 1 {
            return;
        }
        let Some(strength) =
            biome(chunk, c.lx, c.top, c.lz).and_then(|biome| patches.reeds(c.x, c.z, biome))
        else {
            return;
        };
        let [seed, ..] = self.seeds.variety;
        let top = chunk.get(c.lx, c.top, c.lz);
        if hash::unit(hash::at2(seed ^ MARSH, c.x, c.z)) > 0.4 + 0.6 * strength
            || !top.is_some_and(|b| self.blocks.is_soil(b) || b == self.blocks.sand)
            || chunk
                .get(c.lx, c.top - 1, c.lz)
                .is_none_or(|b| b == self.blocks.air)
        {
            return;
        }
        if let Some(top) = top {
            chunk.set(c.lx, c.top, c.lz, self.blocks.air);
            chunk.set(c.lx, c.top - 1, c.lz, top);
            c.top -= 1;
        }
    }

    /// The ground of the patch a column lies in: heath, moss, a salt flat or snow (the plants
    /// and snow drifts of every patch grow in the flora's populate hook).
    fn variety(&self, chunk: &mut ChunkData<'_>, c: &Column) {
        let Some(patches) = &self.patches else {
            return;
        };
        let Some(patch) =
            biome(chunk, c.lx, c.top, c.lz).and_then(|biome| patches.at(c.x, c.z, biome, c.top))
        else {
            return;
        };
        let [seed, ponds, cracks] = self.seeds.variety;
        if hash::unit(hash::at2(seed, c.x, c.z)) > PATCH_EDGE + patch.strength {
            return;
        }
        let Some(top) = chunk.get(c.lx, c.top, c.lz) else {
            return;
        };
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let b = &self.blocks;
        let pond = || {
            patch.strength > 0.5
                && gradient2(ponds, x / POND_BLOCKS, z / POND_BLOCKS) > POND_NOISE
                && enclosed(chunk, c, b.air)
        };
        match patch.kind {
            Kind::Heath if b.is_soil(top) => {
                // Clumps that close up towards the patch's core, grass between them.
                let v = gradient2(seed, x / HEATH_CLUMP_BLOCKS, z / HEATH_CLUMP_BLOCKS);
                let open = 0.3 * (1.0 - patch.strength);
                let soil = match v {
                    v if v > 0.05 + open => b.podzol,
                    v if v < -0.2 - open => b.coarse_dirt,
                    v if (v + 0.08).abs() < 0.05 => b.rooted_dirt,
                    _ => return,
                };
                chunk.set(c.lx, c.top, c.lz, soil);
            }
            Kind::Moss if b.is_soil(top) => {
                let moss = if patch.pale { b.pale_moss } else { b.moss };
                chunk.set(c.lx, c.top, c.lz, moss);
            }
            Kind::Salt if (top == b.sand || top == b.red_sand) && c.slope < SALT_SLOPE => {
                if pond() {
                    chunk.set(c.lx, c.top, c.lz, b.water);
                } else if gradient2(cracks, x / SALT_CRACKS.0, z / SALT_CRACKS.0).abs()
                    > SALT_CRACKS.1
                {
                    chunk.set(c.lx, c.top, c.lz, b.calcite);
                }
            }
            Kind::Snow if b.is_soil(top) || top == b.snow_block => {
                if pond() {
                    chunk.set(c.lx, c.top, c.lz, b.ice);
                    chunk.set(c.lx, c.top - 1, c.lz, b.water);
                    if self.patch(c) > 0.0 {
                        chunk.set(c.lx, c.top - 2, c.lz, b.clay);
                    }
                    return;
                }
                chunk.set(c.lx, c.top, c.lz, b.snow_block);
            }
            Kind::Pool if b.is_soil(top) && pond() => {
                // Clay, or sand on sandstone, under one block of water.
                chunk.set(c.lx, c.top, c.lz, b.water);
                if self.patch(c) > 0.0 {
                    chunk.set(c.lx, c.top - 1, c.lz, b.clay);
                } else {
                    chunk.set(c.lx, c.top - 1, c.lz, b.sand);
                    chunk.set(c.lx, c.top - 2, c.lz, b.sandstone);
                }
            }
            _ => {}
        }
    }

    /// The noise that chooses between materials in patches, `-1..=1`.
    fn patch(&self, c: &Column) -> f32 {
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        crate::to_f32(gradient2(
            self.seeds.patches,
            x / PATCH_BLOCKS,
            z / PATCH_BLOCKS,
        ))
    }

    /// Replaces up to `depth` blocks down from the column's top with `material(depth)`, while
    /// `covers` them and the block below is not air (loose blocks stay supported).
    fn cover(
        &self,
        chunk: &mut ChunkData<'_>,
        c: &Column,
        depth: i32,
        material: impl Fn(i32) -> BlockId,
        covers: impl Fn(BlockId) -> bool,
    ) {
        for d in 0..depth {
            let y = c.top - d;
            match (chunk.get(c.lx, y, c.lz), chunk.get(c.lx, y - 1, c.lz)) {
                (Some(block), Some(below)) if covers(block) && below != self.blocks.air => {
                    chunk.set(c.lx, y, c.lz, material(d));
                }
                _ => break,
            }
        }
    }
}

impl Hook for SurfaceHook {
    fn step(&self) -> Step {
        Step::Surface
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        if chunk.width() != 16 {
            return;
        }
        let lattice = self.lattice(chunk.pos);
        let highest = lattice
            .iter()
            .map(|p| p[HEIGHT].max(p[WATER_LEVEL]))
            .fold(f32::MIN, f32::max);
        let (mut tops, mut wet) = self.ground(chunk, floor(f64::from(highest)) + 2);
        self.close_rifts(chunk, &lattice, &mut tops, &mut wet);
        let near = self
            .materials
            .as_ref()
            .map(|m| m.near(chunk.pos, &lattice, self.model.as_ref()))
            .unwrap_or_default();
        for (k, (&top, &water)) in tops.iter().zip(&wet).enumerate() {
            if top == NONE {
                continue;
            }
            let (lx, lz) = (k % 16, k / 16);
            let (slope, drop) = slope(&tops, lx, lz);
            let mut c = Column {
                x: chunk.pos.x * 16 + to_i32(lx),
                z: chunk.pos.z * 16 + to_i32(lz),
                lx,
                lz,
                top,
                slope,
                drop,
                shore: shore(&wet, lx, lz),
                fields: interpolate(&lattice, lx, lz),
            };
            let materials = self.materials.as_ref();
            if water != NONE {
                if !materials.is_some_and(|m| m.under_water(chunk, &c, water, &near)) {
                    self.bed(chunk, &c);
                    self.puddle(chunk, &c, water);
                }
                continue;
            }
            self.marsh(chunk, &mut c);
            if materials.is_some_and(|m| m.ground(chunk, &c, &near)) {
                continue;
            }
            if !self.rock(chunk, &c, &near)
                && (self.wash(chunk, &c) || !self.beach(chunk, &c) && !self.bank(chunk, &c))
            {
                self.rim(chunk, &c);
                self.variety(chunk, &c);
            }
        }
    }
}

/// The rise per block of the ground at column `(lx, lz)` towards its steepest side (central
/// differences, one-sided at the chunk's edges) and how far it falls to its lowest neighbour.
fn slope(tops: &[i32; COLUMNS], lx: usize, lz: usize) -> (f32, i32) {
    let here = tops.get(lz * 16 + lx).copied().unwrap_or(NONE);
    let top = |x: usize, z: usize| match tops.get(z * 16 + x) {
        Some(&t) if t != NONE => t,
        _ => here,
    };
    let along = |a: usize, at: &dyn Fn(usize) -> i32| -> f32 {
        let (lo, hi) = (a.saturating_sub(1), (a + 1).min(15));
        crate::as_f32(at(hi) - at(lo)) / crate::as_f32(to_i32(hi - lo))
    };
    let gx = along(lx, &|x| top(x, lz));
    let gz = along(lz, &|z| top(lx, z));
    let mut drop = 0;
    for (x, z) in [
        (lx.wrapping_sub(1), lz),
        (lx + 1, lz),
        (lx, lz.wrapping_sub(1)),
        (lx, lz + 1),
    ] {
        if x < 16 && z < 16 {
            drop = drop.max(here - top(x, z));
        }
    }
    ((gx * gx + gz * gz).sqrt(), drop)
}

/// The biome of the cell holding block `(lx, y, lz)` of a single chunk.
fn biome(chunk: &ChunkData<'_>, lx: usize, y: i32, lz: usize) -> Option<u32> {
    let qy = usize::try_from((y - chunk.min_y) / 4).ok()?;
    chunk.biomes.get((qy * 4 + lz / 4) * 4 + lx / 4).copied()
}

/// Whether column `c` lies inside the chunk with no lower neighbour and solid ground below
/// its top: water put into its top block stays.
fn enclosed(chunk: &ChunkData<'_>, c: &Column, air: BlockId) -> bool {
    (1..15).contains(&c.lx)
        && (1..15).contains(&c.lz)
        && c.drop == 0
        && chunk.get(c.lx, c.top - 2, c.lz).is_some_and(|b| b != air)
}

/// The highest water surface over the columns around `(lx, lz)` in the chunk (`NONE` without).
fn shore(water: &[i32; COLUMNS], lx: usize, lz: usize) -> i32 {
    let mut shore = NONE;
    for z in lz.saturating_sub(1)..=(lz + 1).min(15) {
        for x in lx.saturating_sub(1)..=(lx + 1).min(15) {
            shore = shore.max(water.get(z * 16 + x).copied().unwrap_or(NONE));
        }
    }
    shore
}

/// The lattice fields at column `(lx, lz)` of a chunk, bilinear between its lattice points.
fn interpolate(
    lattice: &[[f32; LATTICE_FIELDS]; SIDE * SIDE],
    lx: usize,
    lz: usize,
) -> [f32; LATTICE_FIELDS] {
    let (i, j) = (lx / 4, lz / 4);
    let (fx, fz) = (
        crate::as_f32(to_i32(lx % 4)) / 4.0,
        crate::as_f32(to_i32(lz % 4)) / 4.0,
    );
    let at = |i: usize, j: usize| lattice.get(j * SIDE + i).copied().unwrap_or_default();
    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
    let mut out = [0.0; LATTICE_FIELDS];
    for (k, o) in out.iter_mut().enumerate() {
        let top = a[k] * (1.0 - fx) + b[k] * fx;
        let bottom = c[k] * (1.0 - fx) + d[k] * fx;
        *o = top * (1.0 - fz) + bottom * fz;
    }
    out
}

/// A column index in a chunk (`0..16`) as a coordinate.
fn to_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(0)
}

/// `v` rounded down, as a block coordinate.
#[expect(
    clippy::cast_possible_truncation,
    reason = "layer indices of block heights stay far inside i32"
)]
fn floor(v: f64) -> i32 {
    v.floor() as i32
}
