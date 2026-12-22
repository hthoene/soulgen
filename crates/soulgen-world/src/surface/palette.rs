//! The blocks the surface hook reads and writes, resolved once per world, and the layers of
//! bare rock by climate.

use soulgen_core::block::{BlockId, Resolver};
use soulgen_noise::hash::{PRIME_Y, lattice, mix64};

/// Layers of rock: blocks with their share in percent (summing to 100).
type Layers = Vec<(BlockId, u64)>;

/// The rock of temperate land: mostly stone, with andesite, tuff, diorite and granite.
const TEMPERATE: &[(&str, u64)] = &[
    ("minecraft:stone", 57),
    ("minecraft:andesite", 22),
    ("minecraft:tuff", 9),
    ("minecraft:diorite", 6),
    ("minecraft:granite", 6),
];
/// The rock of cold land and high mountains: calcite as in Vanilla's stony peaks, thin layers
/// of packed ice.
const COLD: &[(&str, u64)] = &[
    ("minecraft:stone", 50),
    ("minecraft:andesite", 18),
    ("minecraft:calcite", 13),
    ("minecraft:diorite", 8),
    ("minecraft:tuff", 6),
    ("minecraft:packed_ice", 5),
];
/// The rock of deserts: sandstone over stone and reddish granite.
const HOT: &[(&str, u64)] = &[
    ("minecraft:sandstone", 50),
    ("minecraft:smooth_sandstone", 12),
    ("minecraft:stone", 16),
    ("minecraft:granite", 12),
    ("minecraft:andesite", 10),
];

/// The terracotta Vanilla's badlands rules lay on the ground.
const TERRACOTTA: [&str; 7] = [
    "minecraft:terracotta",
    "minecraft:orange_terracotta",
    "minecraft:yellow_terracotta",
    "minecraft:brown_terracotta",
    "minecraft:red_terracotta",
    "minecraft:white_terracotta",
    "minecraft:light_gray_terracotta",
];

/// The climate a column's rock belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rock {
    Temperate,
    Cold,
    Hot,
}

/// The blocks of the surface hook.
#[derive(Debug)]
pub(super) struct Blocks {
    pub(super) air: BlockId,
    pub(super) water: BlockId,
    /// What the built-in surface rules cover the ground with and SoulGen may replace: grass,
    /// dirt, coarse dirt, podzol.
    soil: [BlockId; 4],
    pub(super) grass: BlockId,
    pub(super) dirt: BlockId,
    pub(super) coarse_dirt: BlockId,
    pub(super) podzol: BlockId,
    pub(super) rooted_dirt: BlockId,
    pub(super) moss: BlockId,
    pub(super) pale_moss: BlockId,
    pub(super) red_sand: BlockId,
    terracotta: [BlockId; TERRACOTTA.len()],
    pub(super) calcite: BlockId,
    pub(super) snow_block: BlockId,
    pub(super) ice: BlockId,
    pub(super) stone: BlockId,
    pub(super) sand: BlockId,
    pub(super) sandstone: BlockId,
    pub(super) gravel: BlockId,
    pub(super) clay: BlockId,
    pub(super) mud: BlockId,
    temperate: Layers,
    cold: Layers,
    hot: Layers,
}

impl Blocks {
    pub(super) fn new(resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        let block = |name: &str| resolver.block(name);
        let layers = |table: &[(&str, u64)]| -> soulgen_core::Result<Layers> {
            table
                .iter()
                .map(|&(name, share)| Ok((block(name)?, share)))
                .collect()
        };
        let (coarse_dirt, podzol) = (block("minecraft:coarse_dirt")?, block("minecraft:podzol")?);
        let (grass, dirt) = (block("minecraft:grass_block")?, block("minecraft:dirt")?);
        let mut terracotta = [BlockId(0); TERRACOTTA.len()];
        for (id, name) in terracotta.iter_mut().zip(TERRACOTTA) {
            *id = block(name)?;
        }
        Ok(Self {
            air: block("minecraft:air")?,
            water: block("minecraft:water")?,
            soil: [grass, dirt, coarse_dirt, podzol],
            grass,
            dirt,
            coarse_dirt,
            podzol,
            rooted_dirt: block("minecraft:rooted_dirt")?,
            moss: block("minecraft:moss_block")?,
            pale_moss: block("minecraft:pale_moss_block")?,
            red_sand: block("minecraft:red_sand")?,
            terracotta,
            calcite: block("minecraft:calcite")?,
            snow_block: block("minecraft:snow_block")?,
            ice: block("minecraft:ice")?,
            stone: block("minecraft:stone")?,
            sand: block("minecraft:sand")?,
            sandstone: block("minecraft:sandstone")?,
            gravel: block("minecraft:gravel")?,
            clay: block("minecraft:clay")?,
            mud: block("minecraft:mud")?,
            temperate: layers(TEMPERATE)?,
            cold: layers(COLD)?,
            hot: layers(HOT)?,
        })
    }

    /// Whether `block` is soil the built-in surface rules laid.
    #[inline]
    pub(super) fn is_soil(&self, block: BlockId) -> bool {
        self.soil.contains(&block)
    }

    /// Whether a beach may cover `block`: soil and the built-in sand.
    #[inline]
    pub(super) fn beach_covers(&self, block: BlockId) -> bool {
        self.is_soil(block) || block == self.sand
    }

    /// Whether bare rock may replace `block` on a steep slope: soil, sand (steep dunes,
    /// beaches) and stone (which then shows layers).
    #[inline]
    pub(super) fn rock_covers(&self, block: BlockId) -> bool {
        self.is_soil(block) || block == self.sand || block == self.stone
    }

    /// Whether `block` is terracotta of the badlands.
    #[inline]
    pub(super) fn is_terracotta(&self, block: BlockId) -> bool {
        self.terracotta.contains(&block)
    }

    /// Whether a bed of a river or lake may cover `block`.
    #[inline]
    pub(super) fn bed_covers(&self, block: BlockId) -> bool {
        self.rock_covers(block) || block == self.gravel || self.is_terracotta(block)
    }

    /// The rock of layer `band` (Y in layers) of climate `rock`, drawn from `seed`; plain stone
    /// without `strata`.
    #[inline]
    pub(super) fn rock(&self, rock: Rock, strata: bool, seed: u64, band: i32) -> BlockId {
        if !strata {
            return self.stone;
        }
        let layers = match rock {
            Rock::Temperate => &self.temperate,
            Rock::Cold => &self.cold,
            Rock::Hot => &self.hot,
        };
        let mut pick = mix64(seed ^ lattice(band, PRIME_Y)) % 100;
        for &(block, share) in layers {
            if pick < share {
                return block;
            }
            pick -= share;
        }
        self.stone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_shares_sum_to_100() {
        for table in [TEMPERATE, COLD, HOT] {
            assert_eq!(table.iter().map(|(_, s)| s).sum::<u64>(), 100);
        }
    }
}
