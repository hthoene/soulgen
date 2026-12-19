//! The blocks of rock features by biome, and what the features see around them.

use soulgen_core::Result;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::tree::{Canvas, Kinds, Layer, Spot};
use soulgen_noise::hash;

use crate::flora::blocks::{Decor, block, kinds as tree_kinds};

/// Natural ground the features stand on besides what trees know. Cobblestone stays unknown:
/// it marks structures (and Vanilla's own forest rocks).
const MORE_GROUND: [&str; 8] = [
    "sandstone",
    "red_sandstone",
    "orange_terracotta",
    "yellow_terracotta",
    "brown_terracotta",
    "red_terracotta",
    "white_terracotta",
    "light_gray_terracotta",
];

/// What trees and rock features see, with the ground of deserts and badlands.
pub(super) fn kinds(resolver: &dyn Resolver) -> Result<Kinds> {
    let mut kinds = tree_kinds(resolver)?;
    for name in MORE_GROUND {
        kinds.add(block(resolver, name, "")?, Spot::Rock, 0);
    }
    Ok(kinds)
}

/// Blocks with weights, picked by a hash.
#[derive(Debug, Clone, Default)]
pub(super) struct Pick {
    blocks: Vec<(BlockId, u32)>,
    total: u32,
}

impl Pick {
    fn new(resolver: &dyn Resolver, list: &[(&str, u32)]) -> Result<Self> {
        let mut blocks = Vec::with_capacity(list.len());
        let mut total = 0;
        for &(name, weight) in list {
            total += weight;
            blocks.push((block(resolver, name, "")?, total));
        }
        Ok(Self { blocks, total })
    }

    /// The block for hash `h`.
    pub(super) fn get(&self, h: u64) -> BlockId {
        let at = u32::try_from(h % u64::from(self.total.max(1))).unwrap_or(0);
        self.blocks
            .iter()
            .find(|&&(_, upto)| at < upto)
            .or(self.blocks.last())
            .map_or(BlockId(0), |&(b, _)| b)
    }
}

/// The blocks of rock features in one group of biomes.
#[derive(Debug, Clone)]
pub(super) struct Palette {
    /// Solid rock.
    pub(super) rock: Pick,
    /// Loose rock of scree.
    pub(super) scree: Pick,
    /// Rock of erratics: one per boulder, by its seed.
    pub(super) erratic: Pick,
    /// The block of upper faces in wet, old forests (mossy cobblestone), with its share.
    pub(super) mossy: Option<(BlockId, f64)>,
    /// What lies on top (moss carpet, snow), with its share of the top faces.
    pub(super) cap: Option<(BlockId, f64)>,
    /// Horizontal bands by height instead of [`Palette::rock`] (badlands), and a cap rock.
    pub(super) bands: Option<(Vec<BlockId>, BlockId)>,
}

impl Palette {
    /// The rock at `(x, y, z)`: by band or by the hash of the position.
    pub(super) fn rock_at(&self, seed: u64, [x, y, z]: [i32; 3]) -> BlockId {
        if let Some((bands, _)) = &self.bands {
            // Bands 1–3 blocks thick, the same everywhere at one height, like Vanilla's.
            let band = hash::at2(seed ^ 0xba4d, y.div_euclid(2), 0);
            let i = usize::try_from(band % bands.len().max(1) as u64).unwrap_or(0);
            return bands.get(i).copied().unwrap_or(BlockId(0));
        }
        self.rock.get(at3(seed, x, y, z))
    }
}

/// A hash of a block position.
pub(super) fn at3(seed: u64, x: i32, y: i32, z: i32) -> u64 {
    hash::mix64(hash::at2(seed, x, z) ^ hash::mix64(i64::from(y).cast_unsigned()))
}

/// The palettes and which biome uses which.
#[derive(Debug, Clone)]
pub(super) struct Palettes {
    sets: Vec<Palette>,
    /// Per biome id: index into `sets`, or [`NONE`].
    by_biome: Vec<u8>,
    air: BlockId,
    /// What trees lay on the ground: leaf litter, moss, mushrooms.
    loose: Vec<BlockId>,
    /// What termite mounds are built of.
    pub(super) mound: Pick,
}

const NONE: u8 = u8::MAX;

/// Biomes of each palette, in the order [`Palettes::new`] builds them.
const BIOMES: [&[&str]; 8] = [
    // Stone and andesite.
    &[
        "plains",
        "sunflower_plains",
        "meadow",
        "forest",
        "flower_forest",
        "birch_forest",
        "old_growth_birch_forest",
        "cherry_grove",
        "taiga",
        "windswept_forest",
        "dappled_forest",
    ],
    // Mossy.
    &[
        "old_growth_pine_taiga",
        "old_growth_spruce_taiga",
        "dark_forest",
        "jungle",
        "sparse_jungle",
        "bamboo_jungle",
        "swamp",
        "mangrove_swamp",
    ],
    // Snowy.
    &[
        "snowy_plains",
        "ice_spikes",
        "snowy_taiga",
        "grove",
        "snowy_slopes",
        "frozen_peaks",
        "jagged_peaks",
        "snowy_beach",
    ],
    // Granite.
    &["savanna", "savanna_plateau", "windswept_savanna"],
    // Peaks.
    &[
        "stony_peaks",
        "windswept_hills",
        "windswept_gravelly_hills",
        "stony_shore",
    ],
    // Sandstone.
    &["desert", "beach"],
    // Badlands.
    &["badlands", "eroded_badlands", "wooded_badlands"],
    // Pale.
    &["pale_garden"],
];

/// The bands of badlands rock, bottom up.
const BANDS: [&str; 8] = [
    "terracotta",
    "orange_terracotta",
    "yellow_terracotta",
    "brown_terracotta",
    "red_terracotta",
    "white_terracotta",
    "light_gray_terracotta",
    "orange_terracotta",
];

impl Palettes {
    pub(super) fn new(resolver: &dyn Resolver) -> Result<Self> {
        let sets = Self::sets(resolver)?;
        let mut by_biome = Vec::new();
        for (i, names) in BIOMES.iter().enumerate() {
            for name in *names {
                let id = resolver.biome(&format!("minecraft:{name}"))?.0 as usize;
                if by_biome.len() <= id {
                    by_biome.resize(id + 1, NONE);
                }
                if let Some(slot) = by_biome.get_mut(id) {
                    *slot = u8::try_from(i).unwrap_or(NONE);
                }
            }
        }
        let decor = Decor::new(resolver)?;
        let mut loose = decor.leaf_litter.to_vec();
        loose.extend(decor.mushrooms);
        loose.extend([decor.moss_carpet, decor.pale_moss_carpet]);
        Ok(Self {
            sets,
            by_biome,
            air: block(resolver, "air", "")?,
            loose,
            mound: Pick::new(resolver, &[("coarse_dirt", 5), ("terracotta", 3)])?,
        })
    }

    /// The rock palettes, in the order of [`BIOMES`].
    fn sets(resolver: &dyn Resolver) -> Result<Vec<Palette>> {
        let pick = |list: &[(&str, u32)]| Pick::new(resolver, list);
        let erratic = pick(&[
            ("granite", 3),
            ("diorite", 3),
            ("andesite", 3),
            ("stone", 2),
        ])?;
        let plain = |rock: Pick, scree: Pick| Palette {
            rock,
            scree,
            erratic: erratic.clone(),
            mossy: None,
            cap: None,
            bands: None,
        };
        let moss = block(resolver, "moss_carpet", "")?;
        let snow = block(resolver, "snow", "layers=1")?;
        let stone_scree = pick(&[
            ("gravel", 4),
            ("andesite", 2),
            ("cobblestone", 2),
            ("stone", 2),
        ])?;
        Ok(vec![
            plain(
                pick(&[("stone", 6), ("andesite", 3), ("diorite", 1)])?,
                stone_scree.clone(),
            ),
            Palette {
                mossy: Some((block(resolver, "mossy_cobblestone", "")?, 0.6)),
                cap: Some((moss, 0.35)),
                ..plain(
                    pick(&[
                        ("stone", 4),
                        ("mossy_cobblestone", 3),
                        ("cobblestone", 2),
                        ("andesite", 2),
                    ])?,
                    pick(&[
                        ("gravel", 3),
                        ("mossy_cobblestone", 2),
                        ("cobblestone", 2),
                        ("stone", 2),
                    ])?,
                )
            },
            Palette {
                cap: Some((snow, 0.85)),
                ..plain(
                    pick(&[("stone", 5), ("andesite", 3), ("diorite", 1)])?,
                    pick(&[("gravel", 3), ("stone", 3), ("andesite", 2)])?,
                )
            },
            plain(
                pick(&[("granite", 5), ("stone", 2), ("andesite", 2)])?,
                pick(&[("gravel", 2), ("granite", 4), ("coarse_dirt", 2)])?,
            ),
            plain(
                pick(&[("stone", 5), ("andesite", 3), ("calcite", 1), ("tuff", 1)])?,
                pick(&[("gravel", 4), ("stone", 3), ("andesite", 2), ("calcite", 1)])?,
            ),
            Palette {
                erratic: pick(&[("sandstone", 1)])?,
                ..plain(
                    pick(&[("sandstone", 1)])?,
                    pick(&[("sand", 4), ("sandstone", 4)])?,
                )
            },
            Palette {
                erratic: pick(&[("red_sandstone", 1)])?,
                bands: Some((
                    BANDS
                        .iter()
                        .map(|n| block(resolver, n, ""))
                        .collect::<Result<Vec<_>>>()?,
                    block(resolver, "red_sandstone", "")?,
                )),
                ..plain(
                    pick(&[("terracotta", 1)])?,
                    pick(&[
                        ("red_sand", 4),
                        ("terracotta", 2),
                        ("orange_terracotta", 2),
                        ("red_sandstone", 2),
                    ])?,
                )
            },
            Palette {
                cap: Some((block(resolver, "pale_moss_carpet", "")?, 0.4)),
                ..plain(pick(&[("stone", 5), ("andesite", 3)])?, stone_scree)
            },
        ])
    }

    /// Clears plants and what trees lay on the ground at `(x, y, z)`, and a tall plant's upper
    /// half above it.
    pub(super) fn clear(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3]) {
        let Some(block) = c.get(x, y, z) else {
            return;
        };
        let plant = c.spot(x, y, z) == Spot::Plant;
        if plant || self.loose.contains(&block) {
            c.place(x, y, z, self.air, Layer::Clear);
        }
        if plant && c.spot(x, y + 1, z) == Spot::Plant {
            c.place(x, y + 1, z, self.air, Layer::Clear);
        }
    }

    /// The palette of biome `biome`; `None` where no rock features grow (oceans, rivers,
    /// mushroom fields, caves).
    pub(super) fn of(&self, biome: u32) -> Option<&Palette> {
        let i = *self.by_biome.get(biome as usize)?;
        self.sets.get(usize::from(i))
    }

    /// Whether `biome` is a badlands biome (its spires are hoodoos).
    pub(super) fn banded(&self, biome: u32) -> bool {
        self.of(biome).is_some_and(|p| p.bands.is_some())
    }
}
