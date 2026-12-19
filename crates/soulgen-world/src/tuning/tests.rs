use std::sync::Arc;

use soulgen_core::pipeline::{FeatureFactors, Pipeline};
use soulgen_core::seed::WorldSeed;

use super::provinces::{Provinces, Weights};
use super::*;

fn config(toml: &str) -> Config {
    crate::config::schema()
        .resolve("default", Some(("test.toml", toml)))
        .unwrap()
}

fn pipeline(toml: &str) -> Pipeline {
    let config = config(toml);
    let model = Arc::new(Model::new(&config, WorldSeed::new(1)).unwrap());
    let mut pipeline = Pipeline::default();
    add_feature_rules(&config, &model, &mut pipeline).unwrap();
    pipeline
}

fn rules(toml: &str) -> Vec<(String, f32, Option<u32>)> {
    pipeline(toml)
        .feature_rules()
        .iter()
        .map(|r| (r.feature.clone(), r.scale, r.factor))
        .collect()
}

#[test]
fn defaults_vary_every_ore_by_province_and_halve_diamonds() {
    let pipeline = pipeline("");
    let rules = pipeline.feature_rules();
    assert_eq!(rules.len(), 35);
    assert!(rules.iter().all(|r| r.factor.is_some()));
    for rule in rules {
        let half = rule.feature.contains("ore_diamond");
        assert_eq!(rule.scale, if half { 0.5 } else { 1.0 }, "{}", rule.feature);
    }
    assert_eq!(
        pipeline.feature_factors().map(FeatureFactors::count),
        Some(8)
    );
}

#[test]
fn without_provinces_only_diamonds_change() {
    let rules = rules("[ores]\nprovinces = false\n");
    assert_eq!(rules.len(), 8);
    assert!(rules.iter().all(|(f, s, factor)| f.contains("ore_diamond")
        && (*s - 0.5).abs() < f32::EPSILON
        && factor.is_none()));
}

#[test]
fn feature_rules_come_after_ores() {
    let rules = rules(
        "[ores]\nprovinces = false\ndiamond = 1.0\ncoal = 2.0\n\
         [[features.rules]]\nfeature = \"minecraft:ore_coal_upper\"\nscale = 0.0\n",
    );
    let coal = |f: &str| (format!("minecraft:{f}"), 2.0, None);
    assert_eq!(
        rules,
        [
            coal("ore_coal_upper"),
            coal("ore_coal_lower"),
            coal("ice_cave_ore_coal_upper"),
            coal("ice_cave_ore_coal_lower"),
            ("minecraft:ore_coal_upper".to_owned(), 0.0, None),
        ]
    );
}

#[test]
fn an_ore_switched_off_is_skipped_everywhere() {
    let rules = rules("[ores]\nemerald = 0.0\n");
    let emerald = rules
        .iter()
        .find(|(f, ..)| f == "minecraft:ore_emerald")
        .unwrap();
    assert_eq!(emerald.1, 0.0);
    assert_eq!(emerald.2, None);
}

#[test]
fn provinces_are_richer_and_the_rest_poorer() {
    let config = config("");
    let ores = config.section::<OresConfig>().unwrap();
    let model = Arc::new(Model::new(&config, WorldSeed::new(1)).unwrap());
    let provinces = Provinces::new(&ores, model);
    let land = |provinces: [f32; 4]| Weights {
        provinces,
        land: 1.0,
    };
    let outside = provinces.factors_at(&land([0.0; 4]));
    let shield = provinces.factors_at(&land([0.0, 0.0, 1.0, 0.0]));
    let basin = provinces.factors_at(&land([0.0, 0.0, 0.0, 1.0]));
    let [coal, iron, diamond] = [0, 2, 6];
    assert!(
        shield[diamond] > 1.0 && outside[diamond] < 1.0,
        "{shield:?} {outside:?}"
    );
    assert!(
        shield[iron] > 1.0 && outside[iron] < 1.0,
        "{shield:?} {outside:?}"
    );
    assert!(
        basin[coal] > 1.0 && outside[coal] < 1.0,
        "{basin:?} {outside:?}"
    );
    // Never gone: every ore stays findable everywhere.
    assert!(outside.iter().all(|&f| f > 0.2), "{outside:?}");
}
