//! Cave materials (`docs/design/caves.md`, C20–C22): sandstone, banded, volcanic and frozen
//! provinces line their caves with their own rock.
//!
//! After Vanilla's features, the rock within [`LINING_BLOCKS`] of cave air (air, water or lava
//! below the ground) takes the province's lining: sandstone and smooth sandstone over sand
//! floors below deserts, bands of terracotta over red sand below badlands, clusters of basalt,
//! smooth basalt and tuff with magma in the floors in volcanic land, clusters of packed and
//! blue ice and frozen pools in frozen land. Only plain rock changes (stone, deepslate, their
//! blobs and tuff), never ores, never the ground's own blocks, never within
//! [`STRUCTURE_MARGIN`] of a structure; the band of each lining lies at its own depths below
//! the ground (sandstone down to about 40 blocks, as the plan has it). Where provinces meet,
//! the lining frays out column by column.

use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::hook::{Hook, Step};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::gradient2;
use soulgen_noise::hash::{self, at2, mix64};

use super::character::Lining;
use crate::model::Model;

/// Blocks of rock around cave air that take the lining.
const LINING_BLOCKS: i32 = 2;
/// Blocks a lining keeps from a structure's box.
const STRUCTURE_MARGIN: i32 = 2;
/// The share of a lining from which a column takes it, around which it frays.
const FRAY: (f32, f32) = (0.3, 0.4);
/// Columns read around the chunk: as far as the lining looks for air.
const MARGIN: usize = 2;
/// The columns the hook reads per side: the chunk and its margin.
const SPAN: usize = 16 + 2 * MARGIN;
/// Words of 64 blocks a column may have at most (dimensions are at most 4064 blocks high).
const MAX_WORDS: usize = 64;
/// The rock linings replace.
const ROCK: [&str; 6] = [
    "minecraft:stone",
    "minecraft:deepslate",
    "minecraft:granite",
    "minecraft:diorite",
    "minecraft:andesite",
    "minecraft:tuff",
];
/// Terracotta bands below badlands, with their weights.
const BANDS: [(&str, u64); 8] = [
    ("minecraft:terracotta", 4),
    ("minecraft:orange_terracotta", 4),
    ("minecraft:red_terracotta", 3),
    ("minecraft:yellow_terracotta", 2),
    ("minecraft:white_terracotta", 2),
    ("minecraft:brown_terracotta", 2),
    ("minecraft:light_gray_terracotta", 1),
    ("minecraft:red_sandstone", 2),
];
/// Blocks per band at the least and the most.
const BAND_BLOCKS: (i32, i32) = (1, 4);
/// Blocks the bands wave up and down, and the wavelength of the wave.
const BAND_WAVE: (f64, f64) = (3.0, 48.0);
/// Blocks per side of the clusters of volcanic rock and ice.
const CLUSTER: i32 = 3;
/// The share of a frozen province's cave walls with packed ice, and blue ice within them.
const ICE: (f64, f64) = (0.18, 0.12);
/// The share of a volcanic province's cave floors of magma.
const MAGMA: f64 = 0.08;
/// Salts.
const COLUMN: u64 = 0xc01;
const BAND: u64 = 0xba2d;
const CLUSTERS: u64 = 0xc1a5;

/// The depths of each lining below the ground: from how many blocks below it down to how
/// many (`None`: to the dimension's floor).
const fn depths(lining: Lining) -> (i32, Option<i32>) {
    match lining {
        Lining::Sandstone | Lining::Banded => (4, Some(40)),
        Lining::Volcanic => (6, None),
        Lining::Frozen => (4, Some(80)),
    }
}

/// The blocks of the linings.
#[derive(Debug)]
struct Blocks {
    air: [BlockId; 2],
    water: BlockId,
    lava: BlockId,
    rock: [BlockId; ROCK.len()],
    sandstone: BlockId,
    smooth_sandstone: BlockId,
    sand: BlockId,
    red_sand: BlockId,
    bands: Vec<(BlockId, u64)>,
    basalt: BlockId,
    smooth_basalt: BlockId,
    tuff: BlockId,
    magma: BlockId,
    packed_ice: BlockId,
    blue_ice: BlockId,
    ice: BlockId,
}

impl Blocks {
    fn new(resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        let block = |name: &str| resolver.block(name);
        let mut rock = [BlockId(0); ROCK.len()];
        for (id, name) in rock.iter_mut().zip(ROCK) {
            *id = block(name)?;
        }
        Ok(Self {
            air: [block("minecraft:air")?, block("minecraft:cave_air")?],
            water: block("minecraft:water")?,
            lava: block("minecraft:lava")?,
            rock,
            sandstone: block("minecraft:sandstone")?,
            smooth_sandstone: block("minecraft:smooth_sandstone")?,
            sand: block("minecraft:sand")?,
            red_sand: block("minecraft:red_sand")?,
            bands: BANDS
                .iter()
                .map(|&(name, w)| Ok((block(name)?, w)))
                .collect::<soulgen_core::Result<_>>()?,
            basalt: block("minecraft:basalt")?,
            smooth_basalt: block("minecraft:smooth_basalt")?,
            tuff: block("minecraft:tuff")?,
            magma: block("minecraft:magma_block")?,
            packed_ice: block("minecraft:packed_ice")?,
            blue_ice: block("minecraft:blue_ice")?,
            ice: block("minecraft:ice")?,
        })
    }

    /// Whether `b` is cave space: air, water or lava.
    fn open(&self, b: BlockId) -> bool {
        self.air.contains(&b) || b == self.water || b == self.lava
    }
}

/// The populate hook of the cave materials.
#[derive(Debug)]
pub struct CaveLinings {
    model: Arc<Model>,
    blocks: Blocks,
    seed: u64,
}

impl CaveLinings {
    /// The hook of `model`'s provinces, `None` where none lines its caves.
    pub fn new(
        model: &Arc<Model>,
        seed: WorldSeed,
        resolver: &dyn Resolver,
    ) -> soulgen_core::Result<Option<Self>> {
        if !model
            .cave_character()
            .is_some_and(super::character::CaveCharacter::lines)
        {
            return Ok(None);
        }
        Ok(Some(Self {
            model: Arc::clone(model),
            blocks: Blocks::new(resolver)?,
            seed: mix64(seed.derive("caves.materials")),
        }))
    }

    /// The lining of column `(x, z)` (absolute) from the linings' shares at the chunk's
    /// corners `corners`, frayed where they are about even with the rock around.
    fn lining_at(
        &self,
        corners: &[[f32; 4]; 4],
        (fx, fz): (f32, f32),
        x: i32,
        z: i32,
    ) -> Option<Lining> {
        let mut best = (0.0, Lining::Sandstone);
        for (k, lining) in Lining::ALL.into_iter().enumerate() {
            let top = corners[0][k] * (1.0 - fx) + corners[1][k] * fx;
            let bottom = corners[2][k] * (1.0 - fx) + corners[3][k] * fx;
            let w = top * (1.0 - fz) + bottom * fz;
            if w > best.0 {
                best = (w, lining);
            }
        }
        let fray =
            FRAY.0 + FRAY.1 * crate::to_f32(hash::unit(mix64(at2(self.seed ^ COLUMN, x, z))));
        (best.0 > fray).then_some(best.1)
    }

    /// The block of `lining` for rock at `(x, y, z)`; `floor` where cave space lies above it,
    /// `None` to keep it.
    fn block(&self, lining: Lining, [x, y, z]: [i32; 3], floor: bool) -> Option<BlockId> {
        let b = &self.blocks;
        let cluster = || {
            let h = mix64(at2(
                self.seed ^ CLUSTERS,
                x.div_euclid(CLUSTER),
                z.div_euclid(CLUSTER),
            ));
            hash::unit(mix64(h ^ u64::from(y.div_euclid(CLUSTER).cast_unsigned())))
        };
        match lining {
            Lining::Sandstone if floor => Some(b.sand),
            Lining::Sandstone => Some(if self.band(x, y, z).is_multiple_of(3) {
                b.smooth_sandstone
            } else {
                b.sandstone
            }),
            Lining::Banded if floor => Some(b.red_sand),
            Lining::Banded => {
                let total: u64 = b.bands.iter().map(|(_, w)| w).sum();
                let mut left = mix64(self.band(x, y, z) ^ self.seed) % total.max(1);
                b.bands.iter().find_map(|&(id, w)| {
                    if left < w {
                        Some(id)
                    } else {
                        left -= w;
                        None
                    }
                })
            }
            Lining::Volcanic => {
                let c = cluster();
                Some(if floor && c < MAGMA {
                    b.magma
                } else if c < 0.45 {
                    b.basalt
                } else if c < 0.75 {
                    b.smooth_basalt
                } else {
                    b.tuff
                })
            }
            Lining::Frozen => {
                let c = cluster();
                (c < ICE.0).then_some(if c < ICE.0 * ICE.1 {
                    b.blue_ice
                } else {
                    b.packed_ice
                })
            }
        }
    }

    /// The band of block `(x, y, z)`: bands of 1–4 blocks waving gently up and down.
    fn band(&self, x: i32, y: i32, z: i32) -> u64 {
        let wave = gradient2(
            self.seed ^ BAND,
            f64::from(x) / BAND_WAVE.1,
            f64::from(z) / BAND_WAVE.1,
        );
        #[expect(clippy::cast_possible_truncation, reason = "a few blocks")]
        let y = y + (wave * BAND_WAVE.0).round() as i32;
        // Bands of varying thickness: each 4-block slab splits at a hashed height.
        let slab = y.div_euclid(BAND_BLOCKS.1);
        let h = mix64(self.seed ^ BAND ^ u64::from(slab.cast_unsigned()));
        let split = BAND_BLOCKS.0 + i32::try_from(h % 3).unwrap_or(0);
        let half = u64::from(y.rem_euclid(BAND_BLOCKS.1) >= split);
        mix64(h ^ half)
    }
}

impl Hook for CaveLinings {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let Some(character) = self.model.cave_character() else {
            return;
        };
        let corners = [(0, 0), (16, 0), (0, 16), (16, 16)]
            .map(|(dx, dz)| character.linings(&*self.model, x0 + dx, z0 + dz));
        if corners.iter().all(|c| c.iter().all(|w| *w < FRAY.0)) {
            return;
        }
        let r = usize::try_from(chunk.radius).unwrap_or(0);
        let Some(origin) = (16 * r).checked_sub(MARGIN) else {
            return;
        };
        let height = usize::try_from(chunk.height).unwrap_or(0);
        let words = height.div_ceil(64);
        if words > MAX_WORDS {
            return;
        }
        OPEN.with_borrow_mut(|open| {
            open.clear();
            open.resize(SPAN * SPAN * words, 0);
            let mut tops = [[0_usize; SPAN]; SPAN];
            self.scan(chunk, origin, words, open, &mut tops);
            let mut near = [0_u64; MAX_WORDS];
            let near = &mut near[..words];
            for lz in 0..16 {
                for lx in 0..16 {
                    let (x, z) = (
                        x0 + i32::try_from(lx).unwrap_or(0),
                        z0 + i32::try_from(lz).unwrap_or(0),
                    );
                    #[expect(clippy::cast_precision_loss, reason = "block offsets in a chunk")]
                    let f = (lx as f32 / 16.0, lz as f32 / 16.0);
                    let Some(lining) = self.lining_at(&corners, f, x, z) else {
                        continue;
                    };
                    let (k, i) = (lx + MARGIN, lz + MARGIN);
                    dilate(open, words, k, i, near);
                    let column = ([origin + k, origin + i], [x, z]);
                    self.line(chunk, column, (lining, tops[i][k]), near);
                }
            }
        });
    }
}

thread_local! {
    /// Per column around the chunk, a bit per block: cave space below the column's ground.
    static OPEN: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl CaveLinings {
    /// Fills `open` with the cave space of the columns around the chunk (bit `y - min_y` of
    /// column `(k, i)`) and `tops` with each column's ground (as a bit index).
    fn scan(
        &self,
        chunk: &ChunkData<'_>,
        origin: usize,
        words: usize,
        open: &mut [u64],
        tops: &mut [[usize; SPAN]; SPAN],
    ) {
        let height = usize::try_from(chunk.height).unwrap_or(0);
        for (i, row) in tops.iter_mut().enumerate() {
            for (k, top) in row.iter_mut().enumerate() {
                let (x, z) = (origin + k, origin + i);
                let at = |b: usize| chunk.get(x, chunk.min_y + i32::try_from(b).unwrap_or(0), z);
                *top = (0..height)
                    .rev()
                    .find(|&b| at(b).is_some_and(|id| !self.blocks.air.contains(&id)))
                    .unwrap_or(0);
                let bits = &mut open[(i * SPAN + k) * words..][..words];
                for b in 0..*top {
                    if at(b).is_some_and(|id| self.blocks.open(id)) {
                        bits[b / 64] |= 1 << (b % 64);
                    }
                }
            }
        }
    }

    /// Lines the rock of column `[cx, cz]` (area indices; `[x, z]` absolute) with `lining`,
    /// where `near` has cave space within reach, below its ground at bit `top`.
    fn line(
        &self,
        chunk: &mut ChunkData<'_>,
        ([cx, cz], [x, z]): ([usize; 2], [i32; 2]),
        (lining, top): (Lining, usize),
        near: &[u64],
    ) {
        let (upper, lower) = depths(lining);
        let top = i32::try_from(top).unwrap_or(0) + chunk.min_y;
        let high = top - upper;
        let low = lower.map_or(chunk.min_y + 1, |l| (top - l).max(chunk.min_y + 1));
        for y in low..=high {
            let bit = usize::try_from(y - chunk.min_y).unwrap_or(0);
            if near
                .get(bit / 64)
                .is_none_or(|w| w & (1 << (bit % 64)) == 0)
            {
                continue;
            }
            let Some(here) = chunk.get(cx, y, cz) else {
                continue;
            };
            let air_above = chunk
                .get(cx, y + 1, cz)
                .is_some_and(|b| self.blocks.air.contains(&b));
            if lining == Lining::Frozen && here == self.blocks.water && air_above {
                if !in_structures(chunk.structures, [x, y, z]) {
                    chunk.set(cx, y, cz, self.blocks.ice);
                }
                continue;
            }
            if !self.blocks.rock.contains(&here) || in_structures(chunk.structures, [x, y, z]) {
                continue;
            }
            let floor = chunk
                .get(cx, y + 1, cz)
                .is_some_and(|b| self.blocks.open(b))
                && chunk
                    .get(cx, y - 1, cz)
                    .is_some_and(|b| !self.blocks.open(b));
            if let Some(block) = self.block(lining, [x, y, z], floor) {
                chunk.set(cx, y, cz, block);
            }
        }
    }
}

/// Writes to `near` the blocks of column `(k, i)` with cave space within [`LINING_BLOCKS`]
/// along an axis: above or below in the column, or at the same height in a column beside it.
fn dilate(open: &[u64], words: usize, k: usize, i: usize, near: &mut [u64]) {
    let column = |k: usize, i: usize| &open[(i * SPAN + k) * words..][..words];
    let own = column(k, i);
    near.copy_from_slice(own);
    for d in 1..=LINING_BLOCKS.unsigned_abs() as usize {
        for w in 0..words {
            // Shifted up and down by `d` bits across the words.
            let up = (own[w] << d) | if w > 0 { own[w - 1] >> (64 - d) } else { 0 };
            let down = (own[w] >> d) | own.get(w + 1).map_or(0, |n| n << (64 - d));
            near[w] |= up | down;
        }
        for (nk, ni) in [
            (k + d, i),
            (k.wrapping_sub(d), i),
            (k, i + d),
            (k, i.wrapping_sub(d)),
        ] {
            if nk < SPAN && ni < SPAN {
                for (n, o) in near.iter_mut().zip(column(nk, ni)) {
                    *n |= o;
                }
            }
        }
    }
    // Only the rock itself takes the lining: cave space stays as it is.
    for (n, o) in near.iter_mut().zip(own) {
        *n &= !o;
    }
}

/// Whether `(x, y, z)` lies within [`STRUCTURE_MARGIN`] of a structure's box.
fn in_structures(structures: &[soulgen_core::object::Extent], [x, y, z]: [i32; 3]) -> bool {
    let m = STRUCTURE_MARGIN;
    structures.iter().any(|b| {
        (b.min[0] - m..=b.max[0] + m).contains(&x)
            && (b.min[1] - m..=b.max[1] + m).contains(&y)
            && (b.min[2] - m..=b.max[2] + m).contains(&z)
    })
}
