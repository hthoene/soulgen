//! Counting a generated world's blocks per biome, and its ores per height, from its region
//! files, and finding each biome's nearest chunk to spawn. Every region is read on its own thread; memory stays at a few buffers per thread.

use std::collections::BTreeMap;
use std::path::Path;

use rayon::prelude::*;
use rustc_hash::FxHashMap;
use soulgen_anvil::{ChunkReader, RegionDir, RegionFile, SECTION_BLOCKS, Section};

use crate::error::{Error, Result};

/// The most read errors a scan keeps the message of.
const KEPT_ERRORS: usize = 20;

/// What a scan counted.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Scan {
    /// Fully generated chunks counted.
    pub(crate) chunks: u64,
    /// Chunks skipped because their generation is not finished.
    pub(crate) unfinished: u64,
    /// Chunks that could not be read, and the first messages.
    pub(crate) errors: u64,
    /// The first read errors.
    pub(crate) error_messages: Vec<String>,
    /// Per biome: its blocks (air included) and their counts.
    pub(crate) biomes: BTreeMap<String, BiomeCounts>,
    /// Per ore block: its count per section y (block y divided by 16).
    pub(crate) ores: BTreeMap<String, BTreeMap<i32, u64>>,
}

/// The blocks counted in one biome.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BiomeCounts {
    /// Every block position in the biome, air included.
    pub(crate) volume: u64,
    /// Per block.
    pub(crate) blocks: BTreeMap<String, u64>,
    /// The squared horizontal distance in blocks from spawn to the center of the nearest chunk
    /// that has the biome.
    pub(crate) nearest_squared: u64,
}

impl Default for BiomeCounts {
    fn default() -> Self {
        Self {
            volume: 0,
            blocks: BTreeMap::new(),
            nearest_squared: u64::MAX,
        }
    }
}

impl BiomeCounts {
    /// The distance in blocks from spawn to the center of the nearest chunk with the biome.
    #[expect(
        clippy::cast_precision_loss,
        reason = "squared distances stay far below 2^52"
    )]
    pub(crate) fn nearest(&self) -> f64 {
        (self.nearest_squared as f64).sqrt()
    }
}

/// Whether a block counts as an ore for the per-height counts.
pub(crate) fn is_ore(block: &str) -> bool {
    block.ends_with("_ore")
        || block == "minecraft:ancient_debris"
        || (block.starts_with("minecraft:raw_") && block.ends_with("_block"))
}

/// Counts every fully generated chunk of the world (or dimension or region folder) at `path`;
/// distances are measured from the block column `spawn` (x, z).
pub(crate) fn world(path: &Path, spawn: (i32, i32)) -> Result<Scan> {
    let dir = RegionDir::open(path).map_err(|e| Error::at(path, e))?;
    let regions = dir.regions().map_err(|e| Error::at(dir.path(), e))?;
    let scans: Vec<Scan> = regions
        .par_iter()
        .map(|&pos| region(&dir.file(pos), spawn))
        .collect::<Result<_>>()?;
    Ok(scans.into_iter().fold(Scan::default(), merge))
}

fn region(path: &Path, spawn: (i32, i32)) -> Result<Scan> {
    let mut file = RegionFile::open(path).map_err(|e| Error::at(path, e))?;
    let positions: Vec<(u32, u32)> = file.chunks().collect();
    let mut reader = ChunkReader::new();
    let mut tally = Tally::default();
    for (lx, lz) in positions {
        match reader.read(&mut file, lx, lz) {
            Ok(Some(chunk)) if chunk.status.ends_with("full") => {
                tally.scan.chunks += 1;
                tally.distance_squared = distance_squared(chunk.x, chunk.z, spawn);
                for section in &chunk.sections {
                    tally.section(section);
                }
            }
            Ok(Some(_)) => tally.scan.unfinished += 1,
            Ok(None) => {}
            Err(e) => {
                tally.scan.errors += 1;
                if tally.scan.error_messages.len() < KEPT_ERRORS {
                    let message = format!("{} chunk {lx} {lz}: {e}", path.display());
                    tally.scan.error_messages.push(message);
                }
            }
        }
    }
    Ok(tally.finish())
}

/// One region's counts, with blocks and biomes as numbers while counting.
#[derive(Default)]
struct Tally {
    scan: Scan,
    blocks: Interner,
    biomes: Interner,
    /// Per (biome, block) id.
    counts: FxHashMap<(u32, u32), u64>,
    /// Per (block id, section y), ore blocks only.
    ores: FxHashMap<(u32, i32), u64>,
    /// Per biome id, the squared distance of its nearest chunk to spawn.
    nearest: FxHashMap<u32, u64>,
    /// The squared distance of the current chunk to spawn.
    distance_squared: u64,
    block_index: Vec<u16>,
    biome_index: Vec<u16>,
    /// Per (biome palette index, block palette index) of the current section.
    local: Vec<u32>,
}

impl Tally {
    fn section(&mut self, section: &Section<'_>) {
        let blocks: Vec<u32> = section
            .blocks
            .palette
            .iter()
            .map(|state| self.blocks.id(state.name))
            .collect();
        let biomes: Vec<u32> = section
            .biomes
            .palette
            .iter()
            .map(|name| self.biomes.id(name))
            .collect();
        let width = blocks.len();
        self.local.clear();
        self.local.resize(width * biomes.len(), 0);
        if section.blocks.is_uniform() && section.biomes.is_uniform() {
            self.local[0] = u32::try_from(SECTION_BLOCKS).unwrap_or(u32::MAX);
        } else {
            self.unpack(section);
            for (&block, &biome) in self.block_index.iter().zip(&self.biome_index) {
                self.local[usize::from(biome) * width + usize::from(block)] += 1;
            }
        }
        for (i, &count) in self.local.iter().enumerate() {
            if count == 0 {
                continue;
            }
            let (biome, block) = (biomes[i / width], blocks[i % width]);
            *self.counts.entry((biome, block)).or_default() += u64::from(count);
            let nearest = self.nearest.entry(biome).or_insert(u64::MAX);
            *nearest = (*nearest).min(self.distance_squared);
            if self.blocks.ore[block as usize] {
                let row = i32::from(section.y);
                *self.ores.entry((block, row)).or_default() += u64::from(count);
            }
        }
    }

    /// Fills the block and biome palette indices of every block of `section`.
    fn unpack(&mut self, section: &Section<'_>) {
        self.block_index.resize(SECTION_BLOCKS, 0);
        self.biome_index.resize(SECTION_BLOCKS, 0);
        section.blocks.unpack(&mut self.block_index);
        if section.biomes.len() == SECTION_BLOCKS {
            section.biomes.unpack(&mut self.biome_index);
            return;
        }
        let mut cells = vec![0u16; section.biomes.len()];
        section.biomes.unpack(&mut cells);
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    let cell = cells.get(section.biome_index(x, y, z)).copied();
                    self.biome_index[y * 256 + z * 16 + x] = cell.unwrap_or(0);
                }
            }
        }
    }

    fn finish(mut self) -> Scan {
        for (&(biome, block), &count) in &self.counts {
            let entry = self
                .scan
                .biomes
                .entry(self.biomes.names[biome as usize].clone())
                .or_default();
            entry.volume += count;
            *entry
                .blocks
                .entry(self.blocks.names[block as usize].clone())
                .or_default() += count;
        }
        for (&biome, &nearest) in &self.nearest {
            if let Some(entry) = self.scan.biomes.get_mut(&self.biomes.names[biome as usize]) {
                entry.nearest_squared = entry.nearest_squared.min(nearest);
            }
        }
        for (&(block, row), &count) in &self.ores {
            let name = self.blocks.names[block as usize].clone();
            *self
                .scan
                .ores
                .entry(name)
                .or_default()
                .entry(row)
                .or_default() += count;
        }
        self.scan
    }
}

/// Names as dense numbers.
#[derive(Default)]
struct Interner {
    ids: FxHashMap<String, u32>,
    names: Vec<String>,
    /// Per id, whether the name is an ore.
    ore: Vec<bool>,
}

impl Interner {
    fn id(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }
        let id = u32::try_from(self.names.len()).unwrap_or(u32::MAX);
        self.ids.insert(name.to_owned(), id);
        self.names.push(name.to_owned());
        self.ore.push(is_ore(name));
        id
    }
}

/// The sum of two scans.
pub(crate) fn merge(mut a: Scan, b: Scan) -> Scan {
    a.chunks += b.chunks;
    a.unfinished += b.unfinished;
    a.errors += b.errors;
    let room = KEPT_ERRORS.saturating_sub(a.error_messages.len());
    a.error_messages
        .extend(b.error_messages.into_iter().take(room));
    for (biome, counts) in b.biomes {
        let entry = a.biomes.entry(biome).or_default();
        entry.volume += counts.volume;
        entry.nearest_squared = entry.nearest_squared.min(counts.nearest_squared);
        for (block, count) in counts.blocks {
            *entry.blocks.entry(block).or_default() += count;
        }
    }
    for (block, rows) in b.ores {
        let entry = a.ores.entry(block).or_default();
        for (row, count) in rows {
            *entry.entry(row).or_default() += count;
        }
    }
    a
}

/// The squared horizontal distance in blocks from `spawn` to the center of chunk (`x`, `z`).
fn distance_squared(x: i32, z: i32, spawn: (i32, i32)) -> u64 {
    let dx = (i64::from(x) * 16 + 8 - i64::from(spawn.0)).unsigned_abs();
    let dz = (i64::from(z) * 16 + 8 - i64::from(spawn.1)).unsigned_abs();
    dx * dx + dz * dz
}
