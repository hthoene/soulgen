//! Flora: SoulGen's own trees, grown in the populate step, one module per species of the
//! [`TreeSpecies`] role (oak, birch, spruce, jungle, acacia, dark oak, mangrove, cherry, pale
//! oak, azalea, poplar and the huge mushrooms of dark forests).
//!
//! Each species knows its shapes (age classes, crown forms, exceptional giants, fallen trunks)
//! and places at least every block its Vanilla counterpart places: logs, leaves, vines, cocoa,
//! bee nests, propagules, roots, moss, leaf litter, mushrooms, creaking hearts, rooted dirt and
//! hanging roots. Where trees stand is decided here ([`place`]): per 4×4-block cell of the
//! chunk at most one tree, by the biome's density of each species, on soil that is not too
//! steep, never in water deeper than the species tolerates. Trees grow from their chunk into
//! the 3×3 chunks of the populate area, so they cross chunk borders.
//!
//! Adding a species: a file in [`species`] implementing [`TreeSpecies`] with a `build`
//! function, one field in [`TreesConfig`] and one line in [`REGISTRY`].
//!
//! Jungles get a network of paths the trees keep off, with their tread and undergrowth
//! ([`paths`]).
//!
//! Not here: Vanilla's own trees are switched off by the feature rules of [`VANILLA_TREES`];
//! flowers, grass, bamboo and other vegetation stay Vanilla's. The plants of the surface's
//! patches (meadows, heath, moss, reeds) grow in their own populate hook ([`PatchPlants`]).

pub(crate) mod blocks;
pub(crate) mod giants;
mod patches;
mod paths;
mod place;
pub mod plot;
pub(crate) mod shape;
mod species;
mod variety;

use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::block::{BiomeId, Resolver};
use soulgen_core::field::WorldModel;
use soulgen_core::hook::Hook;
use soulgen_core::seed::WorldSeed;
use soulgen_core::tree::{Clearings, Spot, TreeSpecies};

use crate::climate::LOWLANDS;
use blocks::{Decor, Wood};
pub(crate) use patches::PatchPlants;
pub use paths::{PathsOptions, TreadBlock};

pub use variety::{
    AutumnOptions, ClearingsOptions, FirefliesOptions, GroveKind, GrovesOptions, PatchBiome,
    ThicketsOptions,
};

soulgen_config::options! {
    /// Where a species grows and how densely.
    pub struct BiomeDensity {
        /// The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
        /// the ground above it.
        pub biome: String = String::new();
        /// Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
        /// them grow. All species of a biome together grow at most 16 per chunk.
        pub trees_per_chunk: f64 = 1.0, 0.0..=16.0;
    }
}

soulgen_config::options! {
    /// One tree species: where it grows and how big.
    pub struct SpeciesOptions {
        /// Whether the species grows at all.
        pub enabled: bool = true;
        /// The biomes it grows in, with their densities.
        pub biomes: Vec<BiomeDensity> = Vec::new();
        /// Height of the youngest trees, in blocks (trunk and crown).
        pub min_height: i32 = 5, 2..=48;
        /// Height of the oldest ordinary trees, in blocks; giants grow beyond it.
        pub max_height: i32 = 12, 2..=48;
        /// Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
        /// this species instead of an ordinary old tree, `0..=1`.
        pub giant: f64 = 0.5, 0.0..=1.0;
        /// Share of its trees lying fallen on the ground, `0..=1`.
        pub fallen: f64 = 0.0, 0.0..=1.0;
    }
}

soulgen_config::options! {
    /// Trees: SoulGen's own trees of every Vanilla tree type, in place of Vanilla's.
    pub struct TreesConfig {
        /// Whether SoulGen grows its trees. Off: Vanilla's trees grow as usual.
        pub enabled: bool = true;
        /// Whether Vanilla's trees grow as well (`false`: SoulGen's trees replace them).
        pub vanilla: bool = false;
        /// Factor on every species' density: 0.5 halves every forest, 2 doubles it.
        pub density: f64 = 1.0, 0.0..=4.0;
        /// Share of tree sites that are giant sites: an exceptional giant, or an old tree, in a
        /// small clearing (no other tree within about 4 blocks).
        pub giants: f64 = 0.035, 0.0..=0.5;
        /// Steepest ground a tree stands on: the largest height difference, in blocks, between
        /// the ground at the trunk and 2 blocks beside it.
        pub max_slope: i32 = 3, 0..=16;
        /// How much the density of forests varies from place to place, in slow waves of about
        /// 120 blocks: 0 evenly, 0.35 from light woods to closed stands, 1 from bare to twice
        /// as dense.
        pub variation: f64 = 0.35, 0.0..=1.0;
        /// Clearings and glades in forests.
        pub clearings: ClearingsOptions = ClearingsOptions::default();
        /// Groves of a second species in forests.
        pub groves: GrovesOptions = GrovesOptions::default();
        /// Autumn patches in forests.
        pub autumn: AutumnOptions = AutumnOptions::default();
        /// Bamboo thickets in jungles.
        pub thickets: ThicketsOptions = ThicketsOptions::default();
        /// Firefly groves in swamps.
        pub fireflies: FirefliesOptions = FirefliesOptions::default();
        /// Paths through jungles and the undergrowth they wind through.
        pub paths: PathsOptions = PathsOptions::default();
        /// Oaks: round crowns on spreading branches, broad old giants; fallen trunks.
        pub oak: SpeciesOptions = species::oak::options();
        /// Birches: slender white trunks with narrow, airy crowns.
        pub birch: SpeciesOptions = species::birch::options();
        /// Spruces and pines: conical crowns in tiers, bare-trunked pines, 2×2 giants.
        pub spruce: SpeciesOptions = species::spruce::options();
        /// Jungle trees: emergent 2×2 giants with buttresses and long vines, crowns with cocoa,
        /// bushes in the understory.
        pub jungle: SpeciesOptions = species::jungle::options();
        /// Acacias: leaning, forking trunks with flat umbrella crowns.
        pub acacia: SpeciesOptions = species::acacia::options();
        /// Dark oaks: thick, low trunks under dense domed crowns.
        pub dark_oak: SpeciesOptions = species::dark_oak::options();
        /// Mangroves: arching prop roots in mud and water, hanging propagules, moss.
        pub mangrove: SpeciesOptions = species::mangrove::options();
        /// Cherries: curving branches with wide pink crowns.
        pub cherry: SpeciesOptions = species::cherry::options();
        /// Pale oaks: gnarled trunks hung with pale moss, now and then a creaking heart.
        pub pale_oak: SpeciesOptions = species::pale_oak::options();
        /// Azaleas: small bent trees above lush caves, their roots reaching down into the cave.
        pub azalea: SpeciesOptions = species::azalea::options();
        /// Poplars: tall columns of yellow, orange or red leaves with shelf mushrooms.
        pub poplar: SpeciesOptions = species::poplar::options();
        /// Huge mushrooms: red domes and brown flat caps in dark forests.
        pub huge_mushroom: SpeciesOptions = species::huge_mushroom::options();
    }
}

impl TreesConfig {
    /// Every species' options with its name, in the order of [`REGISTRY`].
    fn species(&self) -> [(&'static str, &SpeciesOptions); 12] {
        [
            ("oak", &self.oak),
            ("birch", &self.birch),
            ("spruce", &self.spruce),
            ("jungle", &self.jungle),
            ("acacia", &self.acacia),
            ("dark_oak", &self.dark_oak),
            ("mangrove", &self.mangrove),
            ("cherry", &self.cherry),
            ("pale_oak", &self.pale_oak),
            ("azalea", &self.azalea),
            ("poplar", &self.poplar),
            ("huge_mushroom", &self.huge_mushroom),
        ]
    }

    /// Switches every species off but `name`; `false` if there is no species of that name.
    pub fn only(&mut self, name: &str) -> bool {
        let mut found = false;
        for (species, options) in [
            ("oak", &mut self.oak),
            ("birch", &mut self.birch),
            ("spruce", &mut self.spruce),
            ("jungle", &mut self.jungle),
            ("acacia", &mut self.acacia),
            ("dark_oak", &mut self.dark_oak),
            ("mangrove", &mut self.mangrove),
            ("cherry", &mut self.cherry),
            ("pale_oak", &mut self.pale_oak),
            ("azalea", &mut self.azalea),
            ("poplar", &mut self.poplar),
            ("huge_mushroom", &mut self.huge_mushroom),
        ] {
            options.enabled &= species == name;
            found |= species == name;
        }
        found
    }
}

impl Section for TreesConfig {
    const NAME: &'static str = "trees";

    fn rules(&self, problems: &mut Problems) {
        for (name, options) in self.species() {
            let at = format!("{}.{name}", Self::NAME);
            if options.min_height > options.max_height {
                problems.push(
                    &at,
                    format_args!(
                        "min_height {} is above max_height {}",
                        options.min_height, options.max_height
                    ),
                );
            }
            for (i, entry) in options.biomes.iter().enumerate() {
                if !entry.biome.contains(':') {
                    problems.push(
                        &format!("{at}.biomes[{i}].biome"),
                        format_args!(
                            "{:?} is not a biome key such as \"minecraft:forest\"",
                            entry.biome
                        ),
                    );
                }
            }
        }
        variety::rules(self, problems);
        paths::rules(&self.paths, &format!("{}.paths", Self::NAME), problems);
    }
}

/// Every built-in species, in the order of [`TreesConfig::species`].
const REGISTRY: [Factory; 12] = [
    species::oak::build,
    species::birch::build,
    species::spruce::build,
    species::jungle::build,
    species::acacia::build,
    species::dark_oak::build,
    species::mangrove::build,
    species::cherry::build,
    species::pale_oak::build,
    species::azalea::build,
    species::poplar::build,
    species::huge_mushroom::build,
];

/// The placed features of Vanilla's trees, skipped while SoulGen grows its own
/// ([`TreesConfig::vanilla`] off). Each biome's whole tree feature goes: the fallen trunks,
/// bee nests, leaf litter and huge mushrooms in them are SoulGen's then, too.
pub const VANILLA_TREES: [&str; 27] = [
    "minecraft:trees_plains",
    "minecraft:trees_birch_and_oak_leaf_litter",
    "minecraft:trees_flower_forest",
    "minecraft:trees_birch",
    "minecraft:birch_tall",
    "minecraft:trees_meadow",
    "minecraft:dark_forest_vegetation",
    "minecraft:trees_taiga",
    "minecraft:trees_snowy",
    "minecraft:trees_grove",
    "minecraft:trees_old_growth_pine_taiga",
    "minecraft:trees_old_growth_spruce_taiga",
    "minecraft:trees_windswept_hills",
    "minecraft:trees_windswept_forest",
    "minecraft:trees_windswept_savanna",
    "minecraft:trees_savanna",
    "minecraft:trees_badlands",
    "minecraft:trees_jungle",
    "minecraft:trees_sparse_jungle",
    "minecraft:bamboo_vegetation",
    "minecraft:trees_swamp",
    "minecraft:trees_mangrove",
    "minecraft:trees_cherry",
    "minecraft:pale_garden_vegetation",
    "minecraft:trees_dappled_forest",
    "minecraft:trees_water",
    "minecraft:rooted_azalea_tree",
];

/// Vanilla's bamboo, skipped while SoulGen grows bamboo in thickets ([`ThicketsOptions`]).
pub const VANILLA_BAMBOO: [&str; 2] = ["minecraft:bamboo", "minecraft:bamboo_light"];

/// The leaves of autumn trees, by colour.
const AUTUMN_LEAVES: [&str; 3] = ["yellow_poplar", "orange_poplar", "red_poplar"];

/// The trees of a world as a populate hook and what is known of them before they grow, `None`
/// if they are switched off. Trees keep clear
/// of `clearings`, the sites of rock features; fallen trunks stand up on the building ground of
/// structures in `model`.
pub fn build(
    config: &TreesConfig,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    clearings: Option<Arc<dyn Clearings>>,
    model: Option<Arc<dyn WorldModel>>,
) -> soulgen_core::Result<Option<(Box<dyn Hook>, Woods)>> {
    if !config.enabled {
        return Ok(None);
    }
    let mut at = Build {
        resolver,
        decor: Decor::new(resolver)?,
        dirt: blocks::block(resolver, "dirt", "")?,
        leaves: None,
    };
    let mut members = Vec::new();
    let mut names = Vec::new();
    for ((name, options), factory) in config.species().into_iter().zip(REGISTRY) {
        if !options.enabled {
            continue;
        }
        at.leaves = None;
        let (species, needs) = factory(options, &at)?;
        let mut autumn = Vec::new();
        if config.autumn.enabled && config.autumn.species.iter().any(|s| s == name) {
            for leaves in AUTUMN_LEAVES {
                at.leaves = Some(leaves);
                autumn.push(factory(options, &at)?.0);
            }
        }
        members.push(Member {
            species,
            autumn,
            needs,
            biomes: densities(name, options, config.density, resolver)?,
            giant: options.giant,
            fallen: options.fallen,
        });
        names.push(name);
    }
    let variety = variety::Variety::new(config, seed.derive("tree_patches"), resolver, &names)?;
    let mut paths = paths::Paths::new(
        &config.paths,
        seed.derive("jungle_paths"),
        resolver,
        variety.clearings(),
    )?;
    let mut kinds = blocks::kinds(resolver)?;
    variety.add_kinds(&mut kinds);
    if let Some(paths) = &mut paths {
        paths.add_kinds(&mut kinds);
    }
    let trees = Arc::new(place::Trees::new(
        kinds,
        members,
        seed.derive("trees"),
        (config.giants, config.max_slope),
        (clearings, model),
        (variety, paths),
    ));
    let woods = Woods::new(trees.clone(), resolver)?;
    Ok(Some((Box::new(place::TreesHook(trees)), woods)))
}

/// The trees of a world before any chunk exists: where they will stand in lowlands.
#[derive(Debug)]
pub struct Woods {
    trees: Arc<place::Trees>,
    /// The ids of the biomes of [`LOWLANDS`].
    lowlands: [BiomeId; LOWLANDS.len()],
    lush_caves: BiomeId,
}

impl Woods {
    fn new(trees: Arc<place::Trees>, resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        let mut lowlands = [BiomeId(0); LOWLANDS.len()];
        for (id, name) in lowlands.iter_mut().zip(LOWLANDS) {
            *id = resolver.biome(name)?;
        }
        Ok(Self {
            trees,
            lowlands,
            lush_caves: resolver.biome("minecraft:lush_caves")?,
        })
    }

    /// Where trees will stand within `reach` blocks of `(x, z)` in the biome `lowland` (an
    /// index into [`LOWLANDS`]). Steep ground, rocks and water may keep some from growing.
    pub(crate) fn trees_near(
        &self,
        lowland: usize,
        at: (i32, i32),
        reach: i32,
    ) -> impl Iterator<Item = [i32; 2]> + '_ {
        let biome = self.lowlands.get(lowland).map(|id| id.0);
        biome
            .into_iter()
            .flat_map(move |b| self.trees.planned(at, reach, [b; 3]))
    }

    /// Whether a tree may stand within `reach` blocks of `at` in the biome `lowland`, counting
    /// those that grow only over lush caves, which nobody knows of beforehand.
    pub(crate) fn may_stand_near(&self, lowland: usize, at: (i32, i32), reach: i32) -> bool {
        let lush = self.lush_caves.0;
        self.lowlands.get(lowland).is_some_and(|b| {
            let mut trees = self.trees.planned(at, reach, [b.0, lush, lush]);
            trees.next().is_some()
        })
    }
}

/// The resolved densities of a species: `(biome, trees per chunk)`.
fn densities(
    name: &str,
    options: &SpeciesOptions,
    factor: f64,
    resolver: &dyn Resolver,
) -> soulgen_core::Result<Vec<(BiomeId, f64)>> {
    options
        .biomes
        .iter()
        .map(|entry| {
            let biome = resolver
                .biome(&entry.biome)
                .map_err(|e| soulgen_core::Error::Config(format!("trees.{name}.biomes: {e}")))?;
            Ok((biome, entry.trees_per_chunk * factor))
        })
        .collect()
}

/// A table by biome id of the chances in `list` (`(biome, chance)`), for the option at `at`.
fn biomes_chances<'a>(
    resolver: &dyn Resolver,
    at: &str,
    list: impl Iterator<Item = (&'a str, f64)>,
) -> soulgen_core::Result<Vec<f64>> {
    let mut table = Vec::new();
    for (name, chance) in list {
        let id = resolver
            .biome(name)
            .map_err(|e| soulgen_core::Error::Config(format!("{at}.biomes: {e}")))?
            .0 as usize;
        if table.len() <= id {
            table.resize(id + 1, 0.0);
        }
        if let Some(slot) = table.get_mut(id) {
            *slot = chance;
        }
    }
    Ok(table)
}

/// What a species' factory needs besides its options.
struct Build<'a> {
    resolver: &'a dyn Resolver,
    decor: Decor,
    /// The dirt under trunks.
    dirt: soulgen_core::block::BlockId,
    /// Leaves in place of the species' own (autumn trees), if any.
    leaves: Option<&'static str>,
}

impl Build<'_> {
    /// The wood of `<log>_log` with `<leaves>_leaves`, or with the leaves in place of the
    /// species' own.
    fn wood(&self, log: &str, leaves: &str) -> soulgen_core::Result<Wood> {
        Wood::new(self.resolver, log, self.leaves.unwrap_or(leaves))
    }
}

/// A species' factory: the species built from its options and the ground it needs.
type Factory =
    fn(&SpeciesOptions, &Build<'_>) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)>;

/// The ground a species grows on.
#[derive(Debug, Clone, Copy)]
struct Needs {
    /// Ground it roots in.
    ground: &'static [Spot],
    /// Deepest water it stands in, in blocks (0: dry land only).
    water: u8,
}

impl Needs {
    /// Dry soil: grass, dirt, podzol, moss, mud.
    const SOIL: Self = Self {
        ground: &[Spot::Soil],
        water: 0,
    };
}

/// One species of a world with where it grows.
#[derive(Debug)]
struct Member {
    species: Box<dyn TreeSpecies>,
    /// The species in autumn leaves, by colour; empty if its leaves do not turn.
    autumn: Vec<Box<dyn TreeSpecies>>,
    needs: Needs,
    /// Trees per chunk by biome, after [`TreesConfig::density`].
    biomes: Vec<(BiomeId, f64)>,
    giant: f64,
    fallen: f64,
}

/// A list of biome densities from `(biome name, trees per chunk)` pairs.
fn biomes(list: &[(&str, f64)]) -> Vec<BiomeDensity> {
    list.iter()
        .map(|&(name, trees_per_chunk)| BiomeDensity {
            biome: format!("minecraft:{name}"),
            trees_per_chunk,
        })
        .collect()
}

#[cfg(test)]
mod tests;
