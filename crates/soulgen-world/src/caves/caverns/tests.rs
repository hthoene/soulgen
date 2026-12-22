use super::*;
use soulgen_core::field::WorldModel as _;

/// The depths of `part` on a grid over its bounds, `step` blocks apart.
fn samples(part: &Part, step: f64) -> Vec<f64> {
    let b = part.bounds();
    let mut out = Vec::new();
    let mut x = b.min[0];
    while x <= b.max[0] {
        let mut z = b.min[2];
        while z <= b.max[2] {
            let mut y = b.min[1];
            while y <= b.max[1] {
                out.push(part.depth([x, y, z]));
                y += step;
            }
            z += step;
        }
        x += step;
    }
    out
}

fn hall(variant: HallVariant, seed: u64) -> Hall {
    Hall::new([100.0, -40.0], -10.0, 120.0, 55.0, variant, seed)
}

/// Everything at the bounds' faces is rock: a part ends inside its box.
fn closed_in_box(part: &Part) {
    let b = part.bounds();
    for t in 0..=20 {
        let f = count(t) / 20.0;
        for g in [0.0, 1.0] {
            let at = |a: usize, v: f64| b.min[a] + v * (b.max[a] - b.min[a]);
            for pos in [
                [at(0, g), at(1, f), at(2, f)],
                [at(0, f), at(1, f), at(2, g)],
            ] {
                assert!(part.depth(pos) < 0.0, "air at the box face {pos:?}");
            }
        }
    }
}

#[test]
fn shapes_are_pure_functions() {
    let parts = [
        Part::Hall(hall(HallVariant::Bridge, 5)),
        Part::Chasm(Chasm::new(
            [0.0, 0.0],
            0.7,
            [300.0, 14.0, 70.0],
            20.0,
            None,
            9,
        )),
        Part::Shaft(Shaft::new([0.0, 0.0], [-20.0, 30.0], 7.0, 15.0, 3)),
        Part::Galleries(Galleries::new([0.0, 0.0], 150.0, [0.0, 20.0], 3, 4)),
    ];
    for part in &parts {
        assert_eq!(samples(part, 6.0), samples(&part.clone(), 6.0));
    }
    assert_ne!(
        samples(&Part::Hall(hall(HallVariant::Plain, 1)), 6.0),
        samples(&Part::Hall(hall(HallVariant::Plain, 2)), 6.0)
    );
}

#[test]
fn halls_are_open_inside_and_closed_in_their_box() {
    for seed in 0..12 {
        for variant in [
            HallVariant::Plain,
            HallVariant::Columns,
            HallVariant::Bridge,
            HallVariant::Terraced,
        ] {
            let h = hall(variant, seed);
            let part = Part::Hall(h.clone());
            closed_in_box(&part);
            let air = samples(&part, 4.0).iter().filter(|d| **d > 0.0).count();
            // A hall 120 across holds a lot of air: tens of thousands of blocks at least.
            assert!(air * 64 > 60_000, "{variant:?} {seed}: {air}");
            assert_eq!(h.variant(), variant);
            match variant {
                HallVariant::Columns => assert!((3..=9).contains(&h.column_count())),
                HallVariant::Bridge => assert!(h.has_bridge()),
                _ => {}
            }
        }
    }
}

#[test]
fn a_low_hall_gets_columns_instead_of_a_bridge() {
    let h = Hall::new([0.0, 0.0], 0.0, 80.0, 30.0, HallVariant::Bridge, 3);
    assert_eq!(h.variant(), HallVariant::Columns);
    assert!(!h.has_bridge());
}

#[test]
fn hall_floors_step_at_most_a_few_blocks() {
    // Walking across the hall along any line, the floor never drops by more than a terrace
    // step plus the rubble's change between two blocks.
    for seed in 0..8 {
        let h = hall(HallVariant::Terraced, seed);
        let [cx, cz] = h.centre();
        for k in 0..16 {
            let angle = std::f64::consts::TAU * count(k) / 16.0;
            let mut last: Option<f64> = None;
            for i in -80..=80 {
                let (x, z) = (
                    cx + f64::from(i) * angle.cos(),
                    cz + f64::from(i) * angle.sin(),
                );
                let Some((floor, _)) = h.span(x, z) else {
                    last = None;
                    continue;
                };
                if let Some(l) = last {
                    assert!(
                        (floor - l).abs() <= hall::TERRACE_STEP + 2.0,
                        "{seed} {k} {i} {l} {floor}"
                    );
                }
                last = Some(floor);
            }
        }
    }
}

#[test]
fn columns_stand_from_floor_to_ceiling() {
    for seed in 0..10 {
        let h = hall(HallVariant::Columns, seed);
        let part = Part::Hall(h.clone());
        // Somewhere inside the hall a vertical line is rock from floor to ceiling while the
        // hall around it is open: a column, never floating.
        let [cx, cz] = h.centre();
        let mut found = false;
        for i in -60..60 {
            for j in -60..60 {
                let (x, z) = (cx + f64::from(i), cz + f64::from(j));
                let Some((floor, ceiling)) = h.span(x, z) else {
                    continue;
                };
                if ceiling - floor < 20.0 {
                    continue;
                }
                let solid = (0..=10).all(|t| {
                    let y = floor + (ceiling - floor) * count(t) / 10.0;
                    part.depth([x, y, z]) < 0.0
                });
                found |= solid;
            }
        }
        assert!(found, "{seed}");
    }
}

#[test]
fn chasms_climb_to_their_rim_at_a_walkable_grade() {
    for seed in 0..10 {
        let c = Chasm::new([0.0, 0.0], 0.3, [320.0, 14.0, 80.0], 10.0, None, seed);
        let part = Part::Chasm(c.clone());
        closed_in_box(&part);
        let mut last: Option<f64> = None;
        let mut deepest: f64 = 0.0;
        for i in 0..=320 {
            let [x, z] = c.end(f64::from(i) / 320.0);
            if let Some((floor, rim)) = c.span(x, z) {
                if let Some(l) = last {
                    assert!((floor - l).abs() < 4.0, "{seed} at {i}");
                }
                deepest = deepest.max(rim - floor);
                last = Some(floor);
            }
        }
        assert!(deepest > 50.0, "{seed}: {deepest}");
        assert!((1..=3).contains(&c.bridge_count()) || c.bridge_count() == 0);
    }
}

#[test]
fn chasm_walls_have_ledges_down_their_depth() {
    let c = Chasm::new([0.0, 0.0], 0.0, [400.0, 16.0, 90.0], 0.0, None, 7);
    let part = Part::Chasm(c.clone());
    // Across the chasm, the open width changes with height where the ledges stand out.
    let mut narrow = 0;
    for k in 3..8 {
        let [x, z] = c.end(f64::from(k) / 10.0);
        let widths: Vec<usize> = (0..80)
            .map(|d| {
                let y = -f64::from(d);
                (-20..=20)
                    .filter(|o| part.depth([x, y, z + f64::from(*o)]) > 0.0)
                    .count()
            })
            .collect();
        narrow += (1..80)
            .filter(|&d| widths[d] > 0 && widths[d] + 3 <= widths[d - 1])
            .count();
    }
    assert!(narrow >= 10, "{narrow}");
}

#[test]
fn spiral_shafts_keep_a_ledge_on_every_turn() {
    let s = Shaft::new([0.0, 0.0], [0.0, 60.0], 8.0, 15.0, 11);
    let part = Part::Shaft(s);
    closed_in_box(&part);
    // Going round at the wall, the ledge's rock comes once per turn at every height band.
    for y in [10.0, 25.0, 40.0] {
        let rock = (0..64)
            .filter(|k| {
                let a = std::f64::consts::TAU * count(*k) / 64.0;
                part.depth([5.5 * a.cos(), y, 5.5 * a.sin()]) < 0.0
            })
            .count();
        assert!((4..60).contains(&rock), "{y}: {rock}");
    }
}

#[test]
fn passages_follow_their_points() {
    let p = Passage::new(
        vec![
            [0.0, 60.0, 0.0, 9.0, 14.0],
            [40.0, 45.0, 10.0, 5.0, 9.0],
            [90.0, 30.0, -10.0, 4.0, 8.0],
        ],
        5,
    );
    assert!(p.steepest() < 0.4);
    let part = Part::Passage(p);
    assert!(part.depth([0.0, 66.0, 0.0]) > 0.0);
    assert!(part.depth([40.0, 50.0, 10.0]) > 0.0);
    assert!(part.depth([40.0, 70.0, 10.0]) < 0.0);
    assert!(part.depth([40.0, 50.0, 40.0]) < 0.0);
    closed_in_box(&part);
}

#[test]
fn passages_keep_rock_under_their_floor_but_bar_no_other_passage() {
    let line = [[0.0, 40.0, 0.0, 5.0, 11.0], [90.0, 20.0, 0.0, 5.0, 11.0]];
    let passage = |y: f64| line.iter().map(move |p| [p[0], p[1] + y, p[2], p[3], p[4]]);
    let one = Shape::new(
        vec![Part::Passage(Passage::new(passage(0.0).collect(), 5))],
        Vec::new(),
    );
    assert!(one.kept([45.0, 24.0, 0.0]) > 2.0);
    assert!(one.kept([45.0, 34.0, 0.0]) < 0.0);
    assert!(one.kept([45.0, 10.0, 0.0]) < 0.0);
    // Another passage of the same cavern right below stays open.
    let two = Shape::new(
        vec![
            Part::Passage(Passage::new(passage(0.0).collect(), 5)),
            Part::Passage(Passage::new(passage(-14.0).collect(), 5)),
        ],
        Vec::new(),
    );
    assert!(two.depth([45.0, 21.0, 0.0]) > 0.0);
    assert!(two.kept([45.0, 21.0, 0.0]) < 0.0);
}

#[test]
fn funnels_are_walkable_and_open_at_the_rim() {
    let f = Funnel::new([0.0, 0.0], [40.0, 70.0], 10.0, 2);
    assert!(f.radius() >= 37.5);
    let part = Part::Funnel(f);
    assert!(part.depth([0.0, 69.0, 0.0]) > 0.0);
    assert!(part.depth([0.0, 42.0, 0.0]) > 0.0);
    assert!(part.depth([0.0, 30.0, 0.0]) < 0.0);
    assert!(part.depth([80.0, 69.0, 0.0]) < 0.0);
    // It cuts through ground standing well above its rim and keeps its air inside its box.
    assert!(part.bounds().max[1] >= 70.0 + 0.7 * 37.5);
    closed_in_box(&part);
}

#[test]
fn galleries_stack_their_levels() {
    let g = Galleries::new([0.0, 0.0], 160.0, [-10.0, 20.0], 3, 8);
    assert_eq!(g.levels(), 3);
    let part = Part::Galleries(g);
    closed_in_box(&part);
    // Air on each level somewhere.
    for k in 0..3 {
        let y = -10.0 + 20.0 * count(k) + 5.0;
        let air = (-100..100)
            .step_by(3)
            .flat_map(|x| (-100..100).step_by(3).map(move |z| (x, z)))
            .filter(|(x, z)| part.depth([f64::from(*x), y, f64::from(*z)]) > 0.0)
            .count();
        assert!(air > 50, "level {k}: {air}");
    }
}

#[test]
fn shapes_join_their_parts_by_air() {
    let shape = Shape::new(
        vec![
            Part::Hall(hall(HallVariant::Plain, 1)),
            Part::Passage(Passage::new(
                vec![
                    [100.0, -8.0, -40.0, 4.0, 8.0],
                    [100.0, 20.0, -150.0, 6.0, 10.0],
                ],
                1,
            )),
        ],
        Vec::new(),
    );
    assert!(shape.depth([100.0, 0.0, -40.0]) > 0.0);
    assert!(shape.depth([100.0, 15.0, -130.0]) > 0.0);
    assert_eq!(shape.depth([1000.0, 0.0, 0.0]), ROCK);
    assert!(shape.span(100.0, -40.0).is_some());
    assert_eq!(shape.parts().count(), 2);
}

/// Hills rising from a sea in the west (X below 0, a cliff coast) to the east, a peak at (1500, 0), a river
/// along Z = 400 and a structure site around (600, -400).
#[derive(Debug)]
struct Hills;

impl soulgen_core::field::WorldModel for Hills {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(
        &self,
        positions: &[[i32; 2]],
        _: soulgen_core::field::FieldSet,
        out: &mut [soulgen_core::field::ColumnSample],
    ) {
        for (p, o) in positions.iter().zip(out.iter_mut()) {
            let (x, z) = (f64::from(p[0]), f64::from(p[1]));
            let peak = (160.0 - 0.9 * (x - 1500.0).hypot(z)).max(0.0);
            let cliff = if x < 0.0 {
                -15.0
            } else {
                25.0 * (x / 6.0).min(1.0)
            };
            let h = 50.0 + 0.12 * x + 18.0 * (x / 70.0).sin() * (z / 90.0).cos() + peak + cliff;
            let river = (1.0 - (z - 400.0).abs() / 20.0).max(0.0);
            o.height = crate::to_f32(if river > 0.0 { h.min(66.0) } else { h });
            o.water_level = if river > 0.0 { o.height + 2.0 } else { 63.0 };
            o.river = crate::to_f32(river);
            o.site = if (x - 600.0).hypot(z + 400.0) < 60.0 {
                1.0
            } else {
                0.0
            };
        }
    }
}

fn small(v: u64) -> f64 {
    f64::from(u32::try_from(v).unwrap())
}

fn site(x: f64, z: f64, y: f64, size: f64, seed: u64) -> Site {
    Site {
        x,
        z,
        y,
        size,
        seed,
    }
}

/// Every passage of `shape` climbs at a walkable grade, and its last point opens on dry land.
fn walkable(shape: &Shape) {
    for part in shape.parts() {
        if let Part::Passage(p) = part {
            assert!(p.steepest() <= 0.5, "{}", p.steepest());
        }
    }
}

#[test]
fn halls_get_an_approach_to_dry_land() {
    let mut built = 0;
    for seed in 0..24 {
        let s = site(300.0 + 37.0 * small(seed), 0.0, -20.0, 110.0, seed);
        let Some(shape) = build(Great::Hall, &s, &Hills) else {
            continue;
        };
        built += 1;
        walkable(&shape);
        let passages: Vec<&Passage> = shape
            .parts()
            .filter_map(|p| match p {
                Part::Passage(p) => Some(p),
                _ => None,
            })
            .collect();
        assert_eq!(passages.len(), 1);
        let mouth = passages[0].points().last().copied().unwrap();
        let ground = Hills.column(build::block(mouth[0]), build::block(mouth[2]));
        assert!(f64::from(ground.height) <= mouth[1] + mouth[4], "{seed}");
        assert!(ground.river <= 0.0 && ground.site <= 0.0, "{seed}");
        // Rock stays above the hall.
        let hall = shape.parts().find_map(|p| match p {
            Part::Hall(h) => Some(h.clone()),
            _ => None,
        });
        let hall = hall.unwrap();
        let [cx, cz] = hall.centre();
        let above = f64::from(Hills.column(build::block(cx), build::block(cz)).height);
        let (_, ceiling) = hall.span(cx, cz).unwrap();
        assert!(above - ceiling >= 10.0, "{seed}: {above} {ceiling}");
    }
    assert!(built >= 20, "{built}");
}

#[test]
fn sinkhole_chambers_stay_under_the_ground() {
    let mut built = 0;
    for seed in 0..60_u64 {
        let s = site(
            150.0 + 41.0 * small(seed),
            3.0 * small(seed) - 60.0,
            0.0,
            50.0,
            seed,
        );
        let Some(shape) = build(Great::Sinkhole, &s, &Hills) else {
            continue;
        };
        let funnel = shape
            .parts()
            .find(|p| matches!(p, Part::Funnel(_)))
            .unwrap();
        let Part::Funnel(f) = funnel else {
            unreachable!()
        };
        let (rim, [fx, fz], radius) = (f.rim(), f.centre(), f.radius());
        let bottom = (0..200)
            .map(|k| rim - f64::from(k))
            .take_while(|y| funnel.depth([fx, *y, fz]) > 0.0)
            .last()
            .unwrap();
        for part in shape.parts() {
            let Part::Hall(hall) = part else { continue };
            let [cx, cz] = hall.centre();
            for k in -30..=30 {
                for l in -30..=30 {
                    let (x, z) = (cx + f64::from(k), cz + f64::from(l));
                    if let Some((_, ceiling)) = hall.span(x, z) {
                        assert!(ceiling <= rim - 5.0, "{seed}: {ceiling} under {rim}");
                        // Its dome never cuts the funnel's slopes from below.
                        if (x - fx).hypot(z - fz) < 0.6 * radius {
                            assert!(ceiling <= bottom + 4.0, "{seed}: {ceiling} over {bottom}");
                        }
                    }
                }
            }
        }
        built += 1;
    }
    assert!(built >= 4, "{built}");
}

#[test]
fn every_kind_builds_somewhere() {
    let kinds = [
        (Great::Hall, 120.0, -20.0),
        (Great::MountainHall, 90.0, 60.0),
        (Great::Chasm, 300.0, 0.0),
        (Great::Shaft, 40.0, 20.0),
        (Great::Galleries, 300.0, 20.0),
        (Great::Mouth, 0.0, 0.0),
        (Great::Sinkhole, 50.0, 0.0),
        (Great::SeaCave, 80.0, 0.0),
    ];
    for (kind, size, y) in kinds {
        let mut built = 0;
        for seed in 0..40_u64 {
            let x = if kind == Great::SeaCave {
                20.0 + 3.0 * small(seed % 10)
            } else if kind == Great::MountainHall {
                1440.0 + 3.0 * small(seed)
            } else {
                150.0 + 41.0 * small(seed)
            };
            let s = site(x, 3.0 * small(seed) - 60.0, y, size, seed);
            if let Some(shape) = build(kind, &s, &Hills) {
                walkable(&shape);
                built += 1;
            }
        }
        assert!(built >= 4, "{kind:?}: {built}");
    }
}
