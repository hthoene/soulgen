//! Nature: the striking natural features of the landscape, placed in the populate step.
//!
//! - **Boulders**: groups of rocks half sunk into the ground, rounded on plains and hills,
//!   blocky in the mountains, larger the more rugged the landform.
//! - **Erratics**: lone, big rounded boulders the ice left on plains, now and then split.
//! - **Tors**: stacks of weathered rock slabs on hills and plateaus, loose blocks around them.
//! - **Spires**: tapering rock needles in mountains, karst and canyons; banded hoodoos with a
//!   cap rock in badlands.
//! - **Arches**: natural rock arches in mesas, canyons, plateaus and karst.
//! - **Scree**: fans of gravel and broken rock below cliffs.
//! - **Mounds**: termite mounds of coarse dirt and terracotta in savannas.
//! - **Forest floor**: stumps of the forest's own wood and mossy patches in forests.
//! - **Beach life** ([`beach`]): driftwood, small rocks and tufts of dry grass on beaches.
//! - **Rock gardens** ([`gardens`]): rare hoodoo valleys, stone forests, arch and tor groups and
//!   graveyards of bleached dead trees, crowded with members on a denser grid.
//! - **Dressed cliffs** ([`cliffs`]): hanging gardens of vines, moss, azaleas and glow berries on
//!   humid and watered cliffs, and lush cave mouths.
//!
//! Rock features stand on a grid of 48-block cells, at most one per cell and inside it, so two
//! of them never touch. Where one stands, what it is and how big is a pure function of the
//! seed and the world model (its landform, rivers, lakes and the building ground of structures,
//! which features keep off): trees keep clear of these sites ([`Clearings`]), so rocks and
//! trees meet the same way whichever chunk is populated first.
//! The blocks come from the biome (stone and andesite, mossy cobblestone in old forests,
//! granite in savannas, sandstone in deserts, terracotta bands in badlands, snow on top in cold
//! biomes). A feature grows only on natural ground with no water and no structure in reach, and
//! every column it touches rests on the ground.
//!
//! Fallen trees are the tree species' own ([`crate::flora`], `fallen` of each species).

mod beach;
mod cliffs;
mod floor;
mod gardens;
mod palette;
mod rock;
mod sites;

use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::block::Resolver;
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::WorldModel;
use soulgen_core::hook::{Hook, Step};
use soulgen_core::seed::WorldSeed;
use soulgen_core::tree::{Canvas, Clearings, Disc, Kinds};

pub use cliffs::CliffsOptions;
pub use gardens::{GardenKind, GardensOptions};
pub(crate) use palette::kinds;
pub use sites::{Kind, Site, Sites};

soulgen_config::options! {
    /// One rock feature: whether, how often and how big.
    pub struct FeatureOptions {
        /// Whether the feature appears at all.
        pub enabled: bool = true;
        /// Features per 100 chunks (16 × 16 blocks each) on the landform that suits it best;
        /// fewer on others. All rock features together stand at most once per 9 chunks.
        pub frequency: f64 = 1.0, 0.0..=11.0;
        /// Smallest size, in blocks (what is measured depends on the feature).
        pub min_size: i32 = 3, 1..=24;
        /// Largest size, in blocks.
        pub max_size: i32 = 6, 1..=24;
    }
}

soulgen_config::options! {
    /// The forest floor: stumps and mossy patches.
    pub struct ForestFloorOptions {
        /// Whether forests get stumps and moss.
        pub enabled: bool = true;
        /// Stumps per chunk in forests.
        pub stumps: f64 = 0.25, 0.0..=4.0;
        /// Mossy patches per chunk in old and wet forests (old growth taiga, dark forest,
        /// jungle, pale garden).
        pub moss: f64 = 0.6, 0.0..=4.0;
    }
}

soulgen_config::options! {
    /// Beach life: driftwood, small rocks and tufts of plants on beaches and stony shores.
    pub struct BeachOptions {
        /// Whether beaches get driftwood, rocks and tufts.
        pub enabled: bool = true;
        /// Driftwood logs per chunk of beach or stony shore.
        pub driftwood: f64 = 0.2, 0.0..=4.0;
        /// Small rocks per chunk of beach or stony shore.
        pub rocks: f64 = 0.3, 0.0..=4.0;
        /// Tufts of dry grass and dead bushes on the dunes, of short grass and ferns on the
        /// back shore, per chunk of beach.
        pub tufts: f64 = 3.0, 0.0..=4.0;
    }
}

const fn feature(frequency: f64, min_size: i32, max_size: i32) -> FeatureOptions {
    FeatureOptions {
        enabled: true,
        frequency,
        min_size,
        max_size,
    }
}

soulgen_config::options! {
    /// Nature: boulders, erratics, tors, spires, arches, scree, termite mounds, the forest
    /// floor, beach life, rock gardens and dressed cliffs.
    pub struct NatureConfig {
        /// Whether SoulGen places natural features at all.
        pub enabled: bool = true;
        /// Boulders: groups of half-sunk rocks; size: diameter of the largest one.
        pub boulders: FeatureOptions = feature(2.5, 4, 8);
        /// Erratics: lone big boulders on plains; size: diameter.
        pub erratics: FeatureOptions = feature(0.6, 5, 10);
        /// Tors: stacked rock slabs on hills and plateaus; size: height.
        pub tors: FeatureOptions = feature(0.8, 5, 10);
        /// Spires: rock needles and hoodoos; size: height.
        pub spires: FeatureOptions = feature(0.7, 9, 22);
        /// Arches: natural rock arches; size: span between the feet.
        pub arches: FeatureOptions = feature(0.35, 10, 18);
        /// Scree: gravel and broken rock below cliffs; size: length of the fan.
        pub scree: FeatureOptions = feature(3.0, 6, 11);
        /// Mounds: groups of termite mounds in savannas; size: height of the largest.
        pub mounds: FeatureOptions = feature(0.8, 3, 7);
        /// The forest floor: stumps and mossy patches.
        pub forest_floor: ForestFloorOptions = ForestFloorOptions::default();
        /// Beach life: driftwood, small rocks and tufts of plants.
        pub beaches: BeachOptions = BeachOptions::default();
        /// Rock gardens: hoodoo valleys, stone forests, arch and tor groups, tree graveyards.
        pub gardens: GardensOptions = GardensOptions::default();
        /// Hanging gardens and lush cave mouths on cliffs.
        pub cliffs: CliffsOptions = CliffsOptions::default();
    }
}

impl NatureConfig {
    /// Every rock feature's options with its kind.
    pub fn features(&self) -> [(Kind, &FeatureOptions); 7] {
        [
            (Kind::Boulders, &self.boulders),
            (Kind::Erratic, &self.erratics),
            (Kind::Tor, &self.tors),
            (Kind::Spire, &self.spires),
            (Kind::Arch, &self.arches),
            (Kind::Scree, &self.scree),
            (Kind::Mounds, &self.mounds),
        ]
    }

    /// Switches every rock feature off but `kind`, and the forest floor, beach life, gardens
    /// and cliffs too.
    pub fn only(&mut self, kind: Kind) {
        for (k, options) in [
            (Kind::Boulders, &mut self.boulders),
            (Kind::Erratic, &mut self.erratics),
            (Kind::Tor, &mut self.tors),
            (Kind::Spire, &mut self.spires),
            (Kind::Arch, &mut self.arches),
            (Kind::Scree, &mut self.scree),
            (Kind::Mounds, &mut self.mounds),
        ] {
            options.enabled &= k == kind;
        }
        self.forest_floor.enabled = false;
        self.beaches.enabled = false;
        self.gardens.enabled = false;
        self.cliffs.enabled = false;
    }
}

impl Section for NatureConfig {
    const NAME: &'static str = "nature";

    fn rules(&self, problems: &mut Problems) {
        self.gardens
            .rules(&format!("{}.gardens", Self::NAME), problems);
        for (kind, options) in self.features() {
            let at = format!("{}.{}", Self::NAME, kind.name());
            if options.min_size > options.max_size {
                problems.push(
                    &at,
                    format_args!(
                        "min_size {} is above max_size {}",
                        options.min_size, options.max_size
                    ),
                );
            }
            let (low, high) = kind.sizes();
            if options.max_size > high || options.min_size < low {
                problems.push(
                    &at,
                    format_args!(
                        "sizes must lie in {low}..={high} blocks for {}",
                        kind.name()
                    ),
                );
            }
        }
    }
}

/// What [`build`] gives: the populate hook and the clearings trees keep.
pub type Built = (Option<Box<dyn Hook>>, Option<Arc<dyn Clearings>>);

/// The natural features of a world as a populate hook, and the clearings trees keep for its
/// rock features; `None` for what is switched off. Rocks and the forest floor keep off
/// `keep_off` (the wonders' footprints).
pub fn build(
    config: &NatureConfig,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
    keep_off: Option<Arc<dyn Clearings>>,
) -> soulgen_core::Result<Built> {
    if !config.enabled {
        return Ok((None, None));
    }
    let sea_level = model.sea_level();
    let mut sites = Sites::new(config, seed.derive("nature"), model);
    if let Some(keep_off) = &keep_off {
        sites = sites.keeping_off(keep_off.clone());
    }
    let sites = sites.any().then(|| Arc::new(sites));
    let floor = config
        .forest_floor
        .enabled
        .then(|| floor::Floor::new(&config.forest_floor, resolver, seed.derive("forest_floor")))
        .transpose()?;
    let beach = config
        .beaches
        .enabled
        .then(|| {
            let seed = seed.derive("beaches");
            beach::Beach::new(&config.beaches, resolver, seed, sea_level)
        })
        .transpose()?;
    let cliffs = cliffs::Cliffs::new(&config.cliffs, resolver, seed.derive("cliffs"))?;
    if sites.is_none() && floor.is_none() && beach.is_none() && cliffs.is_none() {
        return Ok((None, None));
    }
    let nature = Nature {
        kinds: palette::kinds(resolver)?,
        palettes: palette::Palettes::new(resolver)?,
        sites: sites.clone(),
        floor,
        beach,
        keep_off,
        cliffs,
    };
    let clearings = sites.map(|s| s as Arc<dyn Clearings>);
    Ok((Some(Box::new(nature)), clearings))
}

/// The most clearings around one chunk: the 48-block cells and the chunks of gardens reaching
/// near it and the wonders' footprints.
const MAX_DISCS: usize = 47;
/// How far the forest floor and the beach life of a chunk reach beyond it, with their distance
/// to clearings.
const FLOOR_REACH: i32 = if floor::REACH > beach::REACH {
    floor::REACH
} else {
    beach::REACH
} + 2;

/// The populate hook of the natural features.
#[derive(Debug)]
struct Nature {
    kinds: Kinds,
    palettes: palette::Palettes,
    sites: Option<Arc<Sites>>,
    floor: Option<floor::Floor>,
    beach: Option<beach::Beach>,
    /// Ground the forest floor keeps off besides the rocks: the wonders' footprints.
    keep_off: Option<Arc<dyn Clearings>>,
    cliffs: Option<cliffs::Cliffs>,
}

impl Hook for Nature {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        let (cx, cz) = (chunk.pos.x, chunk.pos.z);
        let mut discs = [Disc::default(); MAX_DISCS];
        let (x0, z0) = (cx * 16 - FLOOR_REACH, cz * 16 - FLOOR_REACH);
        let area = [x0, z0, x0 + 15 + 2 * FLOOR_REACH, z0 + 15 + 2 * FLOOR_REACH];
        let mut n = self.sites.as_ref().map_or(0, |s| s.discs(area, &mut discs));
        if let Some(keep_off) = &self.keep_off
            && let Some(rest) = discs.get_mut(n..)
        {
            n += keep_off.discs(area, rest);
        }
        let discs = discs.get(..n).unwrap_or(&[]);
        let mut canvas = Canvas::new(chunk, &self.kinds).with_clearings(discs);
        if let Some(sites) = &self.sites
            && let Some(site) = sites.of_chunk(cx, cz)
        {
            canvas.grow_clear(|c| rock::grow(&site, c, &self.palettes));
        }
        if let Some(cliffs) = &self.cliffs {
            cliffs.grow(&mut canvas, &self.palettes, cx, cz);
        }
        if let Some(floor) = &self.floor {
            floor.grow(&mut canvas, cx, cz);
        }
        if let Some(beach) = &self.beach {
            beach.grow(&mut canvas, cx, cz);
        }
    }
}

#[cfg(test)]
mod tests;
