use soulgen_config::Config;

use super::*;
use crate::model::Model;

const SEED: WorldSeed = WorldSeed::new(-4_172_144_997_902_289_642);

/// The model (as the land) and the continent cell of a column well inland.
fn continent() -> (Model, [i32; 2]) {
    let model = Model::new(&Config::default(), SEED).unwrap();
    let cell = (0..200)
        .map(|i| f64::from(i * 512 - 50_000))
        .map(|x| model.column(x, 0.0).0.continent)
        .find(|c| c.coast_distance > 1500.0)
        .unwrap()
        .cell;
    (model, cell)
}

fn settings() -> Settings {
    Drainage::new(&RiversConfig::default(), &LakesConfig::default(), SEED, 63).settings
}

#[test]
fn defaults_are_valid_and_every_bad_value_is_reported() {
    let schema = crate::config::schema();
    assert_eq!(
        schema
            .resolve("default", None)
            .unwrap()
            .section::<RiversConfig>()
            .unwrap(),
        RiversConfig::default()
    );
    let file = "[rivers]\nlattice_spacing_blocks = 8\nmin_width_blocks = 12.0\n\
                max_width_blocks = 10.0\nsource_area_km2 = 20.0\nbig_river_area_km2 = 5.0\n";
    let problems = schema
        .resolve("default", Some(("test.toml", file)))
        .unwrap_err()
        .0;
    assert_eq!(
        problems,
        [
            "rivers.lattice_spacing_blocks: 8 is below 32",
            "rivers.min_width_blocks: is more than rivers.max_width_blocks",
            "rivers.source_area_km2: is not less than rivers.big_river_area_km2",
        ]
    );
}

/// Every river flows to the sea or a lake, its water never rising on the way; big rivers of
/// high order form; the plan stays small and is the same every time.
#[test]
fn rivers_flow_downhill_into_the_sea_or_a_lake() {
    let (model, cell) = continent();
    let plan = Plan::compute(cell, &model, &settings()).unwrap();
    let (width, depth) = plan.size();
    let (mut rivers, mut lakes, mut top_order, mut widest) = (0, 0, 0, 0.0_f32);
    for k in 0..width * depth {
        let node = plan.node_at(k);
        lakes += usize::from(node.kind == Kind::Lake);
        if node.kind != Kind::River {
            continue;
        }
        rivers += 1;
        top_order = top_order.max(node.order);
        widest = widest.max(node.width());
        let (mut at, mut level) = (k, node.level);
        for step in 0.. {
            assert!(step < width * depth, "river from {k} loops");
            let (next, next_level) = plan.receiver(at).unwrap();
            assert!(next_level <= level, "river from {k} rises at {next}");
            let kind = plan.node_at(next).kind;
            if matches!(kind, Kind::Sea | Kind::Lake) {
                break;
            }
            assert_eq!(kind, Kind::River);
            (at, level) = (next, next_level);
        }
    }
    assert!(rivers > 500, "{rivers} river nodes");
    assert!(lakes > 0, "no lake");
    assert!(top_order >= 3, "highest order {top_order}");
    assert!(widest >= 20.0, "widest {widest}");
    assert!(plan.memory() < 1 << 20, "{} bytes", plan.memory());

    let again = Plan::compute(cell, &model, &settings()).unwrap();
    let area = Bounds {
        x0: -1e9,
        z0: -1e9,
        x1: 1e9,
        z1: 1e9,
    };
    let (mut a, mut b) = (WaterBodies::default(), WaterBodies::default());
    plan.water_bodies(area, &mut a);
    again.water_bodies(area, &mut b);
    assert_eq!(a, b);
    assert_eq!(a.reaches.len(), rivers + plan.mouths().len());
}

/// Only a lake's outlet node carries its outflow river: no river reaches back through the lake
/// at the lake's first, unlowered level, high above the land of the basin.
#[test]
fn rivers_do_not_run_raised_through_lakes() {
    let (model, cell) = continent();
    let s = settings();
    let plan = Plan::compute(cell, &model, &s).unwrap();
    let (width, depth) = plan.size();
    for k in 0..width * depth {
        let node = plan.node_at(k);
        if node.kind != Kind::River {
            continue;
        }
        let [x, z] = plan.position(k);
        let ground = model.column(x, z).1;
        // At the sea's level, the sea's water fills a hollow the river runs through.
        assert!(
            node.level <= s.sea_level || node.level <= ground + 2.0 * s.min_lake_depth,
            "river at {x} {z}: level {} over land at {ground}",
            node.level
        );
    }
}

/// In the middle of a reach's course the ground lies in the channel below the river's water, and its
/// banks hold the water. Islands and gravel bars rise above it.
#[test]
fn columns_carve_channels_below_the_water() {
    let (model, cell) = continent();
    let drainage = Drainage::new(&RiversConfig::default(), &LakesConfig::default(), SEED, 63);
    let mut bodies = WaterBodies::default();
    let Some(plan) = &*drainage.plan(cell, &model) else {
        panic!("no plan");
    };
    plan.water_bodies(
        Bounds {
            x0: -1e9,
            z0: -1e9,
            x1: 1e9,
            z1: 1e9,
        },
        &mut bodies,
    );
    let mut checked = 0;
    for reach in bodies
        .reaches
        .iter()
        .filter(|r| r.order >= 2 && !matches!(r.form, Form::Island | Form::Braided))
        .take(300)
    {
        let [x, z] = reach.point(0.5);
        let (at, ground) = model.column(x, z);
        if at.continent.cell != cell {
            continue;
        }
        let water = drainage.sample(&at, ground, &model);
        let height = ground - water.carve;
        assert!(height < water.level, "{x} {z}: {height} {water:?}");
        assert_eq!(water.river, 1.0);
        checked += 1;
    }
    assert!(checked > 100, "{checked}");
}

/// Lakes at different levels near each other each keep their own water with dry land between:
/// a higher lake never floods a lower one's basin, standing beside its water on a wall.
#[test]
fn lakes_near_each_other_keep_their_own_levels() {
    let (model, cell) = continent();
    let drainage = Drainage::new(&RiversConfig::default(), &LakesConfig::default(), SEED, 63);
    let Some(plan) = &*drainage.plan(cell, &model) else {
        panic!("no plan");
    };
    let (width, depth) = plan.size();
    let lakes: Vec<_> = (0..width * depth)
        .filter_map(|k| {
            let node = plan.node_at(k);
            (node.kind == Kind::Lake).then(|| (plan.position(k), node.level))
        })
        .collect();
    let far = 2.0 * LAKE_KERNEL * plan.spacing;
    let mut pairs = 0;
    for (a, &([ax, az], low)) in lakes.iter().enumerate() {
        for &([bx, bz], high) in &lakes[a + 1..] {
            if low.to_bits() == high.to_bits() || (bx - ax).hypot(bz - az) > far {
                continue;
            }
            // The water level along the line between the two nodes, at most 2 blocks apart.
            let mut last: Option<f32> = None;
            for s in 0..=128 {
                let t = f64::from(s) / 128.0;
                let (x, z) = (ax + (bx - ax) * t, az + (bz - az) * t);
                let (at, ground) = model.column(x, z);
                let water = drainage.sample(&at, ground, &model);
                let lake = (water.river < 1.0 && water.level > 63.0).then_some(water.level);
                if let (Some(was), Some(now)) = (last, lake) {
                    assert_eq!(was, now, "lakes meet at {x} {z}");
                }
                last = lake;
            }
            pairs += 1;
        }
    }
    assert!(pairs > 0, "no lakes near each other");
}

/// A river that ends behind the beach or in the land of its delta runs on to the open sea: from
/// every last node an outlet leads there, each outlet and delta arm ends in water deep enough
/// to be the sea, and its channel lies below the sea's level all the way. The delta of the test
/// server's world (seed `soulgen`) that ended in a dead end, and a whole continent.
#[test]
fn rivers_open_into_the_sea() {
    let seed = WorldSeed::new(-2_022_051_715);
    let model = Model::new(&Config::default(), seed).unwrap();
    let drainage = Drainage::new(&RiversConfig::default(), &LakesConfig::default(), seed, 63);
    let cell = model.column(1410.0, -5342.0).0.continent.cell;
    let Some(plan) = &*drainage.plan(cell, &model) else {
        panic!("no plan");
    };
    let near = |m: &&plan::Mouth| (m.reach.from[0] - 1410.0).hypot(m.reach.from[1] + 5342.0) < 80.0;
    assert!(
        plan.mouths().iter().filter(near).count() >= 2,
        "no outlet or no arm"
    );
    for plan::Mouth { reach, .. } in plan.mouths() {
        for step in 0..=20 {
            let [x, z] = reach.point(f64::from(step) / 20.0);
            let (at, ground) = model.column(x, z);
            if at.continent.cell != cell {
                continue;
            }
            let height = ground - drainage.sample(&at, ground, &model).carve;
            assert!(
                height < 62.0,
                "the way to the sea is blocked at {x} {z}: {height}"
            );
        }
        let [x, z] = reach.to;
        assert!(model.column(x, z).1 < 61.0, "no open sea at {x} {z}");
    }
}

/// The biome searches of a new world's start ask for the plans of about 50 continents over and
/// over, from every thread: each is computed once, also in worlds pinned with the former default
/// of 8 cached plans.
#[test]
fn a_world_start_computes_each_plan_once() {
    let model = Model::new(&Config::default(), SEED).unwrap();
    let config = RiversConfig {
        lattice_spacing_blocks: 256,
        cached_plans: 8,
        ..RiversConfig::default()
    };
    let drainage = Drainage::new(&config, &LakesConfig::default(), SEED, 63);
    let cells: Vec<[i32; 2]> = (0..49).map(|n| [n % 7 - 3, n / 7 - 3]).collect();
    let rounds: Vec<Vec<Arc<Option<Plan>>>> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let (drainage, model, cells) = (&drainage, &model, &cells);
                s.spawn(move || {
                    let ask = |n: usize| drainage.plan(cells[(n + 12 * t) % 49], model);
                    let mut plans: Vec<_> = (0..49).map(ask).collect();
                    plans.rotate_right(12 * t);
                    plans
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for (n, cell) in cells.iter().enumerate() {
        let again = drainage.plan(*cell, &model);
        assert!(
            rounds.iter().all(|plans| Arc::ptr_eq(&plans[n], &again)),
            "the plan of {cell:?} was computed again"
        );
    }
}

/// No lake lies below the sea's level, whose water would rise over its shores: a hollow behind
/// the coast with a low rim in the test server's world (seed `soulgen`).
#[test]
fn lakes_never_lie_below_the_sea() {
    let model = Model::new(&Config::default(), WorldSeed::new(-2_022_051_715)).unwrap();
    let cell = model.column(5168.0, -3704.0).0.continent.cell;
    let seed = WorldSeed::new(-2_022_051_715);
    let s = Drainage::new(&RiversConfig::default(), &LakesConfig::default(), seed, 63).settings;
    let plan = Plan::compute(cell, &model, &s).unwrap();
    let (width, depth) = plan.size();
    let mut lakes = 0;
    for k in 0..width * depth {
        let node = plan.node_at(k);
        if node.kind == Kind::Lake {
            lakes += 1;
            assert!(
                node.level >= s.sea_level,
                "{:?}: {}",
                plan.position(k),
                node.level
            );
        }
    }
    assert!(lakes > 0, "no lake");
}
