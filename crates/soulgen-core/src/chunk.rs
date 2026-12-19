//! A chunk, or the area around one, as the hooks see it: dense arrays of block and biome ids.

use crate::block::BlockId;
use crate::pos::ChunkPos;

/// Blocks and biomes of a chunk (`radius` 0) or of the `(2r + 1)²` chunks around one, borrowed
/// for one hook call. Index of a block: `((y - min_y) * w + z) * w + x` with `w = 16 * (2r + 1)`
/// and `x`, `z` from the area's lowest corner; biomes are 4×4×4 cells in the same order.
#[derive(Debug)]
pub struct ChunkData<'a> {
    /// The chunk (the centre of an area).
    pub pos: ChunkPos,
    /// Chunks around the centre the arrays cover.
    pub radius: u32,
    /// The lowest block Y.
    pub min_y: i32,
    /// The height in blocks.
    pub height: u32,
    /// Block state ids.
    pub blocks: &'a mut [u32],
    /// Biome ids of the 4×4×4 cells.
    pub biomes: &'a mut [u32],
}

impl ChunkData<'_> {
    /// The width of the arrays in blocks.
    pub const fn width(&self) -> usize {
        16 * (2 * self.radius as usize + 1)
    }

    /// The block at `(x, y, z)` (`x`, `z` from the area's corner, `y` absolute), if inside.
    #[inline(always)]
    pub fn get(&self, x: usize, y: i32, z: usize) -> Option<BlockId> {
        self.index(x, y, z)
            .and_then(|i| self.blocks.get(i))
            .map(|&b| BlockId(b))
    }

    /// Sets the block at `(x, y, z)`; positions outside are ignored.
    #[inline(always)]
    pub fn set(&mut self, x: usize, y: i32, z: usize, block: BlockId) {
        if let Some(b) = self.index(x, y, z).and_then(|i| self.blocks.get_mut(i)) {
            *b = block.0;
        }
    }

    #[inline(always)]
    fn index(&self, x: usize, y: i32, z: usize) -> Option<usize> {
        let w = self.width();
        let dy = usize::try_from(y - self.min_y).ok()?;
        (x < w && z < w).then_some((dy * w + z) * w + x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_get_stay_inside_the_arrays() {
        let mut blocks = vec![0; 16 * 16 * 8];
        let mut biomes = vec![0; 4 * 4 * 2];
        let mut chunk = ChunkData {
            pos: ChunkPos { x: 0, z: 0 },
            radius: 0,
            min_y: -4,
            height: 8,
            blocks: &mut blocks,
            biomes: &mut biomes,
        };
        chunk.set(15, 3, 15, BlockId(7));
        chunk.set(16, 0, 0, BlockId(9));
        chunk.set(0, 4, 0, BlockId(9));
        assert_eq!(chunk.get(15, 3, 15), Some(BlockId(7)));
        assert_eq!(chunk.get(0, -5, 0), None);
        assert!(!chunk.blocks.contains(&9));
    }
}
