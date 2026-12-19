//! The world seed and the seeds of its parts.

use soulgen_noise::hash;

/// The seed of a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldSeed(u64);

impl WorldSeed {
    /// The seed the host gives (Minecraft's signed 64-bit seed).
    pub const fn new(seed: i64) -> Self {
        Self(seed.cast_unsigned())
    }

    /// The seed as the host gave it: Vanilla's own generation (structure placement) draws
    /// from it.
    pub const fn value(self) -> i64 {
        self.0.cast_signed()
    }

    /// The independent seed of a named part (`"rivers"`, `"trees.oak"`): each module draws only
    /// from its own, so adding or changing one never changes another's output.
    pub const fn derive(self, name: &str) -> u64 {
        hash::derive(self.0, name)
    }
}
