use std::sync::Arc;

use soulgen_core::pipeline::{FeatureFactors, Pipeline};
use soulgen_core::seed::WorldSeed;

use soulgen_core::field::ColumnSample;

use super::boosts::{Boosts, BoostsConfig};
use super::provinces::{Provinces, Weights};
use super::*;
use exposure::ExposedOres;

fn config(toml: &str) -> Config {
    crate::config::schema()
        .resolve("default", Some(("test.toml", toml)))
        .unwrap()
}

fn pipeline(toml: &str) -> Pipeline {
    let config = config(toml);
    let model = Arc::new(Model::new(&config, WorldSeed::new(1)).unwrap());
    let mut pipeline = Pipeline::default();
    add_feature_rules(&config, WorldSeed::new(1), &model, None, &mut pipeline).unwrap();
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
    let pipeline = pipeline("[feature_boosts]\nenabled = false\n");
    let rules = pipeline.feature_rules();
    assert_eq!(rules.len(), 35);
    assert!(rules.iter().all(|r| r.factor.is_some()));
    for rule in rules {
        let half = rule.feature.contains("ore_diamond");
        assert_eq!(rule.scale, if half { 0.5 } else { 1.0 }, "{}", rule.feature);
    }
    assert_eq!(
        pipeline.feature_factors().map(FeatureFactors::count),
        Some(14)
    );
}

#[test]
fn without_provinces_only_diamonds_change() {
    let rules = rules("[ores]\nprovinces = false\n[feature_boosts]\nenabled = false\n");
    assert_eq!(rules.len(), 8);
    assert!(rules.iter().all(|(f, s, factor)| f.contains("ore_diamond")
        && (*s - 0.5).abs() < f32::EPSILON
        && factor.is_none()));
}

#[test]
fn feature_rules_come_after_ores() {
    let rules = rules(
        "[ores]\nprovinces = false\ndiamond = 1.0\ncoal = 2.0\n\
         [feature_boosts]\nenabled = false\n\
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
    let provinces = Provinces::new(&ores, &model);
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

#[test]
fn boosts_follow_their_regions_and_geodes_stay_balanced() {
    let config = config("");
    let model = Model::new(&config, WorldSeed::new(1)).unwrap();
    let boosts = Boosts::new(
        &config.section::<BoostsConfig>().unwrap(),
        WorldSeed::new(1),
        &model,
    );
    let mut column = ColumnSample::default();
    let land = |provinces: [f32; 4]| Weights {
        provinces,
        land: 1.0,
    };
    let [coral, geodes, lichen, dripstone] = [0, 1, 2, 3];
    // Cool, dry, coastal: nothing but the geodes' balance changes.
    column.climate.temperature = -0.2;
    column.climate.humidity = -0.5;
    column.climate.continentalness = 0.0;
    let plain = boosts.factors_at(&column, &land([0.0; 4]), (0, 0), None);
    assert!(plain[geodes] < 1.0, "{plain:?}");
    for k in [coral, lichen, dripstone] {
        assert!((plain[k] - 1.0).abs() < 1e-6, "{plain:?}");
    }
    let mountains = boosts.factors_at(&column, &land([1.0, 0.0, 0.0, 0.0]), (0, 0), None);
    assert!(mountains[geodes] > 1.0, "{mountains:?}");
    // Hot sea near the coast: lagoons.
    column.climate.temperature = 0.9;
    column.climate.continentalness = -0.15;
    assert!(boosts.factors_at(&column, &land([0.0; 4]), (0, 0), None)[coral] > 2.9);
    // Humid and far inland: glow lichen and karst.
    column.climate.temperature = 0.0;
    column.climate.humidity = 0.5;
    column.climate.continentalness = 0.6;
    let karst = boosts.factors_at(&column, &land([0.0; 4]), (0, 0), None);
    assert!(karst[lichen] > 2.4 && karst[dripstone] > 1.9, "{karst:?}");
    // Flower valleys cover part of the land, scattered.
    let flowers = 4;
    let (mut inside, mut total) = (0, 0);
    for x in (0..4096).step_by(16) {
        for z in (0..4096).step_by(16) {
            let f = boosts.factors_at(&column, &Weights::default(), (x, z), None)[flowers];
            assert!((1.0..=4.0).contains(&f), "{f}");
            inside += i32::from(f > 2.0);
            total += 1;
        }
    }
    let share = f64::from(inside) / f64::from(total);
    assert!((0.03..0.3).contains(&share), "{share}");
}

#[test]
fn exposure_guard_hides_a_share_of_open_ore_only() {
    use soulgen_core::headless::{Names, OwnedChunk};
    use soulgen_core::hook::Hook;
    use soulgen_core::pos::ChunkPos;

    let names = Names::default();
    let id = |s: &str| names.block_id(&format!("minecraft:{s}"));
    let options = config("").section::<OresConfig>().unwrap().exposed;
    let guard = ExposedOres::new(&options, 7, &names).unwrap().unwrap();
    let mut chunk = OwnedChunk::new(ChunkPos { x: 3, z: -2 }, -64, 128, id("stone").0, 0);
    let mut data = chunk.data();
    for x in 0..16 {
        for z in 0..16 {
            // Coal under a floor of cave air, deepslate coal and diamonds sealed in rock.
            data.set(x, 11, z, id("cave_air"));
            data.set(x, 10, z, id("coal_ore"));
            data.set(x, -20, z, id("deepslate_coal_ore"));
            data.set(x, -30, z, id("diamond_ore"));
            data.set(x, -31, z, id("cave_air"));
        }
    }
    guard.run(&mut data);
    let count = |y: i32, block: &str| {
        (0..256)
            .filter(|&i| data.get(i % 16, y, i / 16) == Some(id(block)))
            .count()
    };
    let hidden = count(10, "stone");
    assert_eq!(hidden + count(10, "coal_ore"), 256);
    assert!(
        (50..130).contains(&hidden),
        "{hidden} of 256 at {}",
        options.coal
    );
    assert_eq!(count(-20, "deepslate_coal_ore"), 256);
    // Diamonds are left to the caverns' own guard by default.
    assert_eq!(count(-30, "diamond_ore"), 256);
}
