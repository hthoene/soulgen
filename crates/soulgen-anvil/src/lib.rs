//! Read-only access to Anvil worlds (Minecraft 1.18 and later): region files, chunks, and
//! sections with their block state and biome palettes.
//!
//! Everything is decoded without copying: a [`Chunk`] borrows its names and packed data from
//! the [`ChunkReader`] that read it, so scanning a world needs memory for one chunk per thread.
//!
//! ```no_run
//! use soulgen_anvil::{ChunkReader, RegionDir, RegionFile};
//!
//! # fn main() -> Result<(), soulgen_anvil::Error> {
//! let dir = RegionDir::open("world")?;
//! let mut reader = ChunkReader::new();
//! for pos in dir.regions()? {
//!     let mut region = RegionFile::open(dir.file(pos))?;
//!     let stored: Vec<_> = region.chunks().collect();
//!     for (lx, lz) in stored {
//!         if let Some(chunk) = reader.read(&mut region, lx, lz)? {
//!             println!("chunk {} {}: {} sections", chunk.x, chunk.z, chunk.sections.len());
//!         }
//!     }
//! }
//! # Ok(())
//! # }
//! ```
#![forbid(unsafe_code)]

mod chunk;
mod nbt;
mod region;

pub use chunk::{BlockState, Chunk, Paletted, Piece, SECTION_BIOMES, SECTION_BLOCKS, Section};
pub use region::{ChunkReader, RegionDir, RegionFile, RegionPos};

/// Why a world, region or chunk could not be read.
#[derive(Debug)]
pub enum Error {
    /// Reading a file failed.
    Io(std::io::Error),
    /// The NBT is malformed.
    Nbt(&'static str),
    /// The NBT is well-formed but not a chunk this reader understands.
    Chunk(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Nbt(what) => write!(f, "corrupt NBT: {what}"),
            Self::Chunk(what) => write!(f, "unreadable chunk: {what}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Nbt(_) | Self::Chunk(_) => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
