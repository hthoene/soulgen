//! Golden and determinism tests of the world model's fields. The placeholder modules
//! (continents, climate, landforms, hydrology) change these goldens when they are replaced.

use soulgen_config::Config;
use soulgen_core::field::{Field, FieldMaps, FieldSet, Grid, WorldModel};
use soulgen_core::seed::WorldSeed;
use soulgen_core::testing::{assert_golden, assert_order_independent, hash_area};
use soulgen_world::model::Model;

const SEED: WorldSeed = WorldSeed::new(-4_172_144_997_902_289_642);

#[test]
fn field_goldens() {
    let model = Model::new(&Config::default(), SEED).unwrap();
    for (field, golden) in [
        (Field::Height, 0xe537_3404_c0fa_4131),
        (Field::WaterLevel, 0x6305_c991_37d8_bf52),
        (Field::Temperature, 0xecc6_f374_08af_f867),
        (Field::Landform, 0xffd8_f3c6_7f13_7f9c),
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

#[test]
fn the_world_has_land_and_ocean_and_every_landform() {
    let model = Model::new(&Config::default(), SEED).unwrap();
    let (mut land, mut ocean) = (0, 0);
    let mut landforms = [0; 2];
    for z in (-8192..8192).step_by(256) {
        for x in (-8192..8192).step_by(256) {
            let c = model.column(x, z);
            if c.height > c.water_level {
                land += 1;
            } else {
                ocean += 1;
            }
            landforms[usize::from(c.landform)] += 1;
        }
    }
    assert!(land > 400 && ocean > 400, "land {land}, ocean {ocean}");
    assert!(landforms.iter().all(|n| *n > 100), "{landforms:?}");
    assert_eq!(model.landform_name(1), Some("mountains"));
    assert_eq!(model.landform_name(2), None);
}
