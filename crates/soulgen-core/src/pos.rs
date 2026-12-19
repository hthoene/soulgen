//! Positions.

/// A chunk position (16×16 block columns).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkPos {
    /// Chunk X.
    pub x: i32,
    /// Chunk Z.
    pub z: i32,
}

impl ChunkPos {
    /// The lowest block X of the chunk.
    pub const fn min_block_x(self) -> i32 {
        self.x << 4
    }

    /// The lowest block Z of the chunk.
    pub const fn min_block_z(self) -> i32 {
        self.z << 4
    }
}
