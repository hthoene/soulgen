//! Biome colours: one distinct colour per biome for the biome map, and the grass, foliage and
//! water colours that tint blocks (close to Vanilla's colour maps and biome overrides).

use crate::material::Rgb;

/// The colours of one biome.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BiomeColors {
    /// Name without the `minecraft:` namespace.
    pub(crate) name: &'static str,
    /// Colour on the biome map.
    pub(crate) map: Rgb,
    pub(crate) grass: Rgb,
    pub(crate) foliage: Rgb,
    pub(crate) water: Rgb,
}

const WATER: Rgb = [63, 118, 228];
const TEMPERATE: (Rgb, Rgb) = ([145, 189, 89], [119, 171, 47]);
const SNOWY: (Rgb, Rgb) = ([128, 180, 151], [96, 161, 123]);
const DRY: (Rgb, Rgb) = ([191, 183, 85], [174, 164, 42]);
const FOREST: (Rgb, Rgb) = ([121, 192, 90], [89, 174, 48]);
const TAIGA: (Rgb, Rgb) = ([134, 183, 131], [104, 164, 100]);
const HILLS: (Rgb, Rgb) = ([138, 182, 137], [109, 163, 107]);
const JUNGLE: (Rgb, Rgb) = ([89, 201, 60], [48, 187, 11]);
const BADLANDS: (Rgb, Rgb) = ([144, 129, 77], [158, 129, 77]);

const fn b(name: &'static str, map: Rgb, (grass, foliage): (Rgb, Rgb), water: Rgb) -> BiomeColors {
    BiomeColors {
        name,
        map,
        grass,
        foliage,
        water,
    }
}

/// Every overworld biome; the biome map shows unknown ones grey.
pub(crate) const BIOMES: &[BiomeColors] = &[
    b("plains", [141, 179, 96], TEMPERATE, WATER),
    b("sunflower_plains", [181, 219, 136], TEMPERATE, WATER),
    b("snowy_plains", [240, 248, 255], SNOWY, WATER),
    b("ice_spikes", [180, 220, 220], SNOWY, WATER),
    b("desert", [250, 148, 24], DRY, WATER),
    b(
        "swamp",
        [7, 249, 178],
        ([106, 112, 57], [106, 112, 57]),
        [97, 123, 100],
    ),
    b(
        "mangrove_swamp",
        [36, 196, 142],
        ([106, 112, 57], [141, 177, 39]),
        [58, 122, 106],
    ),
    b("forest", [5, 102, 33], FOREST, WATER),
    b("flower_forest", [45, 142, 73], FOREST, WATER),
    b(
        "birch_forest",
        [48, 116, 68],
        ([136, 187, 103], [107, 169, 65]),
        WATER,
    ),
    b(
        "old_growth_birch_forest",
        [88, 156, 108],
        ([136, 187, 103], [107, 169, 65]),
        WATER,
    ),
    b(
        "dark_forest",
        [64, 81, 26],
        ([80, 122, 50], [89, 174, 48]),
        WATER,
    ),
    b(
        "pale_garden",
        [155, 165, 150],
        ([119, 130, 114], [135, 141, 118]),
        [118, 136, 157],
    ),
    b("dappled_forest", [96, 128, 56], FOREST, WATER),
    b("taiga", [11, 102, 89], TAIGA, WATER),
    b("snowy_taiga", [49, 85, 74], SNOWY, WATER),
    b(
        "old_growth_pine_taiga",
        [89, 102, 81],
        ([134, 184, 127], [104, 165, 95]),
        WATER,
    ),
    b(
        "old_growth_spruce_taiga",
        [129, 142, 121],
        ([134, 184, 127], [104, 165, 95]),
        WATER,
    ),
    b("savanna", [189, 178, 95], DRY, WATER),
    b("savanna_plateau", [167, 157, 100], DRY, WATER),
    b("windswept_savanna", [229, 218, 135], DRY, WATER),
    b("windswept_hills", [96, 96, 96], HILLS, WATER),
    b("windswept_gravelly_hills", [136, 136, 136], HILLS, WATER),
    b("windswept_forest", [34, 85, 28], HILLS, WATER),
    b("jungle", [83, 123, 9], JUNGLE, WATER),
    b(
        "sparse_jungle",
        [98, 139, 23],
        ([100, 199, 63], [62, 184, 15]),
        WATER,
    ),
    b("bamboo_jungle", [118, 142, 20], JUNGLE, WATER),
    b("badlands", [217, 69, 21], BADLANDS, WATER),
    b("eroded_badlands", [255, 109, 61], BADLANDS, WATER),
    b("wooded_badlands", [176, 151, 101], BADLANDS, WATER),
    b(
        "meadow",
        [96, 164, 69],
        ([131, 187, 109], [99, 169, 72]),
        [14, 78, 207],
    ),
    b(
        "cherry_grove",
        [255, 145, 200],
        ([182, 219, 97], [182, 219, 97]),
        [93, 183, 239],
    ),
    b("grove", [71, 114, 108], SNOWY, WATER),
    b("snowy_slopes", [196, 196, 196], SNOWY, WATER),
    b("frozen_peaks", [176, 179, 206], SNOWY, WATER),
    b("jagged_peaks", [220, 220, 240], SNOWY, WATER),
    b(
        "stony_peaks",
        [123, 143, 116],
        ([154, 190, 75], [130, 172, 30]),
        WATER,
    ),
    b("river", [0, 0, 255], TEMPERATE, WATER),
    b("frozen_river", [130, 170, 255], SNOWY, [57, 56, 201]),
    b("beach", [250, 222, 85], TEMPERATE, WATER),
    b("snowy_beach", [250, 240, 192], SNOWY, [61, 87, 214]),
    b("stony_shore", [162, 162, 132], HILLS, WATER),
    b("warm_ocean", [0, 0, 172], TEMPERATE, [67, 213, 238]),
    b("lukewarm_ocean", [0, 0, 144], TEMPERATE, [69, 173, 242]),
    b("deep_lukewarm_ocean", [0, 0, 64], TEMPERATE, [69, 173, 242]),
    b("ocean", [0, 0, 112], TEMPERATE, WATER),
    b("deep_ocean", [0, 0, 48], TEMPERATE, WATER),
    b("cold_ocean", [32, 32, 112], TEMPERATE, [61, 87, 214]),
    b("deep_cold_ocean", [32, 32, 56], TEMPERATE, [61, 87, 214]),
    b("frozen_ocean", [112, 112, 214], SNOWY, [57, 56, 201]),
    b("deep_frozen_ocean", [64, 64, 144], SNOWY, [57, 56, 201]),
    b(
        "mushroom_fields",
        [255, 0, 255],
        ([85, 201, 63], [43, 187, 15]),
        WATER,
    ),
    b("dripstone_caves", [134, 96, 67], TEMPERATE, WATER),
    b("lush_caves", [112, 200, 50], TEMPERATE, WATER),
    b("deep_dark", [20, 40, 50], TEMPERATE, WATER),
    b("sulfur_caves", [210, 200, 60], TEMPERATE, WATER),
    b("ice_caves", [150, 210, 235], SNOWY, WATER),
];

/// Colours of a biome that is not in the table.
const UNKNOWN: BiomeColors = b("unknown", [128, 128, 128], TEMPERATE, WATER);

/// The colours of a biome by its namespaced name.
pub(crate) fn colors(name: &str) -> BiomeColors {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    BIOMES
        .iter()
        .find(|b| b.name == short)
        .copied()
        .unwrap_or(UNKNOWN)
}
