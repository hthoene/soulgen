//! Generation without a server: tools and tests own the chunk arrays and run the pipeline's
//! hooks on them. The built-in parts (Vanilla's noise, surface and features) are Soulshale's;
//! a full preview generates through a server (`docs/ARCHITECTURE.md`, "Headless generation").

use std::cell::RefCell;
use std::collections::BTreeMap;

use rustc_hash::FxHashMap;

use crate::block::{BiomeId, BlockId, Resolver};
use crate::chunk::ChunkData;
use crate::hook::Step;
use crate::object::Extent;
use crate::pipeline::Pipeline;
use crate::pos::ChunkPos;

/// A chunk's arrays, owned.
#[derive(Debug, Clone)]
pub struct OwnedChunk {
    /// The chunk.
    pub pos: ChunkPos,
    /// The lowest block Y.
    pub min_y: i32,
    /// The height in blocks.
    pub height: u32,
    /// Block state ids, as in [`ChunkData`].
    pub blocks: Vec<u32>,
    /// Biome ids of the 4×4×4 cells.
    pub biomes: Vec<u32>,
    /// Positions hooks marked for post-processing, as in [`ChunkData::marks`].
    pub marks: Vec<[i32; 3]>,
}

impl OwnedChunk {
    /// A chunk filled with `fill` blocks and the biome `biome`.
    pub fn new(pos: ChunkPos, min_y: i32, height: u32, fill: u32, biome: u32) -> Self {
        let h = height as usize;
        Self {
            pos,
            min_y,
            height,
            blocks: vec![fill; 16 * 16 * h],
            biomes: vec![biome; 4 * 4 * h.div_ceil(4)],
            marks: Vec::new(),
        }
    }

    /// The chunk as hooks see it.
    pub fn data(&mut self) -> ChunkData<'_> {
        ChunkData {
            pos: self.pos,
            radius: 0,
            min_y: self.min_y,
            height: self.height,
            blocks: &mut self.blocks,
            biomes: &mut self.biomes,
            marks: &mut self.marks,
            structures: &[],
        }
    }
}

/// Runs the populate hooks of `pipeline` on the chunk `centre` of `chunks` as a host does: the
/// 3×3 chunks around it copied into one area, the hooks run on it with the structure pieces
/// `structures`, the area copied back. Does nothing unless all nine chunks are there (with the
/// same height).
pub fn populate(
    pipeline: &Pipeline,
    chunks: &mut BTreeMap<ChunkPos, OwnedChunk>,
    centre: ChunkPos,
    structures: &[Extent],
) {
    let Some(first) = chunks.get(&centre) else {
        return;
    };
    let (min_y, height) = (first.min_y, first.height);
    let around: Vec<ChunkPos> = (-1..=1)
        .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
        .map(|(dx, dz)| ChunkPos {
            x: centre.x + dx,
            z: centre.z + dz,
        })
        .collect();
    if !around.iter().all(|p| {
        chunks
            .get(p)
            .is_some_and(|c| c.min_y == min_y && c.height == height)
    }) {
        return;
    }
    let h = height as usize;
    let mut blocks = vec![0; 48 * 48 * h];
    let mut biomes = vec![0; 12 * 12 * h.div_ceil(4)];
    for (i, pos) in around.iter().enumerate() {
        if let Some(chunk) = chunks.get(pos) {
            copy(chunk, (i % 3, i / 3), &mut blocks, &mut biomes);
        }
    }
    let mut marks = Vec::new();
    let mut data = ChunkData {
        pos: centre,
        radius: 1,
        min_y,
        height,
        blocks: &mut blocks,
        biomes: &mut biomes,
        marks: &mut marks,
        structures,
    };
    pipeline.run(Step::Populate, &mut data);
    for (i, pos) in around.iter().enumerate() {
        if let Some(chunk) = chunks.get_mut(pos) {
            copy_back(&blocks, (i % 3, i / 3), h, &mut chunk.blocks);
        }
    }
}

/// The index in a 3×3 area's blocks of row `(y, z)` of the chunk at place `(ox, oz)`.
const fn area_row(y: usize, z: usize, (ox, oz): (usize, usize)) -> usize {
    (y * 48 + oz * 16 + z) * 48 + ox * 16
}

/// Copies a chunk into its place of a 3×3 area.
fn copy(chunk: &OwnedChunk, place: (usize, usize), blocks: &mut [u32], biomes: &mut [u32]) {
    let h = chunk.height as usize;
    for y in 0..h {
        for z in 0..16 {
            let (from, to) = ((y * 16 + z) * 16, area_row(y, z, place));
            if let (Some(src), Some(dst)) = (
                chunk.blocks.get(from..from + 16),
                blocks.get_mut(to..to + 16),
            ) {
                dst.copy_from_slice(src);
            }
        }
    }
    let (ox, oz) = place;
    for qy in 0..h.div_ceil(4) {
        for qz in 0..4 {
            let from = (qy * 4 + qz) * 4;
            let to = (qy * 12 + oz * 4 + qz) * 12 + ox * 4;
            if let (Some(src), Some(dst)) =
                (chunk.biomes.get(from..from + 4), biomes.get_mut(to..to + 4))
            {
                dst.copy_from_slice(src);
            }
        }
    }
}

/// Copies the blocks of a place of a 3×3 area back into a chunk's blocks.
fn copy_back(area: &[u32], place: (usize, usize), h: usize, blocks: &mut [u32]) {
    for y in 0..h {
        for z in 0..16 {
            let (to, from) = ((y * 16 + z) * 16, area_row(y, z, place));
            if let (Some(src), Some(dst)) = (area.get(from..from + 16), blocks.get_mut(to..to + 16))
            {
                dst.copy_from_slice(src);
            }
        }
    }
}

/// A host's numbering without a host: every new block state text and biome key gets the next
/// id, in the order they are asked for. Texts are kept as given, so a state is always written
/// the same way (`minecraft:oak_log[axis=y]`).
#[derive(Debug, Default)]
pub struct Names {
    blocks: RefCell<Table>,
    biomes: RefCell<Table>,
}

#[derive(Debug, Default)]
struct Table {
    names: Vec<String>,
    ids: FxHashMap<String, u32>,
}

impl Table {
    fn id(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }
        let id = u32::try_from(self.names.len()).unwrap_or(u32::MAX);
        self.names.push(name.to_owned());
        self.ids.insert(name.to_owned(), id);
        id
    }
}

impl Names {
    /// The text of block state `id`.
    pub fn block_name(&self, id: u32) -> Option<String> {
        self.blocks.borrow().names.get(id as usize).cloned()
    }

    /// The key of biome `id`.
    pub fn biome_name(&self, id: u32) -> Option<String> {
        self.biomes.borrow().names.get(id as usize).cloned()
    }

    /// The id of a block state text, numbered now if new.
    pub fn block_id(&self, state: &str) -> BlockId {
        BlockId(self.blocks.borrow_mut().id(state))
    }

    /// The id of a biome key, numbered now if new.
    pub fn biome_id(&self, key: &str) -> BiomeId {
        BiomeId(self.biomes.borrow_mut().id(key))
    }
}

impl Resolver for Names {
    fn block(&self, state: &str) -> crate::Result<BlockId> {
        Ok(self.block_id(state))
    }

    fn biome(&self, key: &str) -> crate::Result<BiomeId> {
        Ok(self.biome_id(key))
    }
}
