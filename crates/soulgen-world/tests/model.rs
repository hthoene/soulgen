//! Golden and determinism tests of the world model's fields.

use soulgen_config::Config;
use soulgen_core::field::{Field, FieldMaps, FieldSet, Grid, WorldModel};
use soulgen_core::seed::WorldSeed;
use soulgen_core::testing::{assert_golden, assert_order_independent, hash_area};
use soulgen_world::model::Model;
use soulgen_world::wonders::{Form, Nearby};

const SEED: WorldSeed = WorldSeed::new(-4_172_144_997_902_289_642);

#[test]
fn field_goldens() {
    let model = Model::new(&Config::default(), SEED).unwrap();
    for (field, golden) in [
        (Field::Height, 0x688d_6520_1ad0_a24b),
        (Field::WaterLevel, 0xbea3_42ae_4e32_7fe1),
        (Field::River, 0x5314_0288_5295_f24d),
        (Field::Temperature, 0xdf8d_2967_8318_5144),
        (Field::Landform, 0x48d2_4e06_1e8e_49ed),
    ] {
        let actual = hash_area((-3000, 1200), 4096, 64, |x, z| {
            f64::from(model.column(x, z).get(field))
        });
        assert_golden(field.name(), actual, golden);
    }
}

#[test]
fn columns_do_not_depend_on_order_threads_or_batches() {
    let model = Model::new(&Config::default(), SEED).unwrap();
    let positions: Vec<(i32, i32)> = (0..400).map(|i| (i * 37 - 7000, i * -53 + 900)).collect();
    assert_order_independent(&positions, |(x, z)| model.column(x, z));

    let grid = Grid {
        x0: -700,
        z0: 300,
        width: 33,
        depth: 29,
        step: 16,
    };
    let maps = FieldMaps::sample(&model, grid, FieldSet::ALL, 4);
    for j in 0..grid.depth {
        for i in 0..grid.width {
            let column = model.column(grid.x(i), grid.z(j));
            for field in Field::ALL {
                assert_eq!(
                    maps.get(field, i, j),
                    column.get(field),
                    "{field:?} {i} {j}"
                );
            }
        }
    }
    let climate_only = FieldMaps::sample(&model, grid, FieldSet::of(&[Field::Humidity]), 2);
    assert_eq!(
        climate_only.row(Field::Humidity, 5),
        maps.row(Field::Humidity, 5)
    );
}

/// The default model without rivers, for tests of climate and landforms over areas so wide
/// that planning their drainage would take minutes.
fn without_rivers() -> Result<Model, Box<dyn std::error::Error>> {
    let config = soulgen_world::config::schema().load("test", "[rivers]\nenabled = false\n")?;
    Ok(Model::new(&config, SEED)?)
}

#[test]
fn the_world_has_land_and_ocean_and_every_landform() {
    let model = without_rivers().unwrap();
    let (mut land, mut ocean) = (0, 0);
    let mut landforms = [0; 11];
    // Regions are as large as the default biome scale makes them.
    for z in (-24_576..24_576).step_by(192) {
        for x in (-24_576..24_576).step_by(192) {
            let c = model.column(x, z);
            if c.height > c.water_level {
                land += 1;
            } else {
                ocean += 1;
            }
            landforms[usize::from(c.landform)] += 1;
        }
    }
    assert!(land > 6000 && ocean > 6000, "land {land}, ocean {ocean}");
    assert!(landforms.iter().all(|n| *n > 10), "{landforms:?}");
    assert_eq!(model.landform_name(2), Some("mountains"));
    assert_eq!(model.landform_name(7), Some("great_peaks"));
    assert_eq!(model.landform_name(10), Some("dunes"));
    assert_eq!(model.landform_name(11), None);
}

/// The climate inputs Vanilla's biome table needs for its peaks and badlands occur on land, and
/// the ground under the peaks' inputs is mountainous.
#[test]
fn peak_and_badlands_inputs_occur_on_fitting_ground() {
    let model = without_rivers().unwrap();
    let (mut peaks, mut land, mut badlands, mut wooded) = (Vec::new(), Vec::new(), 0, 0);
    for z in (-24_576..24_576).step_by(96) {
        for x in (-24_576..24_576).step_by(96) {
            let c = model.column(x, z);
            let k = c.climate;
            if k.continentalness < -0.11 {
                continue;
            }
            land.push(c.height);
            let weird = k.ridges.abs();
            // Jagged and frozen peaks: not warm, erosion level 0, peaks of the ridges.
            if k.temperature < 0.2 && k.erosion < -0.78 && (0.5667..0.7667).contains(&weird) {
                peaks.push(c.height);
            }
            // Badlands and wooded badlands: hot, erosion low (plateau) or middle.
            if k.temperature > 0.55 && k.erosion < 0.05 {
                badlands += 1;
                if k.humidity > 0.1 && k.erosion < -0.375 {
                    wooded += 1;
                }
            }
        }
    }
    assert!(peaks.len() > 20, "peaks {}", peaks.len());
    let median = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    };
    let (peaks, land) = (median(&mut peaks), median(&mut land));
    assert!(
        peaks > land + 40.0,
        "median height under peak inputs {peaks}, on land {land}"
    );
    assert!(
        badlands > 100 && wooded > 10,
        "badlands {badlands}, wooded {wooded}"
    );
}

#[test]
fn shaped_wonders_hold_their_water() {
    let model = Model::new(&Config::default(), WorldSeed::new(-2_022_051_715)).unwrap();
    let shaped = model.shaped().unwrap();
    let mut found = (0, 0);
    // Three volcanoes and three cenotes of this seed stand here.
    for area in [[-14336, 2048, -4096, 15360], [9216, -6144, 15360, 6144]] {
        let [x0, z0, x1, z1] = area;
        for z in (z0..z1).step_by(1024) {
            for x in (x0..x1).step_by(1024) {
                let mut nearby = Nearby::EMPTY;
                shaped.near(&model, [x, z, x + 1023, z + 1023], &mut nearby);
                for s in nearby
                    .iter()
                    .filter(|s| (x..x + 1024).contains(&s.x) && (z..z + 1024).contains(&s.z))
                {
                    let (level, rim) = match s.form {
                        Form::Volcano(v) => {
                            found.0 += 1;
                            (v.level, f64::from(v.crater) * 1.1 + 1.0)
                        }
                        Form::Cenote(c) => {
                            found.1 += 1;
                            (c.level, f64::from(c.radius) * 1.15 + 1.0)
                        }
                        Form::SeaKarst(_) => continue,
                    };
                    let centre = model.column(s.x, s.z);
                    assert!(centre.height < level - 3.0, "{s:?}: {centre:?}");
                    // Every column of the rim stands above the water.
                    for i in 0..64 {
                        let angle = f64::from(i) * std::f64::consts::TAU / 64.0;
                        let (dx, dz) = (rim * angle.cos(), rim * angle.sin());
                        #[expect(clippy::cast_possible_truncation, reason = "near a shape")]
                        let (x, z) = (s.x + dx.round() as i32, s.z + dz.round() as i32);
                        let c = model.column(x, z);
                        assert!(c.height > level + 1.0, "{s:?} rim {x},{z}: {c:?}");
                    }
                }
            }
        }
    }
    assert!(found.0 >= 1 && found.1 >= 1, "{found:?}");
}
