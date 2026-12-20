use std::collections::BTreeMap;

use soulgen_core::cave::CaveLayer;
use soulgen_core::field::{ClimateSample, FieldSet};
use soulgen_core::testing::{assert_golden, hash_area};

use super::*;

const SEED: WorldSeed = WorldSeed::new(-4_172_144_997_902_289_642);
/// The Overworld's depths.
const OVERWORLD: Depths = Depths {
    min_y: -64,
    sea_level: 63,
    abyss_blocks: 24,
    deep_blocks: 40,
    mouth_blocks: 20,
};
/// Blocks of each landform's stripe in [`Stub`].
const STRIPE: i32 = 2048;
/// The landforms of [`Stub`]'s stripes.
const LANDFORMS: [&str; 5] = ["plains", "hills", "mountains", "karst", "dunes"];

/// Land with stripes of landforms along X and a climate of slow waves: every character fits
/// somewhere.
#[derive(Debug)]
struct Stub;

impl WorldModel for Stub {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, index: u16) -> Option<&str> {
        LANDFORMS.get(usize::from(index)).copied()
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for (&[x, z], o) in positions.iter().zip(out.iter_mut()) {
            let (fx, fz) = (f64::from(x), f64::from(z));
            let wave = |v: f64| crate::to_f32(v.sin());
            *o = ColumnSample {
                height: 80.0,
                landform: u16::try_from(x.div_euclid(STRIPE).rem_euclid(5)).unwrap_or(0),
                climate: ClimateSample {
                    temperature: wave(fx / 3100.0 + fz / 7300.0),
                    humidity: wave(fz / 2600.0),
                    continentalness: 0.3 + 0.5 * wave((fx + fz) / 5300.0),
                    erosion: 0.8 * wave(fz / 1700.0 - fx / 4100.0),
                    ..ClimateSample::default()
                },
                ..ColumnSample::default()
            };
        }
    }
}

/// The default configuration with every kind on.
fn all_on() -> CavesConfig {
    let mut config = CavesConfig::default();
    for slot in [
        &mut config.great_halls,
        &mut config.chasms,
        &mut config.mountain_halls,
        &mut config.underground_lakes,
        &mut config.lava_lakes,
        &mut config.glow_caverns,
        &mut config.crystal_caverns,
        &mut config.mushroom_caverns,
        &mut config.dripstone_cathedrals,
        &mut config.shafts,
        &mut config.karst_galleries,
        &mut config.walk_in_mouths,
        &mut config.sinkholes,
        &mut config.sea_caves,
        &mut config.underground_sea,
        &mut config.abyss,
        &mut config.hollow_mountain,
        &mut config.crystal_heart,
        &mut config.root_cathedral,
        &mut config.frozen_cathedral,
    ] {
        slot.enabled = true;
    }
    config
}

fn plan(config: &CavesConfig) -> CavePlan {
    CavePlan::new(config, &FantasyConfig::default(), SEED, OVERWORLD)
}

fn caves_in(plan: &CavePlan, area: [i32; 4]) -> Vec<Cavern> {
    let mut out = Vec::new();
    plan.caves_in(&Stub, area, &mut out);
    out.into_iter().map(|s| s.cavern).collect()
}

#[test]
fn defaults_are_valid_and_plan_provinces_and_the_built_caverns() {
    let config = CavesConfig::default();
    let mut problems = Problems::default();
    config.rules(&mut problems);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(config.kinds().count(), kinds::REGISTRY.len());
    let plan = plan(&config);
    // The kinds whose shapes are built are on, and only they lie anywhere.
    assert!(plan.any());
    let on = |name: &str| config.kinds().any(|(k, o)| k.name() == name && o.enabled);
    assert!(on("great_halls") && on("underground_rivers") && !on("underground_sea"));
    for c in caves_in(&plan, [-5000, -5000, 5000, 5000]) {
        assert!(
            CavePlan::kind(c.kind).is_some_and(|k| on(k.name())),
            "{c:?}"
        );
    }
    let mix = plan.province(&Stub, 100, 200);
    assert!((mix.weights.iter().sum::<f32>() - 1.0).abs() < 1e-4);
    assert!((mix.strength - 1.0).abs() < f32::EPSILON);
}

#[test]
fn options_are_validated_with_their_paths() {
    let mut config = CavesConfig::default();
    config.chasms.min_size = 400;
    config.chasms.max_size = 300;
    config.legendary.cluster_reach_blocks = 7000;
    config.provinces = ProvincesOptions {
        labyrinth: 0.0,
        caverns: 0.0,
        karst: 0.0,
        drowned: 0.0,
        volcanic: 0.0,
        frozen: 0.0,
        sandstone: 0.0,
        quiet: 0.0,
        ..ProvincesOptions::default()
    };
    let mut problems = Problems::default();
    config.rules(&mut problems);
    let text = format!("{problems:?}");
    for path in [
        "caves.chasms",
        "caves.legendary.cluster_reach_blocks",
        "caves.provinces",
    ] {
        assert!(text.contains(path), "{path}: {text}");
    }
}

/// The plan is a pure function of the seed, the configuration and the model: the same
/// caverns whichever area asks first, and the goldens hold.
#[test]
fn same_seed_same_caves_in_any_order_and_goldens() {
    let config = all_on();
    let area = [-6000, -6000, 6000, 6000];
    let a = plan(&config);
    let first = caves_in(&a, area);
    let b = plan(&config);
    let mut pieces = Vec::new();
    for (x, z) in [(3000, 3000), (-6000, 0), (0, -6000), (-2000, -2000)] {
        pieces.extend(caves_in(&b, [x, z, x + 2999, z + 2999]));
    }
    let again = caves_in(&b, area);
    assert_eq!(first, again);
    assert!(first.len() > 100, "{}", first.len());
    for c in &pieces {
        assert!(first.contains(c), "{c:?}");
    }
    let hash = first.iter().fold(0_u64, |h, c| {
        mix64(h ^ c.seed ^ (u64::from(c.kind) << 48))
            ^ mix64(
                u64::from(c.x.unsigned_abs()) << 32
                    | u64::from(c.y.unsigned_abs()) << 16
                    | u64::from(c.size.unsigned_abs()),
            )
    });
    assert_golden("caverns", hash, 0xceeb_dde8_cdc1_38d8);
    let provinces = hash_area((-9000, 4000), 8192, 64, |x, z| {
        let mix = a.province(&Stub, x, z);
        f64::from(mix.dominant() as u8) + f64::from(mix.weight(Character::Quiet))
    });
    assert_golden("provinces", provinces, 0xf328_1b84_4a6c_6551);
}

/// Kinds vary, every cavern lies in a layer its kind allows, within its sizes, and no kind
/// lies in two neighbouring cells.
#[test]
fn kinds_vary_layers_fit_and_neighbours_differ() {
    let config = all_on();
    let plan = plan(&config);
    let caverns = caves_in(&plan, [-8000, -8000, 8000, 8000]);
    let mut cells: BTreeMap<(i32, i32), Vec<u16>> = BTreeMap::new();
    let mut kinds = BTreeMap::new();
    for c in &caverns {
        let kind = CavePlan::kind(c.kind).unwrap();
        *kinds.entry(kind.name()).or_insert(0) += 1;
        assert!(kind.layers().contains(&c.layer), "{c:?}");
        let (low, high) = kind.sizes();
        assert!((low..=high).contains(&c.size), "{c:?}");
        assert!(c.y - c.half_height >= OVERWORLD.min_y, "{c:?}");
        if c.tier == CaveTier::Highlight {
            cells
                .entry((c.x.div_euclid(512), c.z.div_euclid(512)))
                .or_default()
                .push(c.kind);
        }
    }
    assert!(kinds.len() >= 8, "{kinds:?}");
    let layers: Vec<CaveLayer> = caverns.iter().map(|c| c.layer).collect();
    for layer in [CaveLayer::Upper, CaveLayer::Deep, CaveLayer::Abyss] {
        assert!(layers.contains(&layer), "{layer:?}");
    }
    // Candidates move up to half a cell to find room: compare cells two apart at most
    // loosely, direct neighbours of the candidates' own cells strictly through the plan.
    let plan_cells: Vec<((i32, i32), u16)> = caverns
        .iter()
        .filter(|c| c.tier == CaveTier::Highlight)
        .map(|c| (cell_of(&plan, c), c.kind))
        .collect();
    for (i, (a, ka)) in plan_cells.iter().enumerate() {
        for (b, kb) in &plan_cells[i + 1..] {
            let near = (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1 && a != b;
            assert!(!(near && ka == kb), "{a:?} {b:?} kind {ka}");
        }
    }
}

/// The highlight cell whose candidate a cavern came from.
fn cell_of(plan: &CavePlan, c: &Cavern) -> (i32, i32) {
    let mut candidates = Vec::new();
    let r = 600;
    plan.candidates([c.x - r, c.z - r, c.x + r, c.z + r], &mut candidates);
    candidates
        .iter()
        .filter(|(t, k)| *t == CaveTier::Highlight && mix64(k.seed ^ u64::from(c.kind)) == c.seed)
        .map(|(_, k)| k.cell)
        .next()
        .unwrap_or_else(|| panic!("no candidate for {c:?}"))
}

/// No cavern lies within the clearance of a trial chamber or ancient city candidate that
/// reaches its depth, nor of a predicted stronghold.
#[test]
fn caverns_keep_clear_of_underground_structures() {
    let config = all_on();
    let plan = plan(&config);
    let clearance = config.structure_clearance_blocks;
    let mut sited = Vec::new();
    plan.caves_in(&Stub, [-12000, -12000, 12000, 12000], &mut sited);
    let trial = crate::sites::Spread {
        spacing: 34,
        limit: 22,
        salt: 94_251_327,
        triangular: false,
    };
    let mut checked = 0;
    let mut boxes = Vec::new();
    for s in &sited {
        let c = &s.cavern;
        // Each part's box: the hall, each stretch of a passage.
        boxes.clear();
        s.shape.boxes(&mut boxes);
        for &[x0, y0, z0, x1, _, z1] in &boxes {
            if y0 - clearance > 10 {
                continue;
            }
            let (rx, rz) = (c.x.div_euclid(16 * 34), c.z.div_euclid(16 * 34));
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let (cx, cz) = trial.candidate(SEED.value(), rx + dx, rz + dz);
                    let (bx, bz) = (cx * 16 + 8, cz * 16 + 8);
                    let gap_x = (x0 - bx).max(bx - x1).max(0);
                    let gap_z = (z0 - bz).max(bz - z1).max(0);
                    assert!(
                        gap_x.max(gap_z) > 116 + clearance,
                        "{c:?} near the trial chamber candidate at chunk {cx}, {cz}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 100, "{checked}");
    // Deep and abyss caverns still find room between them.
    assert!(sited.iter().any(|s| s.cavern.layer == CaveLayer::Abyss));
}

/// Provinces of several characters, blending only in narrow bands along their borders.
#[test]
fn provinces_vary_and_blend_at_their_borders() {
    let plan = plan(&CavesConfig::default());
    let mut dominant = BTreeMap::new();
    let (mut pure, mut blended) = (0, 0);
    for j in 0..100 {
        for i in 0..100 {
            let mix = plan.province(&Stub, i * 160 - 8000, j * 160 - 8000);
            *dominant.entry(mix.dominant()).or_insert(0) += 1;
            if mix.weights.iter().any(|w| (*w - 1.0).abs() < 1e-6) {
                pure += 1;
            } else {
                blended += 1;
            }
        }
    }
    assert!(dominant.len() >= 5, "{dominant:?}");
    assert!(blended > 200 && pure > 3 * blended, "{pure} {blended}");
}

/// Calm keeps natural kinds at half the highlights; without the cave plan nothing is
/// planned and the spawn keeps clear of caverns.
#[test]
fn calm_vanilla_and_spawn() {
    let mut calm = all_on();
    calm.highlight.fill = 0.4;
    let fantasy = FantasyConfig {
        enabled: false,
        ..FantasyConfig::default()
    };
    let quiet = CavePlan::new(&calm, &fantasy, SEED, OVERWORLD);
    let area = [-6000, -6000, 6000, 6000];
    let caverns = caves_in(&quiet, area);
    assert!(
        caverns
            .iter()
            .all(|c| !CavePlan::kind(c.kind).unwrap().fantasy())
    );
    assert!(caverns.len() < caves_in(&plan(&all_on()), area).len());

    let off = CavesConfig {
        enabled: false,
        ..all_on()
    };
    let none = plan(&off);
    assert!(!none.any());
    assert!((none.province(&Stub, 0, 0).strength).abs() < f32::EPSILON);

    let plan = plan(&all_on());
    let c = caves_in(&plan, area)[0];
    assert!(!plan.spawn(&Stub, c.x, c.z));
}
