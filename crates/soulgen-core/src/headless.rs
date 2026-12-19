//! Generation without a server: tools and tests own the chunk arrays and run the pipeline's
//! hooks on them. The built-in parts (Vanilla's noise, surface and features) are Soulshale's;
//! a full preview generates through a server (`docs/ARCHITECTURE.md`, "Headless generation").

use crate::chunk::ChunkData;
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
        }
    }
}
