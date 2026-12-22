//! Beaches: sand or gravel where the land meets the sea low and gently, with low dunes rising
//! behind the strand, shallow tide pools on it, and a back shore where the beach biome's sand
//! frays into grass and coarse dirt instead of ending at the neighbouring land in a line.
//! Puddles the terrain leaves in the sand at sea level are filled, unless they lie in a tide
//! pool: no lone square holes in a flat beach.

use soulgen_core::chunk::ChunkData;
use soulgen_noise::gradient::gradient2;
use soulgen_noise::hash;

use super::{
    BEACH_DEPTH, BEACH_FRAY_BLOCKS, BEACH_RIVER, BEACH_RIVER_BLOCKS, BEACH_SCALE_BLOCKS, COLD,
    CONTINENTALNESS, Column, DRY, HOT, HUMIDITY, MIN_BEACH_BLOCKS, RIVER, RIVER_MIN, SOIL_COAST,
    SurfaceHook, TEMPERATURE, WATER_LEVEL, patches,
};
use crate::continents::coast_blocks;

/// Share of a beach's width from the water up to which it stays flat strand, and from which
/// dunes reach their full height.
const DUNE_START: (f64, f64) = (0.2, 0.55);
/// Share of a beach's width from which its dunes sink back to the land behind it.
const DUNE_END: f64 = 0.8;
/// Size of the dunes' hummocks, blocks (broad, detail), and the detail's weight.
const DUNE_BLOCKS: (f64, f64, f64) = (22.0, 7.0, 0.35);
/// Blocks over which the dunes' height changes along the coast: some beaches have tall dunes,
/// others low ones.
const DUNE_REGION_BLOCKS: f64 = 260.0;
/// The dune noise from which sand piles up, and where a dune reaches its full height.
const DUNE_NOISE: (f64, f64) = (-0.15, 0.5);
/// How far dunes keep from structure pieces, blocks.
const DUNE_STRUCTURE_MARGIN: i32 = 4;
/// Size of the tide pools, blocks (the detail octave is [`patches::DETAIL`] times smaller, as
/// in patches, so [`patches::threshold`] holds).
const POOL_BLOCKS: f64 = 11.0;
/// Blocks inland from which water at sea level in a beach is a puddle rather than the sea.
const PUDDLE_INLAND_BLOCKS: f64 = 10.0;
/// The deepest such puddle, blocks: holes the terrain or a cave's mouth left in the sand.
const PUDDLE_DEPTH: i32 = 6;
/// Blocks over which the back shore frays from sand into soil, and how much its noise moves
/// that edge (in the same units).
const BACKSHORE_FRAY_BLOCKS: f64 = 16.0;
/// Size of the clumps of the back shore's edge, blocks.
const BACKSHORE_CLUMP_BLOCKS: f64 = 5.0;
/// How many blocks of fray a block of height above the beach's top counts for.
const BACKSHORE_HEIGHT_WEIGHT: f64 = 4.0;
/// Noise of the patches above which the back shore is coarse dirt rather than grass.
const COARSE: f32 = 0.55;

/// What decides a column's beach: how much of the coast has one there and how high and far
/// it reaches.
struct Reach {
    /// The beach noise along the coast, `0..=1`.
    along: f64,
    /// How high above the sea the beach reaches, blocks.
    height: f32,
    /// How far inland it reaches, blocks.
    width: f64,
}

impl SurfaceHook {
    /// A beach on a column near the coast, low above the sea and gentle; along rivers it frays
    /// into their banks ([`Self::by_river`]); whether it is one. A column of the beach biome beyond it gets the
    /// back shore.
    pub(super) fn beach(&self, chunk: &mut ChunkData<'_>, c: &Column) -> bool {
        if !self.config.beaches || self.by_river(c) {
            return false;
        }
        let reach = self.reach(c);
        let above = crate::as_f32(c.top + 1 - self.sea_level);
        let coast = coast_blocks(f64::from(c.fields[CONTINENTALNESS]));
        let beyond =
            (coast - reach.width).max(BACKSHORE_HEIGHT_WEIGHT * f64::from(above - reach.height));
        if reach.along < SOIL_COAST
            || !(-1.0..=reach.height).contains(&above)
            || c.slope * MIN_BEACH_BLOCKS > reach.height
            || beyond > 0.0
        {
            self.backshore(chunk, c, beyond.max(0.0));
            return false;
        }
        let patch = self.patch(c);
        let t = c.fields[TEMPERATURE];
        let top = if t < COLD {
            if patch > 0.35 {
                self.blocks.sand
            } else {
                self.blocks.gravel
            }
        } else if t <= HOT && patch > 0.55 {
            self.blocks.gravel
        } else {
            self.blocks.sand
        };
        self.cover(
            chunk,
            c,
            BEACH_DEPTH + 1,
            |depth| {
                if depth >= BEACH_DEPTH && top == self.blocks.sand {
                    self.blocks.sandstone
                } else {
                    top
                }
            },
            |b| self.blocks.beach_covers(b),
        );
        if top == self.blocks.sand && chunk.get(c.lx, c.top, c.lz) == Some(top) {
            if c.top == self.sea_level - 1 && self.tide_pool(c) {
                self.pool(chunk, c);
            } else {
                self.dune(chunk, c, (coast / reach.width).clamp(0.0, 1.0));
            }
        }
        true
    }

    /// Whether a column belongs to a river's banks rather than to the beach: clumps of its
    /// green reach out into the sand and sand up to its water, so no line runs along the river.
    fn by_river(&self, c: &Column) -> bool {
        let river = f64::from(c.fields[RIVER]);
        if river < f64::from(RIVER_MIN) {
            return false;
        }
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let [_, fray, ..] = self.seeds.beach;
        let (large, small) = BEACH_RIVER_BLOCKS;
        let n = 0.65 * gradient2(fray ^ 1, x / large, z / large)
            + 0.35 * gradient2(fray ^ 2, x / small, z / small);
        river >= 1.0 || river > BEACH_RIVER.0 + BEACH_RIVER.1 * n
    }

    /// The beach's reach at a column.
    fn reach(&self, c: &Column) -> Reach {
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let [along, fray, ..] = self.seeds.beach;
        let along = 0.5 + 0.5 * gradient2(along, x / BEACH_SCALE_BLOCKS, z / BEACH_SCALE_BLOCKS);
        Reach {
            along,
            height: crate::to_f32(f64::from(self.config.beach_height_blocks) * (0.5 + along)),
            width: f64::from(self.config.beach_width_blocks) * (0.35 + 0.9 * along)
                + BEACH_FRAY_BLOCKS * gradient2(fray, x / 8.0, z / 8.0),
        }
    }

    /// Whether a tide pool lies at a column.
    fn tide_pool(&self, c: &Column) -> bool {
        if self.tide_threshold >= 1.0 {
            return false;
        }
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let [.., pools, _] = self.seeds.beach;
        let (x, z) = (x / POOL_BLOCKS, z / POOL_BLOCKS);
        let n = patches::BROAD * gradient2(pools, x, z)
            + (1.0 - patches::BROAD)
                * gradient2(pools ^ 1, x * patches::DETAIL, z * patches::DETAIL);
        n > self.tide_threshold
    }

    /// A tide pool in the strand's sand at sea level: its top turns to water over its sand,
    /// held by the strand around it and the sea at the same level.
    fn pool(&self, chunk: &mut ChunkData<'_>, c: &Column) {
        let below = chunk.get(c.lx, c.top - 1, c.lz);
        if c.drop == 0 && below.is_some_and(|b| b != self.blocks.air && b != self.blocks.water) {
            chunk.set(c.lx, c.top, c.lz, self.blocks.water);
        }
    }

    /// Water at sea level standing a few blocks deep in the beach biome inland, outside tide
    /// pools and away from rivers and lakes: a puddle the terrain or a cave's mouth left;
    /// filled with sand.
    pub(super) fn puddle(&self, chunk: &mut ChunkData<'_>, c: &Column, water: i32) {
        if !self.config.beaches
            || water != self.sea_level - 1
            || !(1..=PUDDLE_DEPTH).contains(&(water - c.top))
            || c.fields[RIVER] >= RIVER_MIN
            || c.fields[WATER_LEVEL] > crate::as_f32(self.sea_level) + 0.5
            || !self.is_beach_biome(chunk, c)
            || coast_blocks(f64::from(c.fields[CONTINENTALNESS])) < PUDDLE_INLAND_BLOCKS
            || self.tide_pool(c)
            || chunk.get(c.lx, water + 1, c.lz) != Some(self.blocks.air)
        {
            return;
        }
        for y in c.top + 1..=water {
            chunk.set(c.lx, y, c.lz, self.blocks.sand);
        }
    }

    /// Low dunes of sand piled on a beach column `inland` (`0..=1` of the beach's width) from
    /// the water: none on the strand, rising behind it and sinking back towards the land, kept
    /// off structures.
    fn dune(&self, chunk: &mut ChunkData<'_>, c: &Column, inland: f64) {
        let tallest = f64::from(self.config.dune_blocks);
        if tallest <= 0.0 || inland <= DUNE_START.0 || inland >= 1.0 || c.shore != super::NONE {
            return;
        }
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let [shape, region] = self.seeds.dunes;
        let ramp = smoothstep(DUNE_START.0, DUNE_START.1, inland)
            * (1.0 - smoothstep(DUNE_END, 1.0, inland));
        let regional =
            0.55 + 0.45 * gradient2(region, x / DUNE_REGION_BLOCKS, z / DUNE_REGION_BLOCKS);
        let n = (1.0 - DUNE_BLOCKS.2) * gradient2(shape, x / DUNE_BLOCKS.0, z / DUNE_BLOCKS.0)
            + DUNE_BLOCKS.2 * gradient2(shape ^ 1, x / DUNE_BLOCKS.1, z / DUNE_BLOCKS.1);
        let height = tallest * ramp * regional * smoothstep(DUNE_NOISE.0, DUNE_NOISE.1, n);
        let blocks = super::floor(height + 0.5);
        if blocks <= 0 || near_structure(chunk, c) {
            return;
        }
        for y in c.top + 1..=c.top + blocks {
            if chunk.get(c.lx, y, c.lz) != Some(self.blocks.air) {
                return;
            }
            chunk.set(c.lx, y, c.lz, self.blocks.sand);
        }
    }

    /// The back shore: sand the built-in rules laid on the beach biome `beyond` blocks behind
    /// the beach turns to grass, now and then coarse dirt, frayed in clumps. Hot dry coasts
    /// keep their sand.
    fn backshore(&self, chunk: &mut ChunkData<'_>, c: &Column, beyond: f64) {
        if !self.config.backshore
            || chunk.get(c.lx, c.top, c.lz) != Some(self.blocks.sand)
            || c.fields[TEMPERATURE] > HOT && c.fields[HUMIDITY] < DRY
            || !self.is_beach_biome(chunk, c)
        {
            return;
        }
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let [.., clumps] = self.seeds.beach;
        let edge = gradient2(
            clumps,
            x / BACKSHORE_CLUMP_BLOCKS,
            z / BACKSHORE_CLUMP_BLOCKS,
        ) + 0.5 * (hash::unit(hash::at2(clumps, c.x, c.z)) - 0.5);
        if beyond / BACKSHORE_FRAY_BLOCKS + 0.9 * edge < 0.6 {
            return;
        }
        let soil = if self.patch(c) > COARSE {
            self.blocks.coarse_dirt
        } else {
            self.blocks.grass
        };
        chunk.set(c.lx, c.top, c.lz, soil);
    }

    /// Whether the column's ground lies in the beach or snowy beach biome.
    fn is_beach_biome(&self, chunk: &ChunkData<'_>, c: &Column) -> bool {
        super::biome(chunk, c.lx, c.top, c.lz).is_some_and(|b| self.beach_biomes.contains(&b))
    }
}

/// Whether a structure piece reaches within [`DUNE_STRUCTURE_MARGIN`] of the column.
fn near_structure(chunk: &ChunkData<'_>, c: &Column) -> bool {
    let m = DUNE_STRUCTURE_MARGIN;
    chunk.structures.iter().any(|e| {
        let [x0, z0, x1, z1] = e.columns();
        (x0 - m..=x1 + m).contains(&c.x) && (z0 - m..=z1 + m).contains(&c.z)
    })
}

/// 0 below `edge0`, 1 above `edge1`, smooth between.
fn smoothstep(edge0: f64, edge1: f64, v: f64) -> f64 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
