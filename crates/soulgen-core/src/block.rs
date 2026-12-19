//! Block and biome ids. Modules resolve every block state and biome they use once, by name,
//! when the pipeline is built, and write the numeric ids on the hot path. The host decides the
//! numbers: Soulshale's state ids in the plugin, an own table in headless runs.

use crate::Result;

/// A numeric block state id of the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);

/// A numeric biome id of the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BiomeId(pub u32);

/// Resolves names to the host's ids; asked only while a pipeline is built.
pub trait Resolver {
    /// The block state of a text such as `minecraft:oak_log[axis=y]`.
    fn block(&self, state: &str) -> Result<BlockId>;
    /// The biome of a key such as `minecraft:jungle`.
    fn biome(&self, key: &str) -> Result<BiomeId>;
}
