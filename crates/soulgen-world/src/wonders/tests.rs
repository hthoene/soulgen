use std::collections::BTreeSet;

use super::*;

/// Blocks of each landform's stripe in [`Stub`].
const STRIPE: i32 = 2048;
/// The building ground of a structure in [`Stub`]: `x0, z0, x1, z1`.
const SITE: [i32; 4] = [0, 0, 1999, 1999];

/// A dry, flat world model with stripes of plains, hills and mountains along X, a temperate
/// rugged climate (every land kind fits somewhere) and one large structure site.
#[derive(Debug)]
struct Stub;

impl WorldModel for Stub {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, index: u16) -> Option<&str> {
        ["plains", "hills", "mountains"]
            .get(usize::from(index))
            .copied()
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for ([x, z], o) in positions.iter().zip(out.iter_mut()) {
            let [x0, z0, x1, z1] = SITE;
            *o = ColumnSample {
                height: 80.0,
                landform: u16::try_from(x.div_euclid(STRIPE).rem_euclid(3)).unwrap(),
                site: if (x0..=x1).contains(x) && (z0..=z1).contains(z) {
                    1.0
                } else {
                    0.0
                },
                climate: soulgen_core::field::ClimateSample {
                    temperature: 0.0,
                    humidity: 0.4,
                    erosion: -0.5,
                    ..Default::default()
                },
                ..ColumnSample::default()
            };
        }
    }
}

/// The default configuration with every kind on.
fn all_on() -> WondersConfig {
    let mut config = WondersConfig::default();
    for entry in kinds::REGISTRY {
        let options = (entry.options)(&config);
        let on = KindOptions {
            enabled: true,
            ..*options
        };
        set(&mut config, entry.kind.name(), on);
    }
    config
}

/// Sets the options of kind `name`.
fn set(config: &mut WondersConfig, name: &str, options: KindOptions) {
    let slot = match name {
        "floating_islands" => &mut config.floating_islands,
        "giant_arches" => &mut config.giant_arches,
        "sea_stacks" => &mut config.sea_stacks,
        "volcanoes" => &mut config.volcanoes,
        "cenotes" => &mut config.cenotes,
        "sea_karst" => &mut config.sea_karst,
        "giant_trees" => &mut config.giant_trees,
        "mushroom_forests" => &mut config.mushroom_forests,
        "hoodoo_valleys" => &mut config.hoodoo_valleys,
        "crystal_fields" => &mut config.crystal_fields,
        "glowing_lakes" => &mut config.glowing_lakes,
        "hot_springs" => &mut config.hot_springs,
        "world_tree" => &mut config.world_tree,
        "floating_archipelago" => &mut config.floating_archipelago,
        "caldera_lake" => &mut config.caldera_lake,
        "great_canyon" => &mut config.great_canyon,
        "sinter_terraces" => &mut config.sinter_terraces,
        "dripstone_grottos" => &mut config.dripstone_grottos,
        other => panic!("unknown kind {other}"),
    };
    *slot = options;
}

fn wonders(config: &WondersConfig, fantasy: &FantasyConfig) -> Wonders {
    Wonders::new(config, fantasy, WorldSeed::new(9), Arc::new(Stub))
}

fn around(wonders: &Wonders, area: [i32; 4]) -> Vec<Wonder> {
    let mut out = Vec::new();
    wonders.around(area, &mut out);
    out
}

const AREA: [i32; 4] = [-12_288, -12_288, 12_287, 12_287];

#[test]
fn defaults_are_valid_and_stand_the_built_kinds() {
    let config = WondersConfig::default();
    let mut problems = Problems::new();
    config.rules(&mut problems);
    assert!(problems.into_result().is_ok());
    assert_eq!(config.highlight.cell_blocks, 1024);
    assert_eq!(config.legendary.cell_blocks, 6144);
    // Kinds stay off until their shapes are built.
    let built = [
        "floating_islands",
        "giant_arches",
        "sea_stacks",
        "volcanoes",
        "cenotes",
        "sea_karst",
        "floating_archipelago",
        "giant_trees",
        "mushroom_forests",
        "world_tree",
        "crystal_fields",
        "glowing_lakes",
        "dripstone_grottos",
        "hot_springs",
        "sinter_terraces",
    ];
    let defaults = wonders(&config, &FantasyConfig::default());
    for (kind, options) in config.kinds() {
        let stands = defaults.stands(Wonders::kind_index(kind.name()).unwrap());
        assert_eq!(built.contains(&kind.name()), stands, "{}", kind.name());
        assert_eq!(options.enabled, stands, "{}", kind.name());
    }
    let mut problems = Problems::new();
    all_on().rules(&mut problems);
    assert!(problems.into_result().is_ok());
}

#[test]
fn options_are_validated_with_their_paths() {
    let mut config = WondersConfig::default();
    config.highlight.cluster_reach_blocks = 1024;
    config.volcanoes.min_size = 300;
    config.volcanoes.max_size = 200;
    config.cenotes.max_size = 500;
    let mut problems = Problems::new();
    config.rules(&mut problems);
    assert_eq!(
        problems.into_result().unwrap_err().0,
        [
            "wonders.highlight.cluster_reach_blocks: must be below cell_blocks",
            "wonders.volcanoes: min_size 300 is above max_size 200",
            "wonders.cenotes: sizes must lie in 16..=80 blocks for cenotes",
        ]
    );
}

#[test]
fn same_seed_same_wonders_in_any_order() {
    let fantasy = FantasyConfig::default();
    let config = all_on();
    let whole = around(&wonders(&config, &fantasy), AREA);
    assert!(whole.len() > 100, "{}", whole.len());
    // Tiles asked in reverse order of a fresh instance find the same wonders.
    let tiled = wonders(&config, &fantasy);
    let mut pieces = BTreeSet::new();
    let step = 3000;
    let mut z = AREA[1];
    let mut tiles = Vec::new();
    while z <= AREA[3] {
        let mut x = AREA[0];
        while x <= AREA[2] {
            tiles.push([
                x,
                z,
                (x + step - 1).min(AREA[2]),
                (z + step - 1).min(AREA[3]),
            ]);
            x += step;
        }
        z += step;
    }
    for tile in tiles.into_iter().rev() {
        for w in around(&tiled, tile) {
            pieces.insert((w.x, w.z, w.kind, w.size, w.radius, w.seed));
        }
    }
    let whole: BTreeSet<_> = whole
        .iter()
        .map(|w| (w.x, w.z, w.kind, w.size, w.radius, w.seed))
        .collect();
    assert_eq!(pieces, whole);
}

/// Kinds and sizes are random per candidate, and no two neighbouring cells hold the same kind.
#[test]
fn kinds_vary_and_neighbours_differ() {
    let w = Siting::new(&all_on(), &FantasyConfig::default(), WorldSeed::new(9));
    let tier = &w.tiers[0];
    let mut kinds = BTreeSet::new();
    let mut sizes = BTreeSet::new();
    for cz in -12..12 {
        for cx in -12..12 {
            let here: Vec<u16> = w
                .cell(&Stub, tier, cx, cz)
                .iter()
                .flatten()
                .map(|w| w.kind)
                .collect();
            let unique: BTreeSet<_> = here.iter().collect();
            assert_eq!(unique.len(), here.len());
            for (dx, dz) in NEIGHBOURS {
                for other in w.cell(&Stub, tier, cx + dx, cz + dz).iter().flatten() {
                    assert!(!here.contains(&other.kind), "{cx} {cz}");
                }
            }
            for wonder in w.cell(&Stub, tier, cx, cz).iter().flatten() {
                kinds.insert(wonder.kind);
                sizes.insert((wonder.kind, wonder.size));
            }
        }
    }
    assert!(kinds.len() >= 6, "{kinds:?}");
    assert!(sizes.len() > kinds.len() * 3);
}

#[test]
fn footprints_keep_clear_of_structures_and_dry_land_only() {
    let w = wonders(&all_on(), &FantasyConfig::default());
    let found = around(&w, AREA);
    let [x0, z0, x1, z1] = SITE;
    let clearance = WondersConfig::default().structure_clearance_blocks - SITE_SPACING;
    for wonder in &found {
        let kind = w.kind(wonder.kind).unwrap();
        // The stub has no sea and no lakes.
        assert_eq!(kind.ground(), WonderGround::Land, "{}", kind.name());
        assert!(
            !wonder.reaches([
                x0 - clearance,
                z0 - clearance,
                x1 + clearance,
                z1 + clearance
            ]),
            "{wonder:?}"
        );
    }
}

#[test]
fn calm_without_fantasy_keeps_natural_kinds() {
    let off = FantasyConfig {
        enabled: false,
        ..FantasyConfig::default()
    };
    let w = wonders(&all_on(), &off);
    let found = around(&w, AREA);
    assert_ne!(found.len(), 0);
    assert!(found.iter().all(|f| !w.kind(f.kind).unwrap().fantasy()));
    // Twice the intensity stands more fantasy wonders.
    let count = |intensity: f64| {
        let w = wonders(
            &all_on(),
            &FantasyConfig {
                enabled: true,
                intensity,
            },
        );
        around(&w, AREA)
            .iter()
            .filter(|f| w.kind(f.kind).unwrap().fantasy())
            .count()
    };
    assert!(count(2.0) > count(0.5));
}

#[test]
fn clearings_and_spawn_keep_off_footprints() {
    let w = wonders(&all_on(), &FantasyConfig::default());
    let found = around(&w, AREA);
    let first = found[0];
    let area = [first.x - 8, first.z - 8, first.x + 8, first.z + 8];
    let mut discs = [Disc::default(); 8];
    let n = w.discs(area, &mut discs);
    assert!(discs[..n].iter().any(|d| d.x == first.x && d.z == first.z));
    assert_eq!(w.spawn(first.x, first.z), None);
    assert_eq!(w.spawn(first.x + first.radius + 299, first.z), None);
    // Far from every wonder the spawn is allowed, preferring one with a wonder in view.
    let free = (0..400)
        .map(|i| (i * 97 - 20_000, i * 61 - 12_000))
        .find_map(|(x, z)| w.spawn(x, z).map(|p| (x, z, p)));
    assert!(free.is_some());
    assert!(
        (0..2000)
            .map(|i| (i * 13 - 12_000, i * 11 - 11_000))
            .any(|(x, z)| w.spawn(x, z) == Some(0.0))
    );
}

/// A dry, flat, temperate plain with a structure's building ground of 48 blocks every 256
/// blocks: villages and outposts all over, as on real plains.
#[derive(Debug)]
struct Villages;

impl WorldModel for Villages {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, index: u16) -> Option<&str> {
        (index == 0).then_some("plains")
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for ([x, z], o) in positions.iter().zip(out.iter_mut()) {
            let site = x.rem_euclid(256) < 48 && z.rem_euclid(256) < 48;
            *o = ColumnSample {
                height: 80.0,
                site: if site { 1.0 } else { 0.0 },
                climate: soulgen_core::field::ClimateSample {
                    temperature: 0.0,
                    humidity: 0.4,
                    ..Default::default()
                },
                ..ColumnSample::default()
            };
        }
    }
}

#[test]
fn the_floating_archipelago_stands_between_villages() {
    let wonders = Wonders::new(
        &WondersConfig::default(),
        &FantasyConfig::default(),
        WorldSeed::new(9),
        Arc::new(Villages),
    );
    let archipelago = Wonders::kind_index("floating_archipelago").unwrap();
    let tree = Wonders::kind_index("world_tree").unwrap();
    let legendary = around(&wonders, [-40_960, -40_960, 40_959, 40_959]);
    let count = |kind: u16| legendary.iter().filter(|w| w.kind == kind).count();
    // Its footprint always reaches a village; only its core keeps the clearance.
    assert!(
        count(archipelago) >= 5,
        "{} archipelagos",
        count(archipelago)
    );
    assert!(count(tree) >= 5, "{} world trees", count(tree));
    for w in legendary.iter().filter(|w| w.kind == archipelago) {
        assert!(w.radius > 150, "{w:?}");
        // Blocks to the nearest building ground, within the spacing of the search for them.
        let off = |v: i32| {
            let v = v.rem_euclid(256);
            if v < 48 { 0 } else { (v - 47).min(256 - v) }
        };
        let away = f64::from(off(w.x)).hypot(f64::from(off(w.z)));
        let core = wonders.kind(archipelago).unwrap().site_radius(w.size);
        assert!(away >= f64::from(core + 40 - SITE_SPACING), "{w:?}");
    }
}
