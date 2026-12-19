//! Patches: variety inside every biome (`docs/design/fantasy-nature.md`, section 3.2). Flower
//! meadows, heath, moss carpets, reed beds, pools, alpine meadows, salt flats and snow features lie in
//! patches of their own noise over the biomes they belong to; they never change the biome.
//!
//! [`Patches`] says which patch a column lies in, from its position, biome and height: a pure
//! function the surface hook paints the ground of and the flora's populate hook grows the
//! plants of (plants come after the carvers, so none float over a cave's mouth).

use soulgen_core::block::Resolver;
use soulgen_core::seed::WorldSeed;
use soulgen_noise::gradient::gradient2;
use soulgen_noise::hash::{at2, unit};

soulgen_config::options! {
    /// One kind of patch.
    pub struct PatchOptions {
        /// Whether this kind of patch appears.
        pub enabled: bool = true;
        /// About the share of its biomes' ground the patches cover.
        pub cover: f64 = 0.25, 0.0..=0.9;
        /// About the width of one patch, blocks.
        pub size_blocks: u32 = 64, 8..=512;
    }
}

const fn patch(cover: f64, size_blocks: u32) -> PatchOptions {
    PatchOptions {
        enabled: true,
        cover,
        size_blocks,
    }
}

soulgen_config::options! {
    /// Patches that bring variety inside every biome: flower meadows, heath, moss, reed beds,
    /// pools, alpine meadows, salt flats and snow. Only Vanilla blocks; every biome keeps its own.
    pub struct PatchesConfig {
        /// Whether biomes get patches at all.
        pub enabled: bool = true;
        /// Flower meadows: dense flowers of a few kinds, changing from patch to patch, in
        /// plains, meadows, forests and cherry groves.
        pub meadows: PatchOptions = patch(0.22, 56);
        /// Heath: podzol, coarse and rooted dirt with ferns, bushes, azaleas and sweet berries
        /// in taigas, plains and windswept hills.
        pub heath: PatchOptions = patch(0.2, 72);
        /// Moss: moss blocks, carpets and mossy stones in old growth taigas, dark forests,
        /// jungles and swamps; pale moss in the pale garden.
        pub moss: PatchOptions = patch(0.3, 40);
        /// Reed beds: sugar cane and firefly bushes on the shores of rivers and lakes, lily
        /// pads and seagrass in their shallows, in every land biome Vanilla has sugar cane in.
        pub reeds: PatchOptions = patch(0.5, 28);
        /// Pools: small shallow ponds on flat ground, on beds of clay or of sand over sandstone,
        /// with reeds and firefly bushes at their rims, in grasslands, savannas, meadows,
        /// forests, bamboo jungles and windswept hills, which have little other water.
        pub pools: PatchOptions = patch(0.08, 40);
        /// Alpine meadows: bands of flowers and grass on high ground of meadows, hills and
        /// mountain forests.
        pub alpine: PatchOptions = patch(0.6, 48);
        /// How high above the sea alpine meadows begin, blocks (it varies by 12 either way).
        pub alpine_blocks: u32 = 40, 16..=200;
        /// Salt flats: white crusts of calcite with cracks and thin sheets of water on flat
        /// ground of deserts and badlands.
        pub salt_flats: PatchOptions = patch(0.2, 128);
        /// Snow: snow blocks under drifts of snow layers, and small frozen ponds, some on
        /// clay, in snowy biomes and frozen peaks; on high ground of taigas and windswept
        /// biomes too.
        pub snow: PatchOptions = patch(0.3, 40);
        /// How high above the sea snow patches begin in taigas and windswept biomes, blocks
        /// (it varies by 12 either way); snowy biomes have them at any height.
        pub snow_line_blocks: u32 = 24, 0..=200;
    }
}

/// A kind of patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Meadow,
    Heath,
    Moss,
    Reeds,
    Alpine,
    Salt,
    Snow,
    Pool,
}

impl Kind {
    /// Every kind; the ground kinds in the order they win where patches overlap.
    const ALL: [Self; 8] = [
        Self::Salt,
        Self::Snow,
        Self::Pool,
        Self::Alpine,
        Self::Moss,
        Self::Heath,
        Self::Meadow,
        Self::Reeds,
    ];

    const fn bit(self) -> u16 {
        1 << self as u8
    }

    fn options(self, config: &PatchesConfig) -> &PatchOptions {
        match self {
            Self::Meadow => &config.meadows,
            Self::Heath => &config.heath,
            Self::Moss => &config.moss,
            Self::Reeds => &config.reeds,
            Self::Alpine => &config.alpine,
            Self::Salt => &config.salt_flats,
            Self::Snow => &config.snow,
            Self::Pool => &config.pools,
        }
    }

    /// The biomes this kind of patch lies in.
    fn biomes(self) -> &'static [&'static str] {
        match self {
            Self::Meadow => &[
                "plains",
                "sunflower_plains",
                "meadow",
                "forest",
                "flower_forest",
                "birch_forest",
                "old_growth_birch_forest",
                "cherry_grove",
                "dappled_forest",
            ],
            Self::Heath => &[
                "taiga",
                "old_growth_pine_taiga",
                "old_growth_spruce_taiga",
                "plains",
                "windswept_hills",
                "windswept_forest",
            ],
            Self::Moss => &[
                "old_growth_pine_taiga",
                "old_growth_spruce_taiga",
                "dark_forest",
                "jungle",
                "sparse_jungle",
                "bamboo_jungle",
                "swamp",
                PALE_GARDEN,
            ],
            Self::Reeds => &[
                "river",
                "plains",
                "sunflower_plains",
                "meadow",
                "forest",
                "flower_forest",
                "birch_forest",
                "old_growth_birch_forest",
                "dark_forest",
                "dappled_forest",
                "cherry_grove",
                "taiga",
                "swamp",
                "mangrove_swamp",
                "jungle",
                "sparse_jungle",
                "bamboo_jungle",
                "savanna",
                "desert",
                "old_growth_pine_taiga",
                "old_growth_spruce_taiga",
                "snowy_taiga",
                "snowy_plains",
                "ice_spikes",
                "frozen_river",
                "badlands",
                "eroded_badlands",
                "wooded_badlands",
                "savanna_plateau",
                "windswept_savanna",
                "windswept_hills",
                "windswept_forest",
                "windswept_gravelly_hills",
                "beach",
                "snowy_beach",
                "stony_shore",
                "pale_garden",
                "mushroom_fields",
            ],
            Self::Alpine => &[
                "meadow",
                "cherry_grove",
                "windswept_hills",
                "windswept_forest",
                "plains",
                "forest",
                "birch_forest",
                "dappled_forest",
                "taiga",
            ],
            Self::Salt => &["desert", "badlands", "eroded_badlands"],
            Self::Snow => &[
                "snowy_plains",
                "snowy_taiga",
                "ice_spikes",
                "grove",
                "snowy_slopes",
                "frozen_peaks",
            ],
            Self::Pool => &POOLS,
        }
    }
}

/// The biomes with pools: those whose Vanilla water-side blocks (clay, sand, firefly bushes)
/// find little other water in SoulGen's landscape.
const POOLS: [&str; 13] = [
    "plains",
    "sunflower_plains",
    "meadow",
    "savanna",
    "savanna_plateau",
    "birch_forest",
    "old_growth_birch_forest",
    "dark_forest",
    "taiga",
    "bamboo_jungle",
    "windswept_hills",
    "windswept_forest",
    "windswept_gravelly_hills",
];

/// The biomes that get snow patches only above the snow line: cold, but not snowy everywhere.
/// Vanilla snows on them only far higher than SoulGen's ground in them reaches.
const HIGHLAND_SNOW: [&str; 5] = [
    "taiga",
    "old_growth_spruce_taiga",
    "windswept_hills",
    "windswept_forest",
    "windswept_gravelly_hills",
];
/// The bit of [`HIGHLAND_SNOW`] biomes in [`Patches::kinds_of`], after the kinds' bits.
const HIGHLAND: u16 = 1 << Kind::ALL.len();

/// The biome whose moss is pale.
const PALE_GARDEN: &str = "pale_garden";

/// Weight of the broad octave of the patch noise; the detail octave has the rest.
pub(super) const BROAD: f64 = 0.7;
/// How much smaller the detail octave of the patch noise is than the broad one.
pub(super) const DETAIL: f64 = 3.5;
/// The step of covers in [`THRESHOLDS`].
const STEP: f64 = 0.05;
/// Thresholds of the patch noise by the share of ground above them, for covers of 0, 0.05,
/// ..., 0.5 (measured over 480 000 columns of three seeds; symmetric about 0).
const THRESHOLDS: [f64; 11] = [
    0.86, 0.3849, 0.3048, 0.2484, 0.2023, 0.1628, 0.1272, 0.0934, 0.0617, 0.0302, 0.0,
];
/// How far above its threshold the patch noise reaches the core of a patch.
const CORE: f64 = 0.15;
/// How much the heights alpine meadows and highland snow begin at vary, blocks, and over how
/// many blocks.
const ALPINE_VARIATION: (f64, f64) = (12.0, 160.0);
/// How much those heights vary besides, blocks, over how many blocks, and how many blocks
/// each column's start is moved at random: tongues and gaps along a ragged line instead of a
/// contour drawn with a level.
const ALPINE_FRAY: (f64, f64, f64) = (5.0, 24.0, 3.0);

/// The noise threshold above which a share `cover` of the ground lies.
pub(super) fn threshold(cover: f64) -> f64 {
    let c = cover.clamp(0.0, 1.0);
    if c > 0.5 {
        return -threshold(1.0 - c);
    }
    for (pair, i) in THRESHOLDS.windows(2).zip(0_u32..) {
        let start = f64::from(i) * STEP;
        if let &[a, b] = pair
            && c <= start + STEP
        {
            return a + (b - a) * (c - start) / STEP;
        }
    }
    0.0
}

/// The patch a column lies in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Patch {
    pub(crate) kind: Kind,
    /// From the patch's edge (0) to its core (1).
    pub(crate) strength: f64,
    /// Whether the moss is pale.
    pub(crate) pale: bool,
}

/// One kind's noise.
#[derive(Debug, Clone, Copy)]
struct Field {
    seeds: [u64; 2],
    /// One over the size of the broad octave, per block.
    scale: f64,
    threshold: f64,
}

impl Field {
    /// How far into a patch `(x, z)` lies (`0..=1`), `None` outside.
    #[inline]
    fn at(&self, x: f64, z: f64) -> Option<f64> {
        let [broad, detail] = self.seeds;
        let (x, z) = (x * self.scale, z * self.scale);
        let base = BROAD * gradient2(broad, x, z);
        if base + (1.0 - BROAD) <= self.threshold {
            return None;
        }
        let n = base + (1.0 - BROAD) * gradient2(detail, x * DETAIL, z * DETAIL);
        (n > self.threshold).then(|| ((n - self.threshold) / CORE).min(1.0))
    }
}

/// Where the patches of a world lie.
#[derive(Debug)]
pub(crate) struct Patches {
    /// Per kind (in the order of [`Kind`]), `None` where switched off.
    fields: [Option<Field>; Kind::ALL.len()],
    /// Per biome id: the kinds of patches it has ([`Kind::bit`]) and [`HIGHLAND`].
    kinds_of: Vec<u16>,
    pale: Option<u32>,
    /// The height alpine meadows begin at, as Y.
    alpine_y: f64,
    alpine_seed: u64,
    /// The height snow patches begin at in [`HIGHLAND_SNOW`] biomes, as Y.
    snow_y: f64,
    snow_seed: u64,
}

impl Patches {
    /// The patches of `config`; `None` if switched off.
    pub(crate) fn new(
        config: &PatchesConfig,
        seed: WorldSeed,
        resolver: &dyn Resolver,
        sea_level: i32,
    ) -> soulgen_core::Result<Option<Self>> {
        if !config.enabled {
            return Ok(None);
        }
        let mut fields = [None; Kind::ALL.len()];
        let mut kinds_of = Vec::new();
        for kind in Kind::ALL {
            let options = kind.options(config);
            if !options.enabled || options.cover <= 0.0 {
                continue;
            }
            let name = format!("surface.patches.{kind:?}");
            if let Some(field) = fields.get_mut(kind as usize) {
                *field = Some(Field {
                    seeds: [seed.derive(&name), seed.derive(&format!("{name}.detail"))],
                    scale: 1.0 / f64::from(options.size_blocks),
                    threshold: threshold(options.cover),
                });
            }
            let highland: &[&str] = if kind == Kind::Snow {
                &HIGHLAND_SNOW
            } else {
                &[]
            };
            for (biome, bits) in kind
                .biomes()
                .iter()
                .map(|b| (b, kind.bit()))
                .chain(highland.iter().map(|b| (b, kind.bit() | HIGHLAND)))
            {
                let id = resolver.biome(&format!("minecraft:{biome}"))?.0 as usize;
                if kinds_of.len() <= id {
                    kinds_of.resize(id + 1, 0);
                }
                if let Some(k) = kinds_of.get_mut(id) {
                    *k |= bits;
                }
            }
        }
        Ok(Some(Self {
            fields,
            kinds_of,
            pale: Some(resolver.biome(&format!("minecraft:{PALE_GARDEN}"))?.0),
            alpine_y: f64::from(sea_level) + f64::from(config.alpine_blocks),
            alpine_seed: seed.derive("surface.patches.alpine_height"),
            snow_y: f64::from(sea_level) + f64::from(config.snow_line_blocks),
            snow_seed: seed.derive("surface.patches.snow_height"),
        }))
    }

    /// The ground patch of column `(x, z)` of biome `biome` whose ground's top is `top`
    /// (every kind but reeds).
    pub(crate) fn at(&self, x: i32, z: i32, biome: u32, top: i32) -> Option<Patch> {
        let kinds = self.kinds_of.get(biome as usize).copied().unwrap_or(0);
        if kinds & !Kind::Reeds.bit() == 0 {
            return None;
        }
        let (fx, fz) = (f64::from(x), f64::from(z));
        for kind in Kind::ALL {
            if kind == Kind::Reeds || kinds & kind.bit() == 0 {
                continue;
            }
            let line = match kind {
                Kind::Alpine => Some((self.alpine_y, self.alpine_seed)),
                Kind::Snow if kinds & HIGHLAND != 0 => Some((self.snow_y, self.snow_seed)),
                _ => None,
            };
            if let Some((y, seed)) = line {
                let s = 1.0 / ALPINE_VARIATION.1;
                let (fray, size, dither) = ALPINE_FRAY;
                let start = y
                    + ALPINE_VARIATION.0 * gradient2(seed, fx * s, fz * s)
                    + fray * gradient2(!seed, fx / size, fz / size)
                    + dither * (unit(at2(seed, x, z)) - 0.5);
                if f64::from(top) < start {
                    continue;
                }
            }
            let Some(field) = self.fields.get(kind as usize).copied().flatten() else {
                continue;
            };
            if let Some(strength) = field.at(fx, fz) {
                return Some(Patch {
                    kind,
                    strength,
                    pale: self.pale == Some(biome),
                });
            }
        }
        None
    }

    /// How far into a reed bed column `(x, z)` of biome `biome` lies (`0..=1`), `None` outside
    /// one.
    pub(crate) fn reeds(&self, x: i32, z: i32, biome: u32) -> Option<f64> {
        let kinds = self.kinds_of.get(biome as usize).copied().unwrap_or(0);
        if kinds & Kind::Reeds.bit() == 0 {
            return None;
        }
        let field = self.fields.get(Kind::Reeds as usize).copied().flatten()?;
        field.at(f64::from(x), f64::from(z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The thresholds give patches about the share of ground asked for.
    #[test]
    fn cover_is_about_the_share_asked_for() {
        for cover in [0.1, 0.22, 0.5, 0.6] {
            let field = Field {
                seeds: [3, 4],
                scale: 1.0 / 48.0,
                threshold: threshold(cover),
            };
            let mut inside = 0_u32;
            for i in 0..300 {
                for j in 0..300 {
                    let (x, z) = (f64::from(i) * 6.1, f64::from(j) * 6.1);
                    inside += u32::from(field.at(x, z).is_some());
                }
            }
            let share = f64::from(inside) / 90_000.0;
            assert!((share - cover).abs() < 0.06, "cover {cover}: {share}");
        }
    }
}
