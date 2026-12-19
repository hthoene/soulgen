//! The blocks of rock features by biome, and what the features see around them.

use soulgen_core::Result;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::tree::{Canvas, Kinds, Layer, Spot};
use soulgen_noise::hash;

use crate::flora::blocks::{Decor, block, kinds as tree_kinds};

/// Natural ground the features stand on besides what trees know: rock and ores bared at the
/// surface (sulfur caves' too), the ground of deserts and badlands, and Vanilla's mossy forest
/// rocks. Cobblestone stays unknown: it marks structures.
const MORE_GROUND: [&str; 26] = [
    "sandstone",
    "red_sandstone",
    "orange_terracotta",
    "yellow_terracotta",
    "brown_terracotta",
    "red_terracotta",
    "white_terracotta",
    "light_gray_terracotta",
    "powder_snow",
    "mossy_cobblestone",
    "coal_ore",
    "iron_ore",
    "copper_ore",
    "gold_ore",
    "redstone_ore[lit=false]",
    "lapis_ore",
    "diamond_ore",
    "emerald_ore",
    "deepslate_coal_ore",
    "deepslate_iron_ore",
    "deepslate_copper_ore",
    "deepslate_gold_ore",
    "deepslate_redstone_ore[lit=false]",
    "deepslate_lapis_ore",
    "sulfur",
    "cinnabar",
];

/// Vanilla's vegetation that features grow over like the plants trees know, with every value
/// of its properties: a feature clears what stands on its rock.
const MORE_PLANTS: [(&str, &[Property]); 13] = [
    (
        "wildflowers",
        &[("facing", &SIDES), ("flower_amount", &AMOUNTS)],
    ),
    (
        "pink_petals",
        &[("facing", &SIDES), ("flower_amount", &AMOUNTS)],
    ),
    (
        "bamboo",
        &[
            ("age", &["0", "1"]),
            ("leaves", &["large", "none", "small"]),
            ("stage", &["0", "1"]),
        ],
    ),
    ("bamboo_sapling", &[]),
    ("sweet_berry_bush", &[("age", AGES.split_at(4).0)]),
    ("sugar_cane", &[("age", AGES.split_at(16).0)]),
    ("cactus", &[("age", AGES.split_at(16).0)]),
    ("cactus_flower", &[]),
    ("melon", &[]),
    ("pumpkin", &[]),
    ("pale_hanging_moss", &[("tip", &BOOLS)]),
    ("cave_vines_plant", &[("berries", &BOOLS)]),
    ("cave_vines", &[("age", &AGES), ("berries", &BOOLS)]),
];

/// A block property and every value it takes.
type Property = (&'static str, &'static [&'static str]);

const SIDES: [&str; 4] = ["north", "east", "south", "west"];
const AMOUNTS: [&str; 4] = ["1", "2", "3", "4"];
const BOOLS: [&str; 2] = ["false", "true"];
const AGES: [&str; 26] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25",
];

/// What trees and rock features see, with the ground and vegetation trees do not know.
pub(crate) fn kinds(resolver: &dyn Resolver) -> Result<Kinds> {
    let mut kinds = tree_kinds(resolver)?;
    for name in MORE_GROUND {
        let (name, properties) = name
            .strip_suffix(']')
            .and_then(|n| n.split_once('['))
            .unwrap_or((name, ""));
        kinds.add(block(resolver, name, properties)?, Spot::Rock, 0);
    }
    for (name, properties) in MORE_PLANTS {
        let mut states = vec![String::new()];
        for (key, values) in properties {
            states = states
                .iter()
                .flat_map(|s| {
                    let sep = if s.is_empty() { "" } else { "," };
                    values.iter().map(move |v| format!("{s}{sep}{key}={v}"))
                })
                .collect();
        }
        for properties in states {
            kinds.add(block(resolver, name, &properties)?, Spot::Plant, 0);
        }
    }
    Ok(kinds)
}

/// The most blocks a plant stands tall (bamboo).
const TALLEST_PLANT: i32 = 16;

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
    /// The bleached wood of dead trees: per kind, its logs along X, Y and Z.
    dead_wood: [[BlockId; 3]; 2],
}

/// The bleached wood of dead trees, by weight in [`Palettes::dead_wood`]: stripped birch twice
/// as often as stripped pale oak.
const DEAD_WOOD: [&str; 2] = ["stripped_birch_log", "stripped_pale_oak_log"];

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
            dead_wood: [logs(resolver, DEAD_WOOD[0])?, logs(resolver, DEAD_WOOD[1])?],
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

    /// Clears plants and what trees lay on the ground at `(x, y, z)`, and the rest of a tall
    /// plant above it.
    pub(super) fn clear(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3]) {
        let Some(block) = c.get(x, y, z) else {
            return;
        };
        if self.loose.contains(&block) {
            c.place(x, y, z, self.air, Layer::Clear);
        }
        self.clear_plants(c, [x, y, z]);
    }

    /// Clears the plant at `(x, y, z)` and what stands of it above (bamboo, cactus, sugar
    /// cane): nothing is left standing on rock it cannot grow on.
    pub(super) fn clear_plants(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3]) {
        for y in y..y + TALLEST_PLANT {
            if c.spot(x, y, z) != Spot::Plant {
                break;
            }
            c.place(x, y, z, self.air, Layer::Clear);
        }
    }

    /// The palette of biome `biome`; `None` where no rock features grow (oceans, rivers,
    /// mushroom fields, caves).
    pub(super) fn of(&self, biome: u32) -> Option<&Palette> {
        let i = *self.by_biome.get(biome as usize)?;
        self.sets.get(usize::from(i))
    }

    /// The logs along X, Y and Z of a dead tree with seed `seed`.
    pub(super) fn dead_wood(&self, seed: u64) -> [BlockId; 3] {
        let [birch, pale] = self.dead_wood;
        if seed.is_multiple_of(3) { pale } else { birch }
    }

    /// Whether vines and moss grow on the cliffs of `biome` by themselves (`true`: humid
    /// forests, jungles and swamps) or near water (`false`: temperate land and mountains);
    /// `None` where they do not (cold, dry, oceans).
    pub(super) fn humid(&self, biome: u32) -> Option<bool> {
        match *self.by_biome.get(biome as usize)? {
            1 => Some(true),
            0 | 4 | 7 => Some(false),
            _ => None,
        }
    }

    /// Whether `biome` is a badlands biome (its spires are hoodoos).
    pub(super) fn banded(&self, biome: u32) -> bool {
        self.of(biome).is_some_and(|p| p.bands.is_some())
    }
}

/// The logs of `name` along X, Y and Z.
fn logs(resolver: &dyn Resolver, name: &str) -> Result<[BlockId; 3]> {
    Ok([
        block(resolver, name, "axis=x")?,
        block(resolver, name, "axis=y")?,
        block(resolver, name, "axis=z")?,
    ])
}
