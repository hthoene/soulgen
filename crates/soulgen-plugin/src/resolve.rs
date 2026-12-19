//! Block and biome names to Soulshale's numeric ids, once per world.

use soulgen_core::block::{BiomeId, BlockId, Resolver};
use soulshale_plugin::BlockState;

/// Resolves through the server: block states with `BlockState::parse`, biomes by their index in
/// the world's biome list.
#[derive(Debug)]
pub(crate) struct HostResolver<'a> {
    pub(crate) biomes: Vec<&'a str>,
}

impl Resolver for HostResolver<'_> {
    fn block(&self, state: &str) -> soulgen_core::Result<BlockId> {
        BlockState::parse(state)
            .map(|s| BlockId(s.0))
            .map_err(|_| unknown("block", state))
    }

    fn biome(&self, key: &str) -> soulgen_core::Result<BiomeId> {
        self.biomes
            .iter()
            .position(|b| *b == key)
            .and_then(|i| u32::try_from(i).ok())
            .map(BiomeId)
            .ok_or_else(|| unknown("biome", key))
    }
}

fn unknown(kind: &'static str, key: &str) -> soulgen_core::Error {
    soulgen_core::Error::Unknown {
        kind,
        key: key.to_owned(),
    }
}
