//! How blocks look: a colour for the top and the sides, how they let light through and which
//! biome colour tints them. Natural blocks have hand-picked colours close to their textures'
//! averages; everything else (mostly structure blocks) is derived from its name.

/// An sRGB colour.
pub(crate) type Rgb = [u8; 3];

/// How a block takes part in a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Not drawn (air, light, barrier).
    Air,
    /// A full, opaque block.
    Solid,
    /// Tree trunks and mushroom caps: opaque, but not the ground.
    Trunk,
    /// Leaves: opaque enough to be the surface.
    Foliage,
    /// Something small on top of a block (grass, flowers, snow layer, carpet): blended over
    /// what lies below with `cover` / 255; it never counts as the ground.
    Cover,
    /// Water and the water-only blocks (bubble columns).
    Water,
    /// Plants that only grow in water (kelp, seagrass, corals): water with a tinge.
    WaterPlant,
}

/// Which biome colour multiplies a block's colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tint {
    None,
    Grass,
    Foliage,
    Water,
}

/// The look of one block state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Material {
    pub(crate) top: Rgb,
    pub(crate) side: Rgb,
    pub(crate) kind: Kind,
    pub(crate) tint: Tint,
    /// Opacity of a [`Kind::Cover`] block, 0..=255.
    pub(crate) cover: u8,
}

const fn solid(c: Rgb) -> Material {
    Material {
        top: c,
        side: c,
        kind: Kind::Solid,
        tint: Tint::None,
        cover: 255,
    }
}

const fn trunk(c: Rgb) -> Material {
    Material {
        top: c,
        side: c,
        kind: Kind::Trunk,
        tint: Tint::None,
        cover: 255,
    }
}

const fn cover(c: Rgb, cover: u8) -> Material {
    Material {
        top: c,
        side: c,
        kind: Kind::Cover,
        tint: Tint::None,
        cover,
    }
}

const fn leaves(c: Rgb) -> Material {
    Material {
        top: c,
        side: c,
        kind: Kind::Foliage,
        tint: Tint::None,
        cover: 255,
    }
}

const fn tinted(mut m: Material, tint: Tint) -> Material {
    m.tint = tint;
    m
}

const AIR: Material = Material {
    top: [0; 3],
    side: [0; 3],
    kind: Kind::Air,
    tint: Tint::None,
    cover: 0,
};
/// Biome colours are multiplied in: tinted blocks keep their texture's average grey here.
const TINT_GREY: Rgb = [200, 200, 200];
/// Leaf textures are darker and full of holes.
const LEAF_GREY: Rgb = [150, 150, 150];
pub(crate) const WATER: Material = Material {
    top: [255; 3],
    side: [255; 3],
    kind: Kind::Water,
    tint: Tint::Water,
    cover: 255,
};

/// The material of a block state by its name (without properties).
pub(crate) fn material(name: &str) -> Material {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    natural(name)
        .or_else(|| derived(name))
        .unwrap_or_else(|| fallback(name))
}

/// Terrain blocks with hand-picked colours.
#[expect(clippy::too_many_lines, reason = "a colour table, one line per block")]
fn natural(name: &str) -> Option<Material> {
    Some(match name {
        "air" | "cave_air" | "void_air" | "light" | "barrier" | "structure_void" => AIR,
        "water" | "bubble_column" => WATER,
        "lava" => solid([207, 92, 20]),
        "stone" | "infested_stone" | "smooth_stone" => solid([125, 125, 125]),
        "deepslate" | "infested_deepslate" | "reinforced_deepslate" => solid([80, 80, 82]),
        "granite" => solid([149, 103, 85]),
        "diorite" => solid([188, 188, 188]),
        "andesite" => solid([136, 136, 137]),
        "calcite" => solid([223, 224, 220]),
        "tuff" => solid([108, 109, 102]),
        "dripstone_block" | "pointed_dripstone" => solid([134, 107, 92]),
        "smooth_basalt" => solid([72, 72, 78]),
        "basalt" | "polished_basalt" => solid([80, 81, 86]),
        "bedrock" => solid([85, 85, 85]),
        "dirt" => solid([134, 96, 67]),
        "coarse_dirt" => solid([119, 85, 59]),
        "rooted_dirt" => solid([144, 103, 76]),
        "podzol" => Material {
            top: [91, 63, 24],
            ..solid([134, 96, 67])
        },
        "mycelium" => Material {
            top: [111, 99, 105],
            ..solid([134, 96, 67])
        },
        "grass_block" => Material {
            top: TINT_GREY,
            side: [134, 96, 67],
            kind: Kind::Solid,
            tint: Tint::Grass,
            cover: 255,
        },
        "dirt_path" => solid([148, 122, 65]),
        "farmland" => solid([110, 75, 45]),
        "mud" => solid([60, 57, 60]),
        "packed_mud" => solid([142, 106, 79]),
        "muddy_mangrove_roots" => solid([68, 58, 48]),
        "mangrove_roots" => cover([74, 59, 38], 200),
        "sand" | "suspicious_sand" => solid([219, 207, 163]),
        "red_sand" => solid([190, 102, 33]),
        "gravel" | "suspicious_gravel" => solid([131, 127, 126]),
        "clay" => solid([160, 166, 179]),
        "snow_block" | "powder_snow" => solid([249, 254, 254]),
        "snow" => cover([249, 254, 254], 255),
        "ice" => solid([145, 183, 253]),
        "packed_ice" => solid([141, 180, 250]),
        "blue_ice" => solid([116, 167, 253]),
        "obsidian" => solid([15, 10, 24]),
        "crying_obsidian" => solid([32, 10, 60]),
        "magma_block" => solid([142, 63, 31]),
        "moss_block" => solid([89, 109, 45]),
        "moss_carpet" => cover([89, 109, 45], 255),
        "terracotta" => solid([152, 94, 68]),
        "amethyst_block" | "budding_amethyst" => solid([133, 98, 191]),
        "sculk" | "sculk_catalyst" | "sculk_shrieker" | "sculk_sensor" => solid([12, 29, 36]),
        "sculk_vein" => cover([12, 29, 36], 120),
        "bone_block" => solid([229, 225, 207]),
        "cactus" => solid([85, 127, 43]),
        "bamboo" => leaves([93, 144, 19]),
        "sugar_cane" => cover([148, 192, 101], 160),
        "pumpkin" => solid([198, 118, 24]),
        "melon" => solid([111, 145, 30]),
        "red_mushroom_block" => trunk([200, 46, 45]),
        "brown_mushroom_block" => trunk([149, 111, 81]),
        "mushroom_stem" => trunk([203, 196, 185]),
        "sulfur" | "potent_sulfur" => solid([206, 190, 64]),
        "sulfur_spike" => cover([206, 190, 64], 160),
        "cinnabar" => solid([160, 52, 46]),
        "short_grass" => tinted(cover(TINT_GREY, 90), Tint::Grass),
        "tall_grass" => tinted(cover(TINT_GREY, 130), Tint::Grass),
        "fern" | "large_fern" => tinted(cover(TINT_GREY, 110), Tint::Grass),
        "bush" => tinted(cover(TINT_GREY, 150), Tint::Foliage),
        "vine" => tinted(cover(LEAF_GREY, 150), Tint::Foliage),
        "lily_pad" => cover([32, 128, 48], 230),
        "leaf_litter" => cover([160, 110, 60], 150),
        "dead_bush" | "short_dry_grass" | "tall_dry_grass" => cover([150, 120, 70], 90),
        "glow_lichen" => cover([112, 131, 121], 60),
        "hanging_roots" => cover([161, 115, 91], 60),
        "sweet_berry_bush" => cover([60, 95, 50], 150),
        "firefly_bush" => cover([70, 90, 50], 150),
        "pink_petals" => cover([245, 170, 210], 170),
        "wildflowers" => cover([240, 220, 100], 120),
        "spore_blossom" | "cave_vines" | "cave_vines_plant" => cover([100, 120, 40], 120),
        "azalea" => cover([95, 120, 45], 200),
        "flowering_azalea" => cover([125, 115, 90], 200),
        "big_dripleaf" | "big_dripleaf_stem" | "small_dripleaf" => cover([94, 130, 40], 160),
        "cocoa" => cover([150, 90, 40], 120),
        "spruce_leaves" => leaves([97, 153, 97]),
        "birch_leaves" => leaves([128, 167, 85]),
        "cherry_leaves" => leaves([229, 172, 194]),
        "azalea_leaves" => leaves([90, 114, 44]),
        "flowering_azalea_leaves" => leaves([110, 112, 70]),
        "pale_oak_leaves" => leaves([160, 167, 155]),
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves"
        | "mangrove_leaves" => tinted(leaves(LEAF_GREY), Tint::Foliage),
        "kelp" | "kelp_plant" => water_plant([82, 120, 40]),
        "seagrass" | "tall_seagrass" => water_plant([60, 130, 50]),
        "sea_pickle" => water_plant([100, 110, 40]),
        "prismarine" => solid([99, 156, 151]),
        "prismarine_bricks" => solid([99, 171, 158]),
        "dark_prismarine" => solid([51, 91, 75]),
        "sea_lantern" => solid([172, 199, 190]),
        "coal_ore" => solid([105, 105, 105]),
        "iron_ore" => solid([136, 129, 122]),
        "copper_ore" => solid([124, 125, 120]),
        "gold_ore" => solid([145, 133, 106]),
        "redstone_ore" => solid([140, 110, 110]),
        "lapis_ore" => solid([99, 111, 133]),
        "diamond_ore" => solid([121, 141, 140]),
        "emerald_ore" => solid([108, 136, 115]),
        _ => return None,
    })
}

const fn water_plant(c: Rgb) -> Material {
    Material {
        top: c,
        side: c,
        kind: Kind::WaterPlant,
        tint: Tint::None,
        cover: 255,
    }
}

/// Dye colours, the prefix of coloured blocks.
const DYES: [(&str, Rgb); 16] = [
    ("light_blue_", [58, 175, 217]),
    ("light_gray_", [142, 142, 134]),
    ("white_", [233, 236, 236]),
    ("orange_", [240, 118, 19]),
    ("magenta_", [189, 68, 179]),
    ("yellow_", [248, 197, 39]),
    ("lime_", [112, 185, 25]),
    ("pink_", [237, 141, 172]),
    ("gray_", [62, 68, 71]),
    ("cyan_", [21, 137, 145]),
    ("purple_", [121, 42, 172]),
    ("blue_", [53, 57, 157]),
    ("brown_", [114, 71, 40]),
    ("green_", [84, 109, 27]),
    ("red_", [160, 39, 34]),
    ("black_", [20, 21, 25]),
];

/// Wood types: planks and log (bark) colours.
const WOODS: [(&str, Rgb, Rgb); 13] = [
    ("dark_oak", [66, 43, 20], [60, 46, 26]),
    ("pale_oak", [227, 217, 214], [87, 77, 75]),
    ("oak", [162, 130, 78], [109, 85, 50]),
    ("spruce", [114, 84, 48], [58, 37, 16]),
    ("birch", [192, 175, 121], [216, 215, 210]),
    ("jungle", [160, 115, 80], [85, 67, 25]),
    ("acacia", [168, 90, 50], [103, 96, 86]),
    ("mangrove", [117, 54, 48], [84, 66, 36]),
    ("cherry", [226, 178, 172], [54, 33, 44]),
    ("poplar", [214, 190, 140], [176, 170, 152]),
    ("bamboo", [193, 173, 80], [127, 144, 58]),
    ("crimson", [101, 48, 70], [92, 25, 29]),
    ("warped", [43, 104, 99], [58, 58, 77]),
];

/// Stone-like materials by a part of their name, first match wins.
const STONES: [(&str, Rgb); 22] = [
    ("deepslate", [72, 72, 74]),
    ("blackstone", [42, 36, 41]),
    ("mossy", [100, 118, 95]),
    ("mud_brick", [137, 103, 79]),
    ("stone_brick", [122, 121, 122]),
    ("nether_brick", [44, 21, 26]),
    ("brick", [150, 97, 83]),
    ("cobblestone", [127, 127, 127]),
    ("red_sandstone", [181, 98, 31]),
    ("sandstone", [216, 203, 155]),
    ("prismarine", [99, 156, 151]),
    ("quartz", [235, 229, 222]),
    ("purpur", [169, 125, 169]),
    ("end_stone", [219, 222, 158]),
    ("tuff", [108, 109, 102]),
    ("granite", [154, 106, 89]),
    ("diorite", [188, 188, 188]),
    ("andesite", [132, 134, 133]),
    ("resin", [217, 99, 25]),
    ("basalt", [80, 81, 86]),
    ("netherrack", [97, 38, 38]),
    ("stone", [125, 125, 125]),
];

/// Blocks named after a material: coloured, wooden, copper and stone variants.
fn derived(name: &str) -> Option<Material> {
    let small = is_small(name);
    let shape = |c: Rgb| if small { cover(c, 70) } else { solid(c) };
    if name.ends_with("glass") || name.ends_with("glass_pane") {
        let c = DYES
            .iter()
            .find(|(p, _)| name.starts_with(p))
            .map_or([175, 213, 219], |(_, c)| *c);
        return Some(cover(c, 90));
    }
    let not_dyed = ["sand", "mushroom", "nether"]
        .iter()
        .any(|n| name.contains(n));
    if let Some((_, dye)) = DYES.iter().find(|(p, _)| name.starts_with(p))
        && !not_dyed
    {
        if name.ends_with("terracotta") && !name.contains("glazed") {
            return Some(shape(mix(*dye, [152, 94, 68], 0.55)));
        }
        return Some(shape(*dye));
    }
    if let Some((_, planks, bark)) = WOODS.iter().find(|(p, _, _)| name.contains(p)) {
        let barky = name.ends_with("_log") || name.ends_with("_wood") || name.ends_with("_stem");
        let barky = barky && !name.starts_with("stripped_");
        return Some(if barky { trunk(*bark) } else { shape(*planks) });
    }
    if name.contains("copper") {
        let c = if name.contains("oxidized") {
            [82, 162, 132]
        } else if name.contains("weathered") {
            [108, 153, 110]
        } else if name.contains("exposed") {
            [161, 125, 103]
        } else {
            [192, 107, 79]
        };
        return Some(shape(c));
    }
    if let Some(ore) = name
        .strip_prefix("deepslate_")
        .filter(|n| n.ends_with("_ore"))
    {
        return natural(ore).map(|m| solid(mix(m.top, [80, 80, 82], 0.5)));
    }
    STONES
        .iter()
        .find(|(p, _)| name.contains(p))
        .map(|(_, c)| shape(*c))
}

/// Blocks much smaller than a full block.
fn is_small(name: &str) -> bool {
    const SMALL: [&str; 18] = [
        "_button",
        "_pressure_plate",
        "_carpet",
        "_sapling",
        "_tulip",
        "_torch",
        "torch",
        "_sign",
        "_banner",
        "rail",
        "_candle",
        "candle",
        "lantern",
        "_head",
        "_skull",
        "_bud",
        "_cluster",
        "_coral_fan",
    ];
    SMALL.iter().any(|s| name.ends_with(s))
        || name.starts_with("potted_")
        || name.contains("redstone_wire")
}

/// Anything else: small things are faint covers, the rest a solid grey with a hue from its name.
fn fallback(name: &str) -> Material {
    const FLOWERS: [(&str, Rgb); 12] = [
        ("dandelion", [255, 236, 79]),
        ("poppy", [237, 48, 44]),
        ("blue_orchid", [47, 162, 168]),
        ("allium", [190, 140, 240]),
        ("azure_bluet", [240, 240, 240]),
        ("tulip", [240, 120, 60]),
        ("oxeye_daisy", [240, 240, 230]),
        ("cornflower", [70, 105, 225]),
        ("lily_of_the_valley", [240, 240, 240]),
        ("sunflower", [245, 200, 30]),
        ("lilac", [200, 150, 200]),
        ("peony", [235, 180, 220]),
    ];
    if let Some((_, c)) = FLOWERS.iter().find(|(f, _)| name.contains(f)) {
        return cover(*c, 120);
    }
    if name == "rose_bush" {
        return cover([200, 40, 50], 120);
    }
    if name.contains("coral") {
        let c = coral(name);
        return if name.ends_with("_block") {
            solid(c)
        } else {
            water_plant(c)
        };
    }
    if is_small(name)
        || name.contains("mushroom")
        || name.contains("roots")
        || name.contains("sprouts")
    {
        return cover([150, 130, 110], 70);
    }
    let hash = name
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    let [a, b, c, _] = hash.to_le_bytes();
    solid([110 + a % 40, 110 + b % 40, 110 + c % 40])
}

fn coral(name: &str) -> Rgb {
    if name.starts_with("dead_") {
        [130, 123, 119]
    } else if name.contains("tube") {
        [49, 87, 207]
    } else if name.contains("brain") {
        [207, 91, 159]
    } else if name.contains("bubble") {
        [165, 26, 162]
    } else if name.contains("fire") {
        [164, 35, 47]
    } else {
        [216, 200, 66]
    }
}

/// `a * (1 - t) + b * t` per channel.
pub(crate) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| to_u8(f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t))
}

/// Each channel times `f` (a brightness factor).
pub(crate) fn scale(c: Rgb, f: f32) -> Rgb {
    c.map(|v| to_u8(f32::from(v) * f))
}

/// Multiplies two colours (a tint onto a grey texture).
pub(crate) fn multiply(a: Rgb, b: Rgb) -> Rgb {
    std::array::from_fn(|i| to_u8(f32::from(a[i]) * f32::from(b[i]) / 255.0))
}

/// A block coordinate or count as a float (exact: they stay far below 2^24).
#[expect(
    clippy::cast_precision_loss,
    reason = "block coordinates stay far below 2^24"
)]
pub(crate) fn as_f32(v: i32) -> f32 {
    v as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
pub(crate) fn to_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_resolve_to_sensible_kinds() {
        assert_eq!(material("minecraft:cave_air").kind, Kind::Air);
        assert_eq!(material("minecraft:water").kind, Kind::Water);
        assert_eq!(material("minecraft:oak_leaves").tint, Tint::Foliage);
        assert_eq!(material("minecraft:poppy").kind, Kind::Cover);
        assert_eq!(material("minecraft:oak_stairs").top, [162, 130, 78]);
        assert_eq!(material("minecraft:dark_oak_log").kind, Kind::Trunk);
        assert_eq!(material("minecraft:dark_oak_log").top, [60, 46, 26]);
        assert_eq!(material("minecraft:tube_coral").kind, Kind::WaterPlant);
        assert_eq!(material("minecraft:deepslate_iron_ore").kind, Kind::Solid);
    }
}
