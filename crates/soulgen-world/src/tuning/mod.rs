//! Tuning of the built-in features: which Vanilla features are skipped or scaled (trees
//! SoulGen replaces, ores), as feature rules of the pipeline that Soulshale's features step
//! applies per world.
//!
//! `[ores]` scales each ore's placed features and, through [`provinces`], makes regions of the
//! world richer in the ores their geology favours and the rest poorer, so each ore's average
//! stays its scale. `[feature_boosts]` places decorative features (coral, geodes, glow lichen,
//! dripstone, flowers) more often in the regions that suit them, through [`boosts`].
//! `[features]` adds rules for any placed feature or tag and comes last, so it overrides the
//! others and the modules' own rules.

pub mod boosts;
pub mod exposure;
pub mod provinces;

use std::sync::Arc;

use soulgen_config::{Config, Problems, Section};
use soulgen_core::block::Resolver;
use soulgen_core::field::{ColumnSample, WorldModel};
use soulgen_core::pipeline::{FeatureFactors, Pipeline};
use soulgen_core::pos::ChunkPos;
use soulgen_core::seed::WorldSeed;

use crate::caves::CavePlan;
use crate::model::Model;
use crate::to_f32;
use boosts::{Boost, Boosts, BoostsConfig};
use exposure::{ExposedOptions, ExposedOres};
use provinces::{
    AridOptions, BasinOptions, FIELDS, MountainBeltOptions, Provinces, ShieldOptions, Weights,
};

soulgen_config::options! {
    /// Ores of the Overworld: how often the features step places each ore's Vanilla ore features, as a factor of
    /// Vanilla's world average (1 is Vanilla, 0.5 half as many, 0 none), and the ore provinces:
    /// regions whose geology makes them richer in some ores (`docs/design/ore-provinces.md`).
    /// Ore veins in the terrain (large iron and copper veins) and loot are not changed.
    /// Switching an ore off makes it unobtainable from ore blocks; the defaults never do.
    pub struct OresConfig {
        /// Whether ore provinces vary the ores by region; without them every ore is spread
        /// evenly at its scale, as in Vanilla.
        pub provinces: bool = true;
        /// Coal ore.
        pub coal: f64 = 1.0, 0.0..=10.0;
        /// Copper ore, including the large copper ore of dripstone caves.
        pub copper: f64 = 1.0, 0.0..=10.0;
        /// Iron ore.
        pub iron: f64 = 1.0, 0.0..=10.0;
        /// Gold ore, including the extra gold of badlands.
        pub gold: f64 = 1.0, 0.0..=10.0;
        /// Redstone ore.
        pub redstone: f64 = 1.0, 0.0..=10.0;
        /// Lapis lazuli ore.
        pub lapis: f64 = 1.0, 0.0..=10.0;
        /// Diamond ore: half of Vanilla's by default, so wealth does not come easy.
        pub diamond: f64 = 0.5, 0.0..=10.0;
        /// Emerald ore (only in mountain biomes, as in Vanilla).
        pub emerald: f64 = 1.0, 0.0..=10.0;
        /// Exposed ores: how much of each ore lying open to caves turns back into rock.
        pub exposed: ExposedOptions = ExposedOptions::default();
        /// Mountain belts: young ranges where erosion is low.
        pub mountain_belt: MountainBeltOptions = MountainBeltOptions::default();
        /// Arid lands: hot deserts and badlands.
        pub arid: AridOptions = AridOptions::default();
        /// Shields: old, worn-flat ground far inland.
        pub shield: ShieldOptions = ShieldOptions::default();
        /// Lowland basins: flat, not dry lowland towards the coasts.
        pub basin: BasinOptions = BasinOptions::default();
    }
}

impl Section for OresConfig {
    const NAME: &'static str = "ores";

    fn rules(&self, _: &mut Problems) {}
}

/// The Overworld ores, in the order of the per-chunk factors of [`provinces`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ore {
    /// Coal.
    Coal,
    /// Copper.
    Copper,
    /// Iron.
    Iron,
    /// Gold.
    Gold,
    /// Redstone.
    Redstone,
    /// Lapis lazuli.
    Lapis,
    /// Diamond.
    Diamond,
    /// Emerald.
    Emerald,
}

impl Ore {
    /// Every Overworld ore, in factor order.
    pub const ALL: [Self; 8] = [
        Self::Coal,
        Self::Copper,
        Self::Iron,
        Self::Gold,
        Self::Redstone,
        Self::Lapis,
        Self::Diamond,
        Self::Emerald,
    ];

    /// Its name in the configuration (`coal`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Coal => "coal",
            Self::Copper => "copper",
            Self::Iron => "iron",
            Self::Gold => "gold",
            Self::Redstone => "redstone",
            Self::Lapis => "lapis",
            Self::Diamond => "diamond",
            Self::Emerald => "emerald",
        }
    }

    /// Its block in stone (`coal_ore`); in deepslate with the prefix `deepslate_`.
    const fn block(self) -> &'static str {
        match self {
            Self::Coal => "coal_ore",
            Self::Copper => "copper_ore",
            Self::Iron => "iron_ore",
            Self::Gold => "gold_ore",
            Self::Redstone => "redstone_ore",
            Self::Lapis => "lapis_ore",
            Self::Diamond => "diamond_ore",
            Self::Emerald => "emerald_ore",
        }
    }

    /// Its Vanilla placed features (`ice_cave_*`: the ores of ice caves).
    const fn features(self) -> &'static [&'static str] {
        match self {
            Self::Coal => &[
                "ore_coal_upper",
                "ore_coal_lower",
                "ice_cave_ore_coal_upper",
                "ice_cave_ore_coal_lower",
            ],
            Self::Copper => &["ore_copper", "ore_copper_large", "ice_cave_ore_copper"],
            Self::Iron => &[
                "ore_iron_upper",
                "ore_iron_middle",
                "ore_iron_small",
                "ice_cave_ore_iron_upper",
                "ice_cave_ore_iron_middle",
                "ice_cave_ore_iron_small",
            ],
            Self::Gold => &[
                "ore_gold",
                "ore_gold_lower",
                "ore_gold_extra",
                "ice_cave_ore_gold",
                "ice_cave_ore_gold_lower",
            ],
            Self::Redstone => &[
                "ore_redstone",
                "ore_redstone_lower",
                "ice_cave_ore_redstone",
                "ice_cave_ore_redstone_lower",
            ],
            Self::Lapis => &[
                "ore_lapis",
                "ore_lapis_buried",
                "ice_cave_ore_lapis",
                "ice_cave_ore_lapis_buried",
            ],
            Self::Diamond => &[
                "ore_diamond",
                "ore_diamond_medium",
                "ore_diamond_large",
                "ore_diamond_buried",
                "ice_cave_ore_diamond",
                "ice_cave_ore_diamond_medium",
                "ice_cave_ore_diamond_large",
                "ice_cave_ore_diamond_buried",
            ],
            Self::Emerald => &["ore_emerald"],
        }
    }
}

impl OresConfig {
    /// The scale of an Overworld ore.
    pub fn scale(&self, ore: Ore) -> f64 {
        match ore {
            Ore::Coal => self.coal,
            Ore::Copper => self.copper,
            Ore::Iron => self.iron,
            Ore::Gold => self.gold,
            Ore::Redstone => self.redstone,
            Ore::Lapis => self.lapis,
            Ore::Diamond => self.diamond,
            Ore::Emerald => self.emerald,
        }
    }
}

soulgen_config::options! {
    /// One feature rule.
    pub struct FeatureRuleConfig {
        /// A placed feature key as the biomes list it (`minecraft:trees_plains`) or `#` and a
        /// tag of them. An unknown one stops the world from starting.
        pub feature: String = String::new();
        /// How often it is placed, as a factor of Vanilla's: 0 skips it, 1 is Vanilla's, 0.5
        /// places each with probability one half.
        pub scale: f64 = 1.0, 0.0..=64.0;
    }
}

soulgen_config::options! {
    /// Features: rules for any of the built-in placed features, applied after `[ores]` and
    /// SoulGen's own rules (which they override). Skipping a feature can make a block
    /// unobtainable; the defaults never do.
    pub struct FeaturesConfig {
        /// The rules, in order: a later rule overrides an earlier one for the features both
        /// name.
        pub rules: Vec<FeatureRuleConfig> = Vec::new();
    }
}

impl Section for FeaturesConfig {
    const NAME: &'static str = "features";

    fn rules(&self, problems: &mut Problems) {
        for (i, rule) in self.rules.iter().enumerate() {
            if rule.feature.is_empty() {
                problems.push(
                    &format!("features.rules[{i}].feature"),
                    "names no placed feature",
                );
            }
        }
    }
}

/// Adds the feature rules of `[ores]` (regional where its provinces vary an ore, else where not
/// Vanilla's), of `[feature_boosts]` (regional) and then of `[features]`.
pub(crate) fn add_feature_rules(
    config: &Config,
    seed: WorldSeed,
    model: &Arc<Model>,
    caves: Option<&Arc<CavePlan>>,
    pipeline: &mut Pipeline,
) -> soulgen_core::Result<()> {
    let section_error = |e: soulgen_config::ConfigError| soulgen_core::Error::Config(e.to_string());
    let ores = config.section::<OresConfig>().map_err(section_error)?;
    let boosts = config.section::<BoostsConfig>().map_err(section_error)?;
    let features = config.section::<FeaturesConfig>().map_err(section_error)?;
    let provinces = ores
        .provinces
        .then(|| Provinces::new(&ores, model))
        .filter(|p| Ore::ALL.iter().any(|&o| p.varies(o)));
    for (index, ore) in Ore::ALL.into_iter().enumerate() {
        let scale = to_f32(ores.scale(ore));
        let regional = scale > 0.0 && provinces.as_ref().is_some_and(|p| p.varies(ore));
        for key in ore.features() {
            let feature = format!("minecraft:{key}");
            if regional {
                pipeline.add_regional_feature_rule(feature, scale, factor_index(index));
            } else if (scale - 1.0).abs() > f32::EPSILON {
                pipeline.add_feature_rule(feature, scale);
            }
        }
    }
    let boosts = boosts.enabled.then(|| Boosts::new(&boosts, seed, model));
    if boosts.is_some() {
        for (index, boost) in Boost::ALL.into_iter().enumerate() {
            for key in boost.features() {
                let factor = factor_index(Ore::ALL.len() + index);
                pipeline.add_regional_feature_rule(format!("minecraft:{key}"), 1.0, factor);
            }
        }
    }
    if provinces.is_some() || boosts.is_some() {
        pipeline.set_feature_factors(Box::new(Regions {
            model: Arc::clone(model),
            provinces,
            caves: caves.filter(|_| boosts.is_some()).cloned(),
            boosts,
        }));
    }
    for rule in features.rules {
        pipeline.add_feature_rule(rule.feature, to_f32(rule.scale));
    }
    Ok(())
}

/// Adds the guard of `[ores.exposed]`; it runs after the hooks added before it.
pub(crate) fn add_exposure_guard(
    config: &Config,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    pipeline: &mut Pipeline,
) -> soulgen_core::Result<()> {
    let ores = config
        .section::<OresConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    if let Some(guard) = ExposedOres::new(&ores.exposed, seed.derive("ores.exposed"), resolver)? {
        pipeline.add_hook(Box::new(guard));
    }
    Ok(())
}

#[cfg(test)]
mod tests;

fn factor_index(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// The per-chunk factors of the regional feature rules: the ores' (in [`Ore::ALL`] order), then
/// the boosts' (in [`Boost::ALL`] order), all from one climate sample at the chunk's centre; 1
/// for a part that is off. Immutable, shared by every thread.
#[derive(Debug)]
struct Regions {
    model: Arc<Model>,
    provinces: Option<Provinces>,
    boosts: Option<Boosts>,
    /// The cave plan whose provinces the underground boosts follow.
    caves: Option<Arc<CavePlan>>,
}

impl FeatureFactors for Regions {
    fn count(&self) -> usize {
        Ore::ALL.len() + Boost::ALL.len()
    }

    fn factors(&self, chunk: ChunkPos, out: &mut [f32]) {
        let mut column = [ColumnSample::default()];
        let at = [chunk.min_block_x() + 8, chunk.min_block_z() + 8];
        self.model.sample(&[at], FIELDS, &mut column);
        let weights = Weights::of(&column[0]);
        let ores = self
            .provinces
            .as_ref()
            .map_or([1.0; 8], |p| p.factors_at(&weights));
        let caves = self
            .caves
            .as_ref()
            .map(|plan| plan.province(self.model.as_ref(), at[0], at[1]));
        let boosts = self.boosts.as_ref().map_or([1.0; 6], |b| {
            b.factors_at(&column[0], &weights, (at[0], at[1]), caves.as_ref())
        });
        for (o, f) in out.iter_mut().zip(ores.into_iter().chain(boosts)) {
            *o = f;
        }
    }
}
