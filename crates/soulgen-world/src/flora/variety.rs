//! Variety inside forests: patches that change which trees grow where, keyed to the biome and
//! never changing it.
//!
//! - **Clearings**: tree-free glades with flowers and ferns, now and then a lone old tree in the
//!   middle (in savannas a lone giant acacia).
//! - **Groves**: pockets of a second species, e.g. birches in an oak forest or a taiga, cherries
//!   in the hills, pale oaks in a dark forest.
//! - **Autumn**: patches of trees in yellow, orange and red leaves, with leaf litter and pumpkins.
//! - **Thickets**: bamboo grows in thickets between the jungle trees instead of everywhere.
//! - **Density**: a slow wave over every forest, from light woods to closed stands.
//! - **Firefly groves**: pockets of swamps with mangroves, firefly bushes and lily pads that
//!   light up at dusk.
//!
//! Clearings, groves, autumn patches and firefly groves are discs with wavy edges, at most one per cell of their
//! own grid and kept inside it; thickets and the density wave are noise. Everything is a pure
//! function of the seed and the position, so a cell decides the same in every chunk.

use soulgen_config::{Problems, Section as _};
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::tree::{Canvas, Kinds, Layer, Spot};
use soulgen_noise::gradient2;
use soulgen_noise::hash::{self, mix64};

use super::blocks::{self, Decor};
use super::shape::Rng;
use super::{TreesConfig, biomes_chances};

soulgen_config::options! {
    /// A biome a kind of patch appears in, and how often.
    pub struct PatchBiome {
        /// The biome, e.g. `minecraft:forest`.
        pub biome: String = String::new();
        /// Share of the patch cells that hold a patch where this biome is, `0..=1`.
        pub chance: f64 = 0.5, 0.0..=1.0;
    }
}

soulgen_config::options! {
    /// Clearings and glades: tree-free ground with flowers and ferns, now and then a lone old tree
    /// in the middle.
    pub struct ClearingsOptions {
        /// Whether forests get clearings.
        pub enabled: bool = true;
        /// Side of the square cells, in blocks, each holding at most one clearing.
        pub spacing: i32 = 128, 32..=2048;
        /// Smallest radius of a clearing, in blocks (its edge waves by a third around it).
        pub min_radius: i32 = 7, 2..=200;
        /// Largest radius of a clearing, in blocks.
        pub max_radius: i32 = 16, 2..=200;
        /// The biomes with clearings, with the share of cells holding one.
        pub biomes: Vec<PatchBiome> = patch_biomes(&[
            ("forest", 0.4),
            ("flower_forest", 0.3),
            ("birch_forest", 0.4),
            ("old_growth_birch_forest", 0.4),
            ("dark_forest", 0.35),
            ("taiga", 0.4),
            ("snowy_taiga", 0.3),
            ("old_growth_pine_taiga", 0.4),
            ("old_growth_spruce_taiga", 0.4),
            ("windswept_forest", 0.3),
            ("jungle", 0.45),
            ("bamboo_jungle", 0.3),
            ("cherry_grove", 0.3),
            ("pale_garden", 0.25),
            ("dappled_forest", 0.35),
            ("wooded_badlands", 0.3),
            ("swamp", 0.2),
            ("savanna", 0.5),
            ("savanna_plateau", 0.5),
            ("windswept_savanna", 0.4),
        ]);
        /// Chance that a clearing has a lone old tree in its middle: a giant where the species
        /// grows giants (in savannas a giant acacia), `0..=1`.
        pub lone_tree: f64 = 0.5, 0.0..=1.0;
        /// Share of the grass in a clearing that gets a flower or fern, `0..=1`.
        pub flowers: f64 = 0.1, 0.0..=1.0;
    }
}

soulgen_config::options! {
    /// One kind of grove: a species growing in pockets of other forests.
    pub struct GroveKind {
        /// The species of the grove, e.g. `birch`.
        pub species: String = String::new();
        /// The biomes it grows in as groves.
        pub biomes: Vec<String> = Vec::new();
        /// Share of the grove cells holding a grove of this kind where these biomes are, `0..=1`.
        /// The kinds of a biome share its cells.
        pub chance: f64 = 0.2, 0.0..=1.0;
        /// Trees per chunk in the grove, at least: a pocket of cherries stands dense even in
        /// sparse hills.
        pub trees_per_chunk: f64 = 5.0, 0.0..=16.0;
    }
}

soulgen_config::options! {
    /// Groves of a second species: birches in an oak forest or a taiga, spruces and oaks among
    /// birches, cherries in the hills, pale oaks and birches in a dark forest.
    pub struct GrovesOptions {
        /// Whether forests get groves of a second species.
        pub enabled: bool = true;
        /// Side of the square cells, in blocks, each holding at most one grove.
        pub spacing: i32 = 192, 32..=2048;
        /// Smallest radius of a grove, in blocks.
        pub min_radius: i32 = 12, 2..=200;
        /// Largest radius of a grove, in blocks.
        pub max_radius: i32 = 28, 2..=200;
        /// Share of the trees in a grove that are of its species, `0..=1`.
        pub share: f64 = 0.85, 0.0..=1.0;
        /// The kinds of groves.
        pub kinds: Vec<GroveKind> = vec![
            grove("birch", &["forest", "flower_forest", "windswept_forest", "dark_forest"], 0.3, 6.0),
            grove("birch", &["taiga", "old_growth_pine_taiga", "old_growth_spruce_taiga"], 0.3, 6.0),
            grove("spruce", &["birch_forest", "old_growth_birch_forest"], 0.25, 6.0),
            grove("oak", &["birch_forest", "old_growth_birch_forest", "taiga"], 0.15, 5.0),
            grove("dark_oak", &["forest"], 0.1, 8.0),
            grove("cherry", &["meadow", "windswept_hills"], 0.3, 4.0),
            grove("pale_oak", &["dark_forest"], 0.2, 9.0),
        ];
    }
}

soulgen_config::options! {
    /// Autumn patches: trees in yellow, orange and red leaves, with leaf litter and pumpkins.
    pub struct AutumnOptions {
        /// Whether forests get autumn patches.
        pub enabled: bool = true;
        /// Side of the square cells, in blocks, each holding at most one patch.
        pub spacing: i32 = 256, 32..=2048;
        /// Smallest radius of a patch, in blocks.
        pub min_radius: i32 = 16, 2..=200;
        /// Largest radius of a patch, in blocks.
        pub max_radius: i32 = 36, 2..=200;
        /// The biomes with autumn patches, with the share of cells holding one.
        pub biomes: Vec<PatchBiome> = patch_biomes(&[
            ("forest", 0.35),
            ("flower_forest", 0.3),
            ("birch_forest", 0.35),
            ("old_growth_birch_forest", 0.35),
            ("dark_forest", 0.2),
            ("windswept_forest", 0.25),
        ]);
        /// The species whose leaves turn.
        pub species: Vec<String> = vec!["oak".into(), "birch".into(), "dark_oak".into()];
        /// Share of those trees in a patch that turn, `0..=1`.
        pub share: f64 = 0.85, 0.0..=1.0;
        /// Share of the ground in a patch covered with leaf litter, `0..=1`.
        pub litter: f64 = 0.25, 0.0..=1.0;
        /// Share of the ground in a patch with a pumpkin, `0..=1`.
        pub pumpkins: f64 = 0.004, 0.0..=0.1;
    }
}

soulgen_config::options! {
    /// Bamboo thickets: bamboo grows in thickets between the trees instead of Vanilla's bamboo
    /// everywhere (Vanilla's bamboo features are switched off while this is on).
    pub struct ThicketsOptions {
        /// Whether SoulGen grows the bamboo of jungles in thickets.
        pub enabled: bool = true;
        /// The biomes with thickets, with the share of their ground the thickets cover.
        pub biomes: Vec<PatchBiome> = patch_biomes(&[("bamboo_jungle", 0.55), ("jungle", 0.07)]);
        /// Share of the ground in a thicket with a bamboo stalk, `0..=1`.
        pub density: f64 = 0.4, 0.0..=1.0;
        /// Share of the stalks with podzol at their foot, `0..=1`.
        pub podzol: f64 = 0.5, 0.0..=1.0;
    }
}

soulgen_config::options! {
    /// Firefly groves: pockets of swamps with trees of one species, firefly bushes and lily pads
    /// that light up at dusk.
    pub struct FirefliesOptions {
        /// Whether swamps get firefly groves.
        pub enabled: bool = true;
        /// Side of the square cells, in blocks, each holding at most one grove.
        pub spacing: i32 = 160, 32..=2048;
        /// Smallest radius of a grove, in blocks.
        pub min_radius: i32 = 12, 2..=200;
        /// Largest radius of a grove, in blocks.
        pub max_radius: i32 = 28, 2..=200;
        /// The biomes with firefly groves, with the share of cells holding one.
        pub biomes: Vec<PatchBiome> = patch_biomes(&[("swamp", 0.5), ("mangrove_swamp", 0.4)]);
        /// Share of the ground in a grove with a firefly bush, `0..=1`; twice as many by water.
        pub bushes: f64 = 0.1, 0.0..=1.0;
        /// Share of the shallow water in a grove with a lily pad, `0..=1`.
        pub lily_pads: f64 = 0.3, 0.0..=1.0;
        /// The species of the grove's trees (empty: the biome's own).
        pub species: String = "mangrove".to_owned();
        /// Trees per chunk in the grove, at least.
        pub trees_per_chunk: f64 = 4.0, 0.0..=16.0;
    }
}

fn patch_biomes(list: &[(&str, f64)]) -> Vec<PatchBiome> {
    list.iter()
        .map(|&(name, chance)| PatchBiome {
            biome: format!("minecraft:{name}"),
            chance,
        })
        .collect()
}

fn grove(species: &str, biomes: &[&str], chance: f64, trees_per_chunk: f64) -> GroveKind {
    GroveKind {
        species: species.into(),
        biomes: biomes.iter().map(|b| format!("minecraft:{b}")).collect(),
        chance,
        trees_per_chunk,
    }
}

/// How far a patch's edge waves around its radius, as a share of it.
const EDGE: f64 = 0.33;
/// Wavelength of the edge's waves, in blocks.
const EDGE_WAVE: f64 = 9.0;
/// Wavelengths of the thickets' noise, in blocks.
const THICKET_WAVES: [f64; 2] = [40.0, 13.0];
/// Wavelength of the density wave, in blocks.
const DENSITY_WAVE: f64 = 120.0;

/// Checks the patch options of `config`.
pub(super) fn rules(config: &TreesConfig, problems: &mut Problems) {
    let at = TreesConfig::NAME;
    let grids = [
        (
            "clearings",
            config.clearings.spacing,
            config.clearings.min_radius,
            config.clearings.max_radius,
        ),
        (
            "groves",
            config.groves.spacing,
            config.groves.min_radius,
            config.groves.max_radius,
        ),
        (
            "autumn",
            config.autumn.spacing,
            config.autumn.min_radius,
            config.autumn.max_radius,
        ),
        (
            "fireflies",
            config.fireflies.spacing,
            config.fireflies.min_radius,
            config.fireflies.max_radius,
        ),
    ];
    for (name, spacing, min, max) in grids {
        let at = format!("{at}.{name}");
        if min > max {
            problems.push(
                &at,
                format_args!("min_radius {min} is above max_radius {max}"),
            );
        }
        if f64::from(spacing) < f64::from(max) * 2.0 * (1.0 + EDGE) + 1.0 {
            problems.push(
                &at,
                format_args!(
                    "spacing {spacing} is too small for max_radius {max}: at least {} blocks",
                    (f64::from(max) * 2.0 * (1.0 + EDGE)).ceil() + 1.0
                ),
            );
        }
    }
    let lists = [
        ("clearings", &config.clearings.biomes),
        ("autumn", &config.autumn.biomes),
        ("thickets", &config.thickets.biomes),
        ("fireflies", &config.fireflies.biomes),
    ];
    for (name, list) in lists {
        for (i, entry) in list.iter().enumerate() {
            key(
                problems,
                &format!("{at}.{name}.biomes[{i}].biome"),
                &entry.biome,
            );
        }
    }
    for (i, kind) in config.groves.kinds.iter().enumerate() {
        for (j, biome) in kind.biomes.iter().enumerate() {
            key(
                problems,
                &format!("{at}.groves.kinds[{i}].biomes[{j}]"),
                biome,
            );
        }
        if config
            .species()
            .iter()
            .all(|(name, _)| *name != kind.species)
        {
            problems.push(
                &format!("{at}.groves.kinds[{i}].species"),
                format_args!("{:?} is not a tree species", kind.species),
            );
        }
    }
    let fireflies = &config.fireflies.species;
    if !fireflies.is_empty() && config.species().iter().all(|(name, _)| name != fireflies) {
        problems.push(
            &format!("{at}.fireflies.species"),
            format_args!("{fireflies:?} is not a tree species"),
        );
    }
    for (i, species) in config.autumn.species.iter().enumerate() {
        if config.species().iter().all(|(name, _)| name != species) {
            problems.push(
                &format!("{at}.autumn.species[{i}]"),
                format_args!("{species:?} is not a tree species"),
            );
        }
    }
}

fn key(problems: &mut Problems, at: &str, biome: &str) {
    if !biome.contains(':') {
        problems.push(
            at,
            format_args!("{biome:?} is not a biome key such as \"minecraft:forest\""),
        );
    }
}

/// The member and trees per chunk of a grove's species.
type GroveTrees = Option<(usize, f64)>;

/// A patch of a disc grid.
#[derive(Debug, Clone, Copy)]
pub(super) struct Patch {
    /// Block X and Z of its centre.
    pub x: i32,
    pub z: i32,
    /// Its radius before the edge waves.
    pub r: f64,
    /// Its draw against the biome's chance, `0..1`: also picks its kind.
    pub draw: f64,
    /// Everything else random about it.
    pub seed: u64,
}

/// Discs on a grid of square cells, at most one per cell and inside it.
#[derive(Debug, Clone)]
pub(super) struct Discs {
    seed: u64,
    cell: i32,
    radius: (i32, i32),
    /// Per biome id: the share of cells holding a patch.
    chance: Vec<f64>,
    /// The highest of `chance`.
    most: f64,
}

impl Discs {
    /// The discs of a grid, `None` if no biome has any.
    pub(super) fn new(
        seed: u64,
        (cell, min_radius, max_radius): (i32, i32, i32),
        chance: Vec<f64>,
    ) -> Option<Self> {
        let most = chance.iter().copied().fold(0.0, f64::max);
        (most > 0.0).then_some(Self {
            seed,
            cell,
            radius: (min_radius, max_radius),
            chance,
            most,
        })
    }

    fn patch(&self, gx: i32, gz: i32) -> Patch {
        let h = hash::at2(self.seed, gx, gz);
        let (lo, hi) = self.radius;
        let r = f64::from(lo) + f64::from(hi - lo) * hash::unit(mix64(h ^ 0x7ad));
        #[expect(clippy::cast_possible_truncation, reason = "radii stay far below 2^31")]
        let inset = (r * (1.0 + EDGE)).ceil() as i32;
        let span = u64::try_from(self.cell - 2 * inset).unwrap_or(0).max(1);
        Patch {
            x: gx * self.cell + inset + i32::try_from(h % span).unwrap_or(0),
            z: gz * self.cell + inset + i32::try_from((h >> 24) % span).unwrap_or(0),
            r,
            draw: hash::unit(mix64(h ^ 0xd1a)),
            seed: mix64(h ^ 0x5eed),
        }
    }

    /// The patch reaching `(x, z)` in a biome that may hold it, its edge moved in by `inset`
    /// blocks; `None` if there is none. Patches stay inside their cells: only the cell of
    /// `(x, z)` can reach it.
    pub(super) fn near(&self, x: i32, z: i32, inset: i32) -> Option<Patch> {
        let p = self.patch(x.div_euclid(self.cell), z.div_euclid(self.cell));
        if p.draw >= self.most {
            return None;
        }
        let (dx, dz) = (f64::from(x - p.x), f64::from(z - p.z));
        let d2 = dx * dx + dz * dz;
        let inset = f64::from(inset.max(0));
        let reach = p.r * (1.0 + EDGE) - inset;
        if d2 > reach * reach {
            return None;
        }
        let wave = gradient2(
            self.seed ^ 0xed6e,
            f64::from(x) / EDGE_WAVE,
            f64::from(z) / EDGE_WAVE,
        );
        let edge = p.r * (1.0 + EDGE * wave) - inset;
        (edge > 0.0 && d2 <= edge * edge).then_some(p)
    }

    /// The share of cells holding a patch in biome `biome`.
    pub(super) fn chance(&self, biome: u32) -> f64 {
        self.chance.get(biome as usize).copied().unwrap_or(0.0)
    }

    /// A patch centred in the blocks `x0..=x1` by `z0..=z1` with a draw below `chance`, if
    /// any.
    pub(super) fn centred_in(&self, [x0, z0, x1, z1]: [i32; 4], chance: f64) -> Option<Patch> {
        let cells = |a: i32, b: i32| a.div_euclid(self.cell)..=b.div_euclid(self.cell);
        cells(z0, z1).find_map(|gz| {
            cells(x0, x1).find_map(|gx| {
                let p = self.patch(gx, gz);
                (p.draw < chance && (x0..=x1).contains(&p.x) && (z0..=z1).contains(&p.z))
                    .then_some(p)
            })
        })
    }

    /// Whether biome `biome` holds patch `p`.
    pub(super) fn holds(&self, p: &Patch, biome: u32) -> bool {
        p.draw < self.chance.get(biome as usize).copied().unwrap_or(0.0)
    }

    /// The patch reaching `(x, z)` in biome `biome` (see [`Discs::near`]).
    pub(super) fn at(&self, x: i32, z: i32, biome: u32, inset: i32) -> Option<Patch> {
        if self.chance.get(biome as usize).is_none_or(|&c| c <= 0.0) {
            return None;
        }
        self.near(x, z, inset).filter(|p| self.holds(p, biome))
    }
}

/// The patches of a world's trees.
#[derive(Debug)]
pub(super) struct Variety {
    seed: u64,
    variation: f64,
    clearings: Option<Discs>,
    lone_tree: f64,
    flowers: f64,
    groves: Option<Discs>,
    /// Per biome id: the grove kinds as `(cumulative chance, member, trees per chunk)`.
    grove_kinds: Vec<Vec<(f64, usize, f64)>>,
    grove_share: f64,
    autumn: Option<Discs>,
    autumn_share: f64,
    litter: f64,
    pumpkins: f64,
    /// Per biome id: the ground share of thickets.
    thickets: Vec<f64>,
    bamboo_density: f64,
    podzol_share: f64,
    fireflies: Option<Discs>,
    /// The member and trees per chunk of firefly groves.
    firefly_trees: Option<(usize, f64)>,
    firefly_bushes: f64,
    lily_pads: f64,
    blocks: Blocks,
}

/// The blocks patches place.
#[derive(Debug)]
struct Blocks {
    flowers: Vec<BlockId>,
    litter: [BlockId; 16],
    pumpkin: BlockId,
    /// Bamboo: trunk, small leaves, large leaves, large leaves at the top.
    bamboo: [BlockId; 4],
    podzol: BlockId,
    firefly_bush: BlockId,
    lily_pad: BlockId,
    water: BlockId,
}

impl Blocks {
    fn new(resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        let decor = Decor::new(resolver)?;
        Ok(Self {
            flowers: FLOWERS
                .iter()
                .map(|n| blocks::block(resolver, n, ""))
                .collect::<soulgen_core::Result<_>>()?,
            litter: decor.leaf_litter,
            pumpkin: blocks::block(resolver, "pumpkin", "")?,
            bamboo: [
                blocks::block(resolver, "bamboo", BAMBOO[0])?,
                blocks::block(resolver, "bamboo", BAMBOO[1])?,
                blocks::block(resolver, "bamboo", BAMBOO[2])?,
                blocks::block(resolver, "bamboo", BAMBOO[3])?,
            ],
            podzol: blocks::block(resolver, "podzol", "snowy=false")?,
            firefly_bush: blocks::block(resolver, "firefly_bush", "")?,
            lily_pad: blocks::block(resolver, "lily_pad", "")?,
            water: blocks::block(resolver, "water", "level=0")?,
        })
    }
}

/// Flowers and ferns of clearings.
const FLOWERS: [&str; 12] = [
    "dandelion",
    "poppy",
    "oxeye_daisy",
    "cornflower",
    "azure_bluet",
    "allium",
    "lily_of_the_valley",
    "red_tulip",
    "orange_tulip",
    "white_tulip",
    "pink_tulip",
    "fern",
];

/// The bamboo states, in the order of [`Blocks::bamboo`].
const BAMBOO: [&str; 4] = [
    "age=1,leaves=none,stage=0",
    "age=1,leaves=small,stage=0",
    "age=1,leaves=large,stage=0",
    "age=1,leaves=large,stage=1",
];

/// What the patches say about one tree.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Look {
    /// The tree stands in a clearing: none grows, but the lone tree in its middle.
    pub cleared: bool,
    /// The tree is the lone tree of a clearing.
    pub lone: bool,
    /// The grove's member and its trees per chunk.
    pub grove: Option<(usize, f64)>,
    /// The tree turns to autumn: its colour, `0..3`.
    pub autumn: Option<usize>,
    /// Factor on the density of trees.
    pub density: f64,
}

/// How far trees keep from thickets, in units of the thickets' noise.
const THICKET_MARGIN: f64 = 0.2;
/// How far flowers keep from the lone tree of a clearing, in blocks.
const LONE_REACH: i32 = 6;

impl Variety {
    /// The patches of `config`; `members` names the species of the world by index.
    pub(super) fn new(
        config: &TreesConfig,
        seed: u64,
        resolver: &dyn Resolver,
        members: &[&str],
    ) -> soulgen_core::Result<Self> {
        let chances = |name: &str, list: &[PatchBiome]| {
            biomes_chances(
                resolver,
                &format!("trees.{name}"),
                list.iter().map(|e| (e.biome.as_str(), e.chance)),
            )
        };
        let c = &config.clearings;
        let clearings = if c.enabled {
            Discs::new(
                hash::derive(seed, "clearings"),
                (c.spacing, c.min_radius, c.max_radius),
                chances("clearings", &c.biomes)?,
            )
        } else {
            None
        };
        let g = &config.groves;
        let mut grove_kinds: Vec<Vec<(f64, usize, f64)>> = Vec::new();
        if g.enabled {
            for kind in &g.kinds {
                let Some(member) = members.iter().position(|m| *m == kind.species) else {
                    continue;
                };
                for biome in &kind.biomes {
                    let id = resolver
                        .biome(biome)
                        .map_err(|e| soulgen_core::Error::Config(format!("trees.groves: {e}")))?
                        .0 as usize;
                    if grove_kinds.len() <= id {
                        grove_kinds.resize(id + 1, Vec::new());
                    }
                    if let Some(list) = grove_kinds.get_mut(id) {
                        let total = list.last().map_or(0.0, |&(c, _, _)| c);
                        list.push((total + kind.chance, member, kind.trees_per_chunk));
                    }
                }
            }
        }
        let grove_chance = grove_kinds
            .iter()
            .map(|list| list.last().map_or(0.0, |&(c, _, _)| c.min(1.0)))
            .collect();
        let groves = Discs::new(
            hash::derive(seed, "groves"),
            (g.spacing, g.min_radius, g.max_radius),
            grove_chance,
        );
        let a = &config.autumn;
        let autumn = if a.enabled {
            Discs::new(
                hash::derive(seed, "autumn"),
                (a.spacing, a.min_radius, a.max_radius),
                chances("autumn", &a.biomes)?,
            )
        } else {
            None
        };
        let t = &config.thickets;
        let thickets = if t.enabled {
            chances("thickets", &t.biomes)?
        } else {
            Vec::new()
        };
        let ff = &config.fireflies;
        let (fireflies, firefly_trees) = Self::fireflies(ff, seed, resolver, members)?;
        let blocks = Blocks::new(resolver)?;
        Ok(Self {
            seed: hash::derive(seed, "patches"),
            variation: config.variation,
            clearings,
            lone_tree: c.lone_tree,
            flowers: c.flowers,
            groves,
            grove_kinds,
            grove_share: g.share,
            autumn,
            autumn_share: a.share,
            litter: a.litter,
            pumpkins: a.pumpkins,
            thickets,
            bamboo_density: t.density,
            podzol_share: t.podzol,
            fireflies,
            firefly_trees,
            firefly_bushes: ff.bushes,
            lily_pads: ff.lily_pads,
            blocks,
        })
    }

    /// The discs of firefly groves and the member and trees per chunk of their species.
    fn fireflies(
        ff: &FirefliesOptions,
        seed: u64,
        resolver: &dyn Resolver,
        members: &[&str],
    ) -> soulgen_core::Result<(Option<Discs>, GroveTrees)> {
        if !ff.enabled {
            return Ok((None, None));
        }
        let chances = biomes_chances(
            resolver,
            "trees.fireflies",
            ff.biomes.iter().map(|e| (e.biome.as_str(), e.chance)),
        )?;
        let discs = Discs::new(
            hash::derive(seed, "fireflies"),
            (ff.spacing, ff.min_radius, ff.max_radius),
            chances,
        );
        let trees = members
            .iter()
            .position(|m| *m == ff.species)
            .map(|member| (member, ff.trees_per_chunk));
        Ok((discs, trees))
    }

    /// The discs of clearings, if forests have any.
    pub(super) fn clearings(&self) -> Option<&Discs> {
        self.clearings.as_ref()
    }

    /// Adds the blocks patches place that trees should know: bamboo grows like a stem, pumpkins
    /// lie on the ground like decorations.
    pub(super) fn add_kinds(&self, kinds: &mut Kinds) {
        if self.thickets.iter().any(|&c| c > 0.0) {
            for b in self.blocks.bamboo {
                kinds.add(b, Spot::Log, 0);
            }
        }
        kinds.add(self.blocks.pumpkin, Spot::Decor, 0);
    }

    /// What the patches say about a tree of the 4×4 cell `(gx, gz)` at `(x, z)` in `biome`;
    /// `h` is the cell's hash.
    pub(super) fn look(
        &self,
        (gx, gz): (i32, i32),
        (x, z): (i32, i32),
        biome: u32,
        h: u64,
    ) -> Look {
        let mut look = Look {
            density: self.density(x, z),
            ..Look::default()
        };
        if self.in_thicket(x, z, biome, THICKET_MARGIN) {
            look.cleared = true;
            return look;
        }
        if let Some(p) = self.clearings.as_ref().and_then(|d| d.at(x, z, biome, 0)) {
            look.cleared = true;
            look.lone = (p.x.div_euclid(4), p.z.div_euclid(4)) == (gx, gz)
                && hash::unit(mix64(p.seed ^ 0x10e)) < self.lone_tree;
            if !look.lone {
                return look;
            }
        }
        if let Some(p) = self.groves.as_ref().and_then(|d| d.at(x, z, biome, 0))
            && hash::unit(mix64(h ^ 0x6e0)) < self.grove_share
            && let Some(kinds) = self.grove_kinds.get(biome as usize)
        {
            look.grove = kinds
                .iter()
                .find(|&&(c, _, _)| p.draw < c)
                .map(|&(_, member, trees)| (member, trees));
        }
        if look.grove.is_none()
            && let Some(trees) = self.firefly_trees
            && self
                .fireflies
                .as_ref()
                .is_some_and(|d| d.at(x, z, biome, 0).is_some())
            && hash::unit(mix64(h ^ 0x6e0)) < self.grove_share
        {
            look.grove = Some(trees);
        }
        if let Some(p) = self.autumn.as_ref().and_then(|d| d.at(x, z, biome, 0))
            && hash::unit(mix64(h ^ 0xa07)) < self.autumn_share
        {
            // Each patch leans to one colour.
            let lean = usize::try_from(p.seed % 3).unwrap_or(0);
            let roll = hash::unit(mix64(h ^ 0xc01));
            look.autumn = Some(if roll < 0.5 {
                lean
            } else {
                (lean + 1 + usize::from(roll > 0.8)) % 3
            });
        }
        look
    }

    /// The factor on the density of trees at `(x, z)`: light woods and closed stands.
    fn density(&self, x: i32, z: i32) -> f64 {
        if self.variation <= 0.0 {
            return 1.0;
        }
        let wave = gradient2(
            self.seed ^ 0xde4,
            f64::from(x) / DENSITY_WAVE,
            f64::from(z) / DENSITY_WAVE,
        );
        (1.0 + 2.0 * self.variation * wave).clamp(0.25, 2.0)
    }

    /// Whether `(x, z)` in `biome` lies in a bamboo thicket widened by `margin` noise units.
    fn in_thicket(&self, x: i32, z: i32, biome: u32, margin: f64) -> bool {
        let Some(&cover) = self.thickets.get(biome as usize) else {
            return false;
        };
        if cover <= 0.0 {
            return false;
        }
        self.thicket_level(x, z) > threshold(cover) - margin
    }

    /// Whether chunk `(cx, cz)` has a biome with thickets, sampled every 4 blocks across and 16
    /// blocks up (the biome above the ground reaches far up).
    fn thicket_biome_in(&self, c: &Canvas<'_, '_>, cx: i32, cz: i32) -> bool {
        let (min_y, max_y) = c.y_range();
        (min_y..=max_y).step_by(16).any(|y| {
            (0..16).any(|i| {
                let (x, z) = (cx * 16 + i % 4 * 4, cz * 16 + i / 4 * 4);
                c.biome(x, y, z)
                    .and_then(|b| self.thickets.get(b as usize))
                    .is_some_and(|&cover| cover > 0.0)
            })
        })
    }

    /// The noise of thickets at `(x, z)`: a thicket where it lies above the [`threshold`] of
    /// the biome's cover.
    fn thicket_level(&self, x: i32, z: i32) -> f64 {
        let (x, z) = (f64::from(x), f64::from(z));
        let [a, b] = THICKET_WAVES;
        0.75 * gradient2(self.seed ^ 0xba3, x / a, z / a)
            + 0.25 * gradient2(self.seed ^ 0xba4, x / b, z / b)
    }

    /// Grows the ground of the patches in chunk `(cx, cz)`: flowers in clearings, leaf litter
    /// and pumpkins in autumn patches, bamboo in thickets.
    pub(super) fn grow(&self, c: &mut Canvas<'_, '_>, cx: i32, cz: i32) {
        let most = self.thickets.iter().copied().fold(0.0, f64::max);
        let any_thickets = most > 0.0 && self.thicket_biome_in(c, cx, cz);
        if self.clearings.is_none()
            && self.autumn.is_none()
            && self.fireflies.is_none()
            && !any_thickets
        {
            return;
        }
        for lz in 0..16 {
            for lx in 0..16 {
                let (x, z) = (cx * 16 + lx, cz * 16 + lz);
                // Only columns some patch may reach read their ground.
                let reached = (any_thickets && self.thicket_level(x, z) > threshold(most))
                    || self
                        .clearings
                        .as_ref()
                        .is_some_and(|d| d.near(x, z, 3).is_some())
                    || self
                        .autumn
                        .as_ref()
                        .is_some_and(|d| d.near(x, z, 0).is_some());
                let fireflies = self
                    .fireflies
                    .as_ref()
                    .is_some_and(|d| d.near(x, z, 0).is_some());
                if fireflies {
                    self.firefly_grove(c, x, z);
                }
                if !reached {
                    continue;
                }
                let Some((y, Spot::Soil)) = top(c, x, z) else {
                    continue;
                };
                let Some(biome) = c.biome(x, y + 1, z) else {
                    continue;
                };
                let h = hash::at2(self.seed ^ 0x9a0, x, z);
                let draw = hash::unit(h);
                if any_thickets && self.in_thicket(x, z, biome, 0.0) {
                    if draw < self.bamboo_density && !c.on_lane(x, z, 1.0) {
                        self.bamboo(c, [x, y, z], h);
                    }
                    continue;
                }
                if let Some(p) = self.clearings.as_ref().and_then(|d| d.at(x, z, biome, 3)) {
                    let lone = hash::unit(mix64(p.seed ^ 0x10e)) < self.lone_tree;
                    let (dx, dz) = (x - p.x, z - p.z);
                    let near_tree = lone && dx * dx + dz * dz <= LONE_REACH * LONE_REACH;
                    if !near_tree && draw < self.flowers {
                        // Three kinds of flowers per clearing.
                        let n = u64::try_from(self.blocks.flowers.len()).unwrap_or(1);
                        let kind = (p.seed.wrapping_add(h % 3)) % n;
                        if let Some(&flower) =
                            self.blocks.flowers.get(usize::try_from(kind).unwrap_or(0))
                        {
                            plant(c, [x, y + 1, z], flower);
                        }
                    }
                    continue;
                }
                if self
                    .autumn
                    .as_ref()
                    .and_then(|d| d.at(x, z, biome, 0))
                    .is_some()
                {
                    if draw < self.pumpkins {
                        c.place(x, y + 1, z, self.blocks.pumpkin, Layer::Decor);
                    } else if draw < self.pumpkins + self.litter {
                        let i = usize::try_from(mix64(h) % 16).unwrap_or(0);
                        if let Some(&litter) = self.blocks.litter.get(i) {
                            c.place(x, y + 1, z, litter, Layer::Decor);
                        }
                    }
                }
            }
        }
    }

    /// The ground of a firefly grove at column `(x, z)`: firefly bushes on the ground, more of
    /// them by water, and lily pads on shallow water.
    fn firefly_grove(&self, c: &mut Canvas<'_, '_>, x: i32, z: i32) {
        let Some(d) = self.fireflies.as_ref() else {
            return;
        };
        let Some((y, spot)) = surface(c, x, z) else {
            return;
        };
        let Some(biome) = c.biome(x, y + 1, z) else {
            return;
        };
        if d.at(x, z, biome, 0).is_none() {
            return;
        }
        let draw = hash::unit(hash::at2(self.seed ^ 0xf1ef, x, z));
        if spot == Spot::Water {
            let shallow = (1..=2).any(|k| c.spot(x, y - k, z) != Spot::Water);
            if shallow && c.get(x, y, z) == Some(self.blocks.water) && draw < self.lily_pads {
                c.place(x, y + 1, z, self.blocks.lily_pad, Layer::Decor);
            }
            return;
        }
        if !matches!(spot, Spot::Soil | Spot::Mud) {
            return;
        }
        let wet = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|&(dx, dz)| c.spot(x + dx, y, z + dz) == Spot::Water);
        let share = if wet {
            self.firefly_bushes * 2.0
        } else {
            self.firefly_bushes
        };
        if draw < share && free(c, [x, y + 1, z]) {
            c.place(x, y + 1, z, self.blocks.firefly_bush, Layer::Decor);
        }
    }

    /// A bamboo stalk on the ground at `(x, y, z)`, with podzol at its foot now and then.
    fn bamboo(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], h: u64) {
        let mut rng = Rng::new(mix64(h ^ 0xba));
        let height = rng.int(5, 16);
        let [trunk, small, large, top] = self.blocks.bamboo;
        for dy in 1..=height {
            let block = match height - dy {
                0 => top,
                1 => large,
                2 => small,
                _ => trunk,
            };
            // Placed whole, whatever stands in the way: bamboo meets trees by the canvas' rules
            // for logs, the same in any order.
            c.place(x, y + dy, z, block, Layer::Log);
        }
        if rng.chance(self.podzol_share) {
            c.place(x, y, z, self.blocks.podzol, Layer::Ground);
        }
    }
}

/// The thicket noise above which ground of a biome with `cover` is thicket: the noise lies
/// mostly within ±0.5, so this covers about `cover` of the ground.
fn threshold(cover: f64) -> f64 {
    0.45 - 0.9 * cover
}

/// Plants `flower` at `(x, y, z)` if the place is free. Decorations (leaf litter, pumpkins)
/// are laid by the canvas' rules alone, like the trees' own.
fn plant(c: &mut Canvas<'_, '_>, at: [i32; 3], flower: BlockId) {
    if free(c, at) {
        c.place(at[0], at[1], at[2], flower, Layer::Decor);
    }
}

/// Whether `(x, y, z)` holds air or a low plant (not the lower half of a tall one): what patches
/// may replace the same way whichever trees grew before or after.
fn free(c: &Canvas<'_, '_>, [x, y, z]: [i32; 3]) -> bool {
    match c.spot(x, y, z) {
        Spot::Air => true,
        Spot::Plant => c.spot(x, y + 1, z) != Spot::Plant,
        _ => false,
    }
}

/// The top of column `(x, z)`, ground or water, with its spot, passing air, plants and trees.
fn surface(c: &Canvas<'_, '_>, x: i32, z: i32) -> Option<(i32, Spot)> {
    let (min_y, max_y) = c.y_range();
    let mut y = max_y;
    while y - 4 > min_y && c.spot(x, y - 4, z) == Spot::Air {
        y -= 4;
    }
    while y > min_y {
        match c.spot(x, y, z) {
            s if s.is_open() => y -= 1,
            s if s.is_ground() || s == Spot::Rock || s == Spot::Water => return Some((y, s)),
            _ => return None,
        }
    }
    None
}

/// The top ground of column `(x, z)` with its spot, passing air, plants and trees.
fn top(c: &Canvas<'_, '_>, x: i32, z: i32) -> Option<(i32, Spot)> {
    let (min_y, max_y) = c.y_range();
    let mut y = max_y;
    while y - 4 > min_y && c.spot(x, y - 4, z) == Spot::Air {
        y -= 4;
    }
    c.ground(x, z, y, min_y)
}
