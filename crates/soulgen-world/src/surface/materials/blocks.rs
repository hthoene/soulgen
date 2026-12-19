//! The blocks the wonder surfaces read and write, resolved once per world, and the vivid strata
//! by climate.

use soulgen_core::block::{BlockId, Resolver};

/// Vivid strata of hot, dry land: the colours of badlands and red-rock canyons.
const VIVID_HOT: &[(&str, u64)] = &[
    ("minecraft:terracotta", 16),
    ("minecraft:orange_terracotta", 18),
    ("minecraft:red_terracotta", 16),
    ("minecraft:yellow_terracotta", 12),
    ("minecraft:white_terracotta", 10),
    ("minecraft:brown_terracotta", 10),
    ("minecraft:granite", 10),
    ("minecraft:smooth_sandstone", 8),
];
/// Vivid strata of temperate land: pink granite, white calcite, grey tuff, brown dripstone.
const VIVID_TEMPERATE: &[(&str, u64)] = &[
    ("minecraft:granite", 18),
    ("minecraft:calcite", 14),
    ("minecraft:tuff", 16),
    ("minecraft:dripstone_block", 10),
    ("minecraft:andesite", 10),
    ("minecraft:orange_terracotta", 8),
    ("minecraft:brown_terracotta", 8),
    ("minecraft:stone", 8),
    ("minecraft:white_terracotta", 8),
];
/// Vivid strata of cold land: pale bands of calcite, diorite and grey terracotta.
const VIVID_COLD: &[(&str, u64)] = &[
    ("minecraft:calcite", 22),
    ("minecraft:tuff", 16),
    ("minecraft:stone", 14),
    ("minecraft:diorite", 12),
    ("minecraft:andesite", 10),
    ("minecraft:dripstone_block", 8),
    ("minecraft:light_gray_terracotta", 10),
    ("minecraft:white_terracotta", 8),
];
/// What wonder materials replace at the surface: what the built-in rules and the hook laid.
const GROUND: [&str; 11] = [
    "minecraft:grass_block",
    "minecraft:dirt",
    "minecraft:coarse_dirt",
    "minecraft:podzol",
    "minecraft:sand",
    "minecraft:red_sand",
    "minecraft:gravel",
    "minecraft:stone",
    "minecraft:snow_block",
    "minecraft:sandstone",
    "minecraft:terracotta",
];

/// The blocks of the wonder surfaces.
#[derive(Debug)]
pub(super) struct Blocks {
    pub(super) air: BlockId,
    pub(super) water: BlockId,
    pub(super) lava: BlockId,
    ground: [BlockId; GROUND.len()],
    terracotta: Vec<BlockId>,
    pub(super) hot: Vec<(BlockId, u64)>,
    pub(super) temperate: Vec<(BlockId, u64)>,
    pub(super) cold: Vec<(BlockId, u64)>,
    pub(super) packed_ice: BlockId,
    pub(super) blue_ice: BlockId,
    pub(super) snow_block: BlockId,
    pub(super) basalt: BlockId,
    pub(super) smooth_basalt: BlockId,
    pub(super) tuff: BlockId,
    pub(super) moss: BlockId,
    pub(super) blackstone: BlockId,
    pub(super) magma: BlockId,
    pub(super) obsidian: BlockId,
    pub(super) calcite: BlockId,
    pub(super) dripstone: BlockId,
}

impl Blocks {
    pub(super) fn new(resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        let block = |name: &str| resolver.block(name);
        let layers = |table: &[(&str, u64)]| -> soulgen_core::Result<Vec<(BlockId, u64)>> {
            table
                .iter()
                .map(|&(name, share)| Ok((block(name)?, share)))
                .collect()
        };
        let mut ground = [BlockId(0); GROUND.len()];
        for (id, name) in ground.iter_mut().zip(GROUND) {
            *id = block(name)?;
        }
        let terracotta = VIVID_HOT
            .iter()
            .chain(VIVID_TEMPERATE)
            .chain(VIVID_COLD)
            .filter(|(name, _)| name.ends_with("terracotta"))
            .map(|&(name, _)| block(name))
            .collect::<soulgen_core::Result<_>>()?;
        Ok(Self {
            air: block("minecraft:air")?,
            water: block("minecraft:water")?,
            lava: block("minecraft:lava")?,
            ground,
            terracotta,
            hot: layers(VIVID_HOT)?,
            temperate: layers(VIVID_TEMPERATE)?,
            cold: layers(VIVID_COLD)?,
            packed_ice: block("minecraft:packed_ice")?,
            blue_ice: block("minecraft:blue_ice")?,
            snow_block: block("minecraft:snow_block")?,
            basalt: block("minecraft:basalt")?,
            smooth_basalt: block("minecraft:smooth_basalt")?,
            tuff: block("minecraft:tuff")?,
            moss: block("minecraft:moss_block")?,
            blackstone: block("minecraft:blackstone")?,
            magma: block("minecraft:magma_block")?,
            obsidian: block("minecraft:obsidian")?,
            calcite: block("minecraft:calcite")?,
            dripstone: block("minecraft:dripstone_block")?,
        })
    }

    /// Whether wonder materials may replace `block`.
    pub(super) fn covers(&self, block: BlockId) -> bool {
        self.ground.contains(&block) || self.terracotta.contains(&block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vivid_shares_sum_to_100() {
        for table in [VIVID_HOT, VIVID_TEMPERATE, VIVID_COLD] {
            assert_eq!(table.iter().map(|(_, s)| s).sum::<u64>(), 100);
        }
    }
}
