//! Tuning of the built-in features: which Vanilla features are skipped or scaled (trees
//! SoulGen replaces, rarer diamonds), as feature rules of the pipeline that Soulshale's
//! features step applies per world.
//!
//! `[ores]` scales each ore's placed features (never to zero: every ore stays findable);
//! `[features]` adds rules for any placed feature or tag and comes last, so it overrides
//! `[ores]` and the modules' own rules.

use soulgen_config::{Config, Problems, Section};
use soulgen_core::pipeline::Pipeline;

use crate::to_f32;

soulgen_config::options! {
    /// Ores: how often the features step places each ore's Vanilla ore features, as a factor of
    /// Vanilla's (1 is Vanilla, 0.5 half as many). Ore veins in the terrain (large iron and
    /// copper veins) and loot are not changed. No ore can be switched off: every ore stays
    /// findable.
    pub struct OresConfig {
        /// Coal ore.
        pub coal: f64 = 1.0, 0.1..=10.0;
        /// Copper ore, including the large copper ore of dripstone caves.
        pub copper: f64 = 1.0, 0.1..=10.0;
        /// Iron ore.
        pub iron: f64 = 1.0, 0.1..=10.0;
        /// Gold ore, including the extra gold of badlands.
        pub gold: f64 = 1.0, 0.1..=10.0;
        /// Redstone ore.
        pub redstone: f64 = 1.0, 0.1..=10.0;
        /// Lapis lazuli ore.
        pub lapis: f64 = 1.0, 0.1..=10.0;
        /// Diamond ore: half of Vanilla's by default, so wealth does not come easy.
        pub diamond: f64 = 0.5, 0.1..=10.0;
        /// Emerald ore.
        pub emerald: f64 = 1.0, 0.1..=10.0;
        /// Nether quartz ore.
        pub quartz: f64 = 1.0, 0.1..=10.0;
        /// Nether gold ore.
        pub nether_gold: f64 = 1.0, 0.1..=10.0;
        /// Ancient debris.
        pub ancient_debris: f64 = 1.0, 0.1..=10.0;
    }
}

impl Section for OresConfig {
    const NAME: &'static str = "ores";

    fn rules(&self, _: &mut Problems) {}
}

impl OresConfig {
    /// Each ore's scale with the Vanilla placed features it applies to (`ice_cave_*`: the
    /// ores of ice caves).
    fn ores(&self) -> [(f64, &'static [&'static str]); 11] {
        [
            (
                self.coal,
                &[
                    "ore_coal_upper",
                    "ore_coal_lower",
                    "ice_cave_ore_coal_upper",
                    "ice_cave_ore_coal_lower",
                ],
            ),
            (
                self.copper,
                &["ore_copper", "ore_copper_large", "ice_cave_ore_copper"],
            ),
            (
                self.iron,
                &[
                    "ore_iron_upper",
                    "ore_iron_middle",
                    "ore_iron_small",
                    "ice_cave_ore_iron_upper",
                    "ice_cave_ore_iron_middle",
                    "ice_cave_ore_iron_small",
                ],
            ),
            (
                self.gold,
                &[
                    "ore_gold",
                    "ore_gold_lower",
                    "ore_gold_extra",
                    "ice_cave_ore_gold",
                    "ice_cave_ore_gold_lower",
                ],
            ),
            (
                self.redstone,
                &[
                    "ore_redstone",
                    "ore_redstone_lower",
                    "ice_cave_ore_redstone",
                    "ice_cave_ore_redstone_lower",
                ],
            ),
            (
                self.lapis,
                &[
                    "ore_lapis",
                    "ore_lapis_buried",
                    "ice_cave_ore_lapis",
                    "ice_cave_ore_lapis_buried",
                ],
            ),
            (
                self.diamond,
                &[
                    "ore_diamond",
                    "ore_diamond_medium",
                    "ore_diamond_large",
                    "ore_diamond_buried",
                    "ice_cave_ore_diamond",
                    "ice_cave_ore_diamond_medium",
                    "ice_cave_ore_diamond_large",
                    "ice_cave_ore_diamond_buried",
                ],
            ),
            (self.emerald, &["ore_emerald"]),
            (self.quartz, &["ore_quartz_nether", "ore_quartz_deltas"]),
            (self.nether_gold, &["ore_gold_nether", "ore_gold_deltas"]),
            (
                self.ancient_debris,
                &["ore_ancient_debris_large", "ore_debris_small"],
            ),
        ]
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

/// Adds the feature rules of `[ores]` (where not Vanilla's) and then of `[features]`.
pub(crate) fn add_feature_rules(
    config: &Config,
    pipeline: &mut Pipeline,
) -> soulgen_core::Result<()> {
    let ores = config
        .section::<OresConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let features = config
        .section::<FeaturesConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    for (scale, keys) in ores.ores() {
        if (scale - 1.0).abs() > f64::EPSILON {
            for key in keys {
                pipeline.add_feature_rule(format!("minecraft:{key}"), to_f32(scale));
            }
        }
    }
    for rule in features.rules {
        pipeline.add_feature_rule(rule.feature, to_f32(rule.scale));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(toml: &str) -> Vec<(String, f32)> {
        let config = crate::config::schema()
            .resolve("default", Some(("test.toml", toml)))
            .unwrap();
        let mut pipeline = Pipeline::default();
        add_feature_rules(&config, &mut pipeline).unwrap();
        pipeline
            .feature_rules()
            .iter()
            .map(|r| (r.feature.clone(), r.scale))
            .collect()
    }

    #[test]
    fn defaults_halve_diamonds_only() {
        let rules = rules("");
        assert_eq!(rules.len(), 8);
        assert!(
            rules
                .iter()
                .all(|(f, s)| f.contains("ore_diamond") && (s - 0.5).abs() < f32::EPSILON)
        );
    }

    #[test]
    fn feature_rules_come_after_ores() {
        let rules = rules(
            "[ores]\ndiamond = 1.0\ncoal = 2.0\n\
             [[features.rules]]\nfeature = \"minecraft:ore_coal_upper\"\nscale = 0.0\n",
        );
        assert_eq!(
            rules,
            [
                ("minecraft:ore_coal_upper".to_owned(), 2.0),
                ("minecraft:ore_coal_lower".to_owned(), 2.0),
                ("minecraft:ice_cave_ore_coal_upper".to_owned(), 2.0),
                ("minecraft:ice_cave_ore_coal_lower".to_owned(), 2.0),
                ("minecraft:ore_coal_upper".to_owned(), 0.0),
            ]
        );
    }

    #[test]
    fn ores_cannot_be_switched_off() {
        let error = crate::config::schema()
            .resolve("default", Some(("test.toml", "[ores]\ndiamond = 0.0\n")))
            .unwrap_err();
        assert!(error.to_string().contains("ores.diamond"), "{error}");
    }
}
