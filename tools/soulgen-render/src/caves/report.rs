//! The cave census as Markdown: one column per world, the table of section 1 of
//! `docs/design/caves.md` first, then every measurement in detail.

use std::fmt::Write as _;

use super::grid::{DRESSING, Grid, Tally};
use super::measure::{Census, DEPTHS, OPENNESS, TERRAIN, Tile, ratio};
use super::spill::Spills;
use super::walk::{Routes, Tier, Walks};
use crate::world::Area;

/// What was measured on one world.
pub(crate) struct Measured<'a> {
    pub(crate) grid: &'a Grid,
    pub(crate) tally: &'a Tally,
    pub(crate) census: &'a Census,
    pub(crate) walks: &'a Walks,
    pub(crate) routes: &'a Routes,
    pub(crate) spills: &'a Spills,
}

/// One world's values, row by row, and its lists.
#[derive(Debug)]
pub(crate) struct Column {
    label: String,
    rows: Vec<Row>,
    details: String,
}

#[derive(Debug)]
struct Row {
    table: &'static str,
    label: String,
    value: String,
    /// The number compared with the Vanilla column, if any.
    num: Option<f64>,
}

/// How the census tells cave space from open sky.
pub(crate) const METHOD: &str = "Everything below each column's highest terrain block is \
     underground, except open sky under overhangs, arches and floating islands: air, water or \
     lava from which at least 2 of the 8 horizontal directions see open sky (a block above its \
     own column's ground) within 64 blocks through air, water or lava. The rest of the air, \
     water and lava there is cave space: cave air and cave water (flooded caves) are counted \
     apart; a cave's mouth stays cave space where only one direction sees out.";
const SUMMARY: &str = "Summary (the table of docs/design/caves.md, section 1)";
const ORES: &str = "Ore blocks exposed to cave air, per km²";
/// Exposed ore as a share of all of that ore, overall and per terrain class of the ore's
/// column: what the caves lay bare, whatever the terrain holds (mountains hold more rock and
/// ore than Vanilla's land at the same place, and lay more of it bare in Vanilla too).
const ORE_SHARE: &str = "Share of each ore's blocks exposed to cave air, %, overall and by the ground height of \
     its column (lowland below Y 96, hills below Y 160, mountains): compare these";
const BIOMES: &str = "Cave biomes 16+ blocks below ground: share of volume / of cave air";
const BURNING: &str = "Burning blocks within 8 blocks of lava, per km²";
const PIECES: &str = "Air in structure pieces below ground, %";
/// Tables whose numbers are compared with a column labelled `vanilla`.
const COMPARED: [&str; 6] = [SUMMARY, ORES, ORE_SHARE, BIOMES, BURNING, PIECES];
/// The cave biomes every census lists.
const CAVE_BIOMES: [(&str, &str); 5] = [
    ("minecraft:lush_caves", "lush"),
    ("minecraft:dripstone_caves", "dripstone"),
    ("minecraft:deep_dark", "deep dark"),
    ("minecraft:sulfur_caves", "sulfur"),
    ("minecraft:ice_caves", "ice"),
];
/// Dressing and cave blocks counted per million blocks below ground.
const DRESSING_BLOCKS: [&str; 24] = [
    "glow_lichen",
    "moss_block",
    "moss_carpet",
    "pointed_dripstone",
    "dripstone_block",
    "clay",
    "hanging_roots",
    "rooted_dirt",
    "cave_vines",
    "cave_vines_plant",
    "spore_blossom",
    "big_dripleaf",
    "small_dripleaf",
    "azalea",
    "sculk",
    "sculk_vein",
    "sculk_sensor",
    "sculk_shrieker",
    "amethyst_block",
    "budding_amethyst",
    "calcite",
    "smooth_basalt",
    "tuff",
    "magma_block",
];

struct Rows {
    rows: Vec<Row>,
    table: &'static str,
}

impl Rows {
    fn table(&mut self, table: &'static str) {
        self.table = table;
    }

    fn add(&mut self, label: impl Into<String>, value: impl Into<String>) {
        self.rows.push(Row {
            table: self.table,
            label: label.into(),
            value: value.into(),
            num: None,
        });
    }

    fn num(&mut self, label: impl Into<String>, value: impl Into<String>, num: f64) {
        self.add(label, value);
        if let Some(r) = self.rows.last_mut() {
            r.num = Some(num);
        }
    }
}

/// A count with thin-space thousands, as in the plan.
fn count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    out
}

#[expect(clippy::cast_precision_loss, reason = "counts stay far below 2^52")]
fn float(n: u64) -> f64 {
    n as f64
}

fn pct(part: u64, total: u64) -> f64 {
    100.0 * ratio(part, total)
}

#[expect(clippy::cast_precision_loss, reason = "counts stay far below 2^52")]
fn per_km2(n: u64, g: &Grid) -> f64 {
    n as f64 / g.km2().max(1e-9)
}

/// The `q` quantile of sorted values.
pub(crate) fn quantile<T: Copy + Default>(sorted: &[T], q: f64) -> T {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "an index into the slice"
    )]
    let i = (sorted.len().saturating_sub(1) as f64 * q) as usize;
    sorted.get(i).copied().unwrap_or_default()
}

/// Every row of one world.
#[expect(
    clippy::too_many_lines,
    reason = "one row after the other, table by table"
)]
pub(crate) fn column(label: &str, path: &str, area: Area, m: &Measured<'_>) -> Column {
    let (g, t, c) = (m.grid, m.tally, m.census);
    let mut r = Rows {
        rows: Vec::new(),
        table: SUMMARY,
    };
    let ug = c.underground;
    let air_pct = pct(c.air, ug);
    r.add(
        "area",
        format!(
            "{} × {} at {}, {} ({} columns)",
            area.width,
            area.depth,
            area.x0 + area.width.cast_signed() / 2,
            area.z0 + area.depth.cast_signed() / 2,
            count(g.columns)
        ),
    );
    r.num(
        "cave air, share of underground",
        format!("{air_pct:.1} %"),
        air_pct,
    );
    let water_pct = pct(c.water, ug);
    r.num(
        "cave water, share of underground",
        format!("{water_pct:.1} %"),
        water_pct,
    );
    r.num(
        "cave air + water, share of underground",
        format!("{:.1} %", air_pct + water_pct),
        air_pct + water_pct,
    );
    r.add(
        "open sky below the ground line (overhangs, arches; not counted), per column",
        format!("{:.1} blocks", ratio(c.open_sky, g.columns)),
    );
    let peak = pct(c.depth[4].1, c.depth[4].0);
    r.num(
        "air at 64–96 blocks below ground (the peak)",
        format!("{peak:.1} %"),
        peak,
    );
    let open: u64 = c.open.iter().sum();
    let shares: Vec<String> = c
        .open
        .iter()
        .map(|n| format!("{:.0}", pct(*n, open)))
        .collect();
    r.add(
        "openness: noodle / tunnel / wide / room / hall",
        format!("{} %", shares.join(" / ")),
    );
    let biggest = pct(c.systems.first().map_or(0, |s| s.0), c.air);
    r.num(
        "share of all cave air in the one biggest system",
        format!("{biggest:.0} %"),
        biggest,
    );
    let pockets = c.systems.iter().filter(|s| s.0 < 100).count() as u64;
    r.num(
        "isolated pockets under 100 blocks",
        count(pockets),
        float(pockets),
    );
    let halls = c.rooms.iter().filter(|b| b.size >= 20_000).count() as u64;
    r.num(
        "room cores ≥ 20 000 blocks (cheese halls)",
        count(halls),
        float(halls),
    );
    r.add(
        "largest room core, footprint",
        c.rooms.first().map_or("–".to_owned(), |b| {
            format!("{} × {}", b.footprint.0, b.footprint.1)
        }),
    );
    let lakes = c.waters.iter().filter(|b| b.size >= 1000).count() as u64;
    r.num(
        "underground water bodies ≥ 1 000 blocks",
        count(lakes),
        float(lakes),
    );
    let lava = c.lavas.iter().filter(|b| b.size >= 1000).count() as u64;
    r.num(
        "underground lava bodies ≥ 1 000 blocks",
        format!(
            "{}{}",
            count(lava),
            c.lavas
                .first()
                .map(|b| format!(" (largest at Y {}…{})", b.y.0, b.y.1))
                .unwrap_or_default()
        ),
        float(lava),
    );
    let runs40 = 100.0 * ratio(c.runs.1, g.columns);
    r.num(
        "vertical air runs of 40+ blocks per 100 columns",
        format!("{runs40:.1}"),
        runs40,
    );
    let mut tiles: Vec<f64> = c.tiles.iter().map(Tile::air_pct).collect();
    tiles.sort_unstable_by(f64::total_cmp);
    let mut rooms: Vec<f64> = c.tiles.iter().map(Tile::rooms_pct).collect();
    rooms.sort_unstable_by(f64::total_cmp);
    r.add(
        "128-block tiles: cave air p10 – median – p90",
        format!(
            "{:.1} – {:.1} – {:.1} %",
            quantile(&tiles, 0.1),
            quantile(&tiles, 0.5),
            quantile(&tiles, 0.9)
        ),
    );
    let block = |name: &str| {
        let full = format!("minecraft:{name}");
        t.block_names
            .iter()
            .position(|n| *n == full)
            .and_then(|id| t.blocks.get(&u16::try_from(id).unwrap_or(u16::MAX)))
            .copied()
            .unwrap_or(0)
    };
    let million = |n: u64| {
        let v = 1e6 * ratio(n, ug);
        if n == 0 {
            "–".to_owned()
        } else {
            format!("{v:.0}")
        }
    };
    r.add(
        "glow lichen / moss / pointed dripstone per million underground blocks",
        format!(
            "{} / {} / {}",
            million(block("glow_lichen")),
            million(block("moss_block")),
            million(block("pointed_dripstone"))
        ),
    );
    let diamonds = per_km2(c.exposed.get("diamond_ore").copied().unwrap_or(0), g);
    r.num(
        "diamond ore exposed to cave air, per km²",
        format!("{diamonds:.0}"),
        diamonds,
    );
    let biome_total: u64 = t.biomes.values().map(|v| v.0).sum();
    let biome_air: u64 = t.biomes.values().map(|v| v.1).sum();
    let biome = |name: &str| {
        t.biome_names
            .iter()
            .position(|n| n == name)
            .and_then(|id| t.biomes.get(&u16::try_from(id).unwrap_or(u16::MAX)))
            .copied()
            .unwrap_or((0, 0))
    };
    let mut cave: Vec<(f64, &str)> = CAVE_BIOMES
        .iter()
        .map(|(name, short)| (pct(biome(name).0, biome_total), *short))
        .filter(|(share, _)| *share > 0.0)
        .collect();
    cave.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let listed: Vec<String> = cave.iter().map(|(s, n)| format!("{n} {s:.1}")).collect();
    r.add(
        "cave biomes below 16 blocks (share of volume)",
        if listed.is_empty() {
            "none".to_owned()
        } else {
            format!("{} %", listed.join(", "))
        },
    );

    r.table("Cave space by depth below ground: share of the underground that is air");
    for (band, (total, air)) in DEPTHS.iter().zip(&c.depth) {
        let label = if band.1 == usize::MAX {
            format!("{}+ blocks", band.0)
        } else {
            format!("{}–{} blocks", band.0, band.1)
        };
        r.add(label, format!("{:.1} %", pct(*air, *total)));
    }
    r.table("Cave space by height: air / water / lava, share of the underground");
    for &(y, total, air, water, lava) in &c.layers {
        if total > 0 {
            r.add(
                format!("Y {y}…{}", y + 15),
                format!(
                    "{:.1} / {:.2} / {:.2} %",
                    pct(air, total),
                    pct(water, total),
                    pct(lava, total)
                ),
            );
        }
    }
    r.table("Openness of cave air (shortest open run through a block along X, Y and Z)");
    for (k, (name, runs)) in OPENNESS
        .iter()
        .zip(["≤ 2", "3–5", "6–11", "12–19", "≥ 20"])
        .enumerate()
    {
        r.add(
            format!("{name} ({runs})"),
            format!("{:.1} %", pct(c.open[k], open)),
        );
    }
    r.add(
        "cave air, total",
        format!("{} blocks ({air_pct:.2} %)", count(c.air)),
    );
    r.add("water", format!("{:.2} %", pct(c.water, ug)));
    r.add("lava", format!("{:.2} %", pct(c.lava, ug)));

    r.table("Cave systems (6-connected cave air)");
    let n = c.systems.len() as u64;
    r.add(
        "systems",
        format!("{} ({:.0} per km²)", count(n), per_km2(n, g)),
    );
    let open_sys: Vec<_> = c.systems.iter().filter(|s| s.1).collect();
    r.add(
        "open to the surface",
        format!(
            "{} holding {:.1} % of cave air",
            count(open_sys.len() as u64),
            pct(open_sys.iter().map(|s| s.0).sum(), c.air)
        ),
    );
    for (lo, hi) in [
        (1, 100),
        (100, 1_000),
        (1_000, 10_000),
        (10_000, 100_000),
        (100_000, 1_000_000),
        (1_000_000, u64::MAX),
    ] {
        let sel: Vec<_> = c.systems.iter().filter(|s| s.0 >= lo && s.0 < hi).collect();
        let label = if hi == u64::MAX {
            format!("{}+ blocks", count(lo))
        } else {
            format!("{}–{} blocks", count(lo), count(hi - 1))
        };
        r.add(
            label,
            format!(
                "{} ({:.1} % of air)",
                count(sel.len() as u64),
                pct(sel.iter().map(|s| s.0).sum(), c.air)
            ),
        );
    }

    r.table("Room cores (cave air with openness room or hall)");
    for min in [2_000, 20_000, 100_000] {
        let k = c.rooms.iter().filter(|b| b.size >= min).count() as u64;
        r.add(
            format!("≥ {} blocks", count(min)),
            format!("{} ({:.1} per km²)", count(k), per_km2(k, g)),
        );
    }
    for (i, b) in c.rooms.iter().take(3).enumerate() {
        r.add(
            format!("largest #{}", i + 1),
            format!(
                "{} blocks, {} × {}, Y {}…{}",
                count(b.size),
                b.footprint.0,
                b.footprint.1,
                b.y.0,
                b.y.1
            ),
        );
    }

    r.table("Water and lava bodies below ground");
    for (name, list) in [("water", &c.waters), ("lava", &c.lavas)] {
        for min in [100, 1_000, 10_000] {
            let k = list.iter().filter(|b| b.size >= min).count() as u64;
            r.add(
                format!("{name} bodies ≥ {} blocks", count(min)),
                format!("{} ({:.1} per km²)", count(k), per_km2(k, g)),
            );
        }
        r.add(
            format!("largest {name} body"),
            list.first().map_or("–".to_owned(), |b| {
                format!(
                    "{} blocks, Y {}…{}, at {}, {}",
                    count(b.size),
                    b.y.0,
                    b.y.1,
                    b.at[0],
                    b.at[2]
                )
            }),
        );
    }

    r.table("Drops");
    r.add(
        "vertical open runs of 20+ blocks per 100 columns",
        format!("{:.1}", 100.0 * ratio(c.runs.0, g.columns)),
    );
    r.add(
        "vertical open runs of 40+ blocks per 100 columns",
        format!("{runs40:.1}"),
    );
    r.add("longest vertical open run", format!("{} blocks", c.runs.2));
    r.add(
        "cave floor blocks beside a fall of 20+ blocks onto rock, per km²",
        format!("{:.0}", per_km2(c.drops, g)),
    );

    r.table("Regions: 128-block tiles");
    r.add("tiles", count(c.tiles.len() as u64));
    let five = |v: &[f64], digits: usize| {
        format!(
            "{:.d$} / {:.d$} / {:.d$} / {:.d$} / {:.d$} %",
            v.first().copied().unwrap_or(0.0),
            quantile(v, 0.1),
            quantile(v, 0.5),
            quantile(v, 0.9),
            v.last().copied().unwrap_or(0.0),
            d = digits
        )
    };
    r.add("cave air: min / p10 / median / p90 / max", five(&tiles, 1));
    r.add(
        "room and hall air: min / p10 / median / p90 / max",
        five(&rooms, 2),
    );
    r.add(
        "room and hall air: spread p10–p90",
        format!("{:.2} %", quantile(&rooms, 0.9) - quantile(&rooms, 0.1)),
    );

    r.table("Cave dressing and cave blocks per million blocks below ground");
    for name in DRESSING_BLOCKS {
        r.add(name, million(block(name)));
    }

    r.table(ORES);
    for (ore, n) in &c.exposed {
        let v = per_km2(*n, g);
        r.num(ore.as_str(), format!("{v:.0}"), v);
    }

    r.table(ORE_SHARE);
    for (ore, n) in &c.ores {
        let share = pct(c.exposed.get(ore).copied().unwrap_or(0), *n);
        r.num(ore.as_str(), format!("{share:.2} of {}", count(*n)), share);
        for (k, (_, terrain)) in TERRAIN.iter().enumerate() {
            if let Some(&(n, e)) = c.ores_by_terrain.get(&(ore.clone(), k)) {
                let share = pct(e, n);
                r.num(
                    format!("{ore}, {terrain}"),
                    format!("{share:.2} of {}", count(n)),
                    share,
                );
            }
        }
    }

    r.table(BURNING);
    for (label, n) in ["cave plants, moss, lichen", "wood, wool (structures)"]
        .into_iter()
        .zip(c.burning_near_lava)
    {
        let v = per_km2(n, g);
        r.num(label, format!("{v:.1}"), v);
    }

    r.table(PIECES);
    for (name, (blocks, air)) in &c.piece_air {
        let share = pct(*air, *blocks);
        r.num(
            name.trim_start_matches("minecraft:"),
            format!("{share:.1} of {}", count(*blocks)),
            share,
        );
    }

    r.table(BIOMES);
    for (name, short) in CAVE_BIOMES {
        let (v, a) = biome(name);
        let share = pct(v, biome_total);
        r.num(
            format!("{short} ({name})"),
            format!("{share:.2} / {:.2} %", pct(a, biome_air)),
            share,
        );
    }

    r.table("Structure starts in the area");
    let mut starts: Vec<_> = t.starts.iter().collect();
    starts.sort();
    for (name, n) in starts {
        r.add(name.trim_start_matches("minecraft:"), count(*n));
    }

    walk_rows(&mut r, m);
    let details = details(label, path, m);
    Column {
        label: label.to_owned(),
        rows: r.rows,
        details,
    }
}

/// The walk census, the routes and the spill scan.
#[expect(clippy::cast_precision_loss, reason = "counts stay far below 2^52")]
#[expect(
    clippy::too_many_lines,
    reason = "one row after the other, table by table"
)]
fn walk_rows(r: &mut Rows, m: &Measured<'_>) {
    let (g, c, w, routes) = (m.grid, m.census, m.walks, m.routes);
    let every = |n: u64| {
        if n == 0 {
            "never".to_owned()
        } else {
            format!("every {:.0}", w.passage / n as f64)
        }
    };
    r.table(
        "Walk census: what a caver meets (within about 16 blocks), blocks of passage per meeting",
    );
    r.add(
        "walks",
        format!(
            "{} walks, {:.1} km of passage, {:.0} % ended within 50 blocks",
            w.count,
            w.passage / 1000.0,
            100.0 * w.short as f64 / w.count.max(1) as f64
        ),
    );
    for tier in Tier::ALL {
        let n = w.tiers.get(&tier).copied().unwrap_or(0);
        r.add(
            format!("{} (target {})", tier.name(), tier.target()),
            format!(
                "{}{} ({:.2} per 100)",
                every(n),
                if n == 0 { "" } else { " blocks" },
                100.0 * n as f64 / w.passage.max(1.0)
            ),
        );
    }
    let mut kinds: Vec<_> = w.kinds.iter().collect();
    kinds.sort_by(|a, b| a.0.cmp(b.0));
    for ((tier, kind), n) in kinds {
        r.add(format!("{}: {kind}", tier.name()), every(*n));
    }
    r.add(
        "passage beside an unprotected drop of 20+ blocks",
        every(w.drops),
    );
    r.table("Sights in the area, per km²");
    for tier in Tier::ALL {
        let n = c.features.iter().filter(|f| f.tier == tier).count() as u64;
        r.add(tier.plural(), format!("{:.1}", per_km2(n, g)));
    }
    let mut kinds: Vec<(Tier, &str)> = c.features.iter().map(|f| (f.tier, f.kind)).collect();
    kinds.sort_unstable();
    kinds.dedup();
    for (tier, kind) in kinds {
        let n = c
            .features
            .iter()
            .filter(|f| f.tier == tier && f.kind == kind)
            .count() as u64;
        r.add(
            format!("{}: {kind}", tier.name()),
            format!("{:.1}", per_km2(n, g)),
        );
    }

    r.table("Walkable routes from the surface (steps up or down 1 block, swimming)");
    r.add(
        "cave floor reached",
        format!(
            "{:.1} % of {}",
            pct(routes.reached, routes.floors),
            count(routes.floors)
        ),
    );
    for tier in [Tier::Notable, Tier::Highlight, Tier::Legendary] {
        let mut lengths: Vec<u32> = Vec::new();
        let mut all = 0;
        for (f, to) in c.features.iter().zip(&routes.to) {
            if f.tier == tier {
                all += 1;
                lengths.extend(to);
            }
        }
        lengths.sort_unstable();
        let near = lengths.iter().filter(|l| **l <= 200).count();
        r.add(
            format!("{} reached", tier.plural()),
            if all == 0 {
                "none in the area".to_owned()
            } else {
                format!(
                    "{} of {all}, median route {} steps, {near} within 200",
                    lengths.len(),
                    quantile(&lengths, 0.5)
                )
            },
        );
    }
    r.add(
        "entrances leading 16+ blocks down",
        format!("{:.0} columns per km²", per_km2(routes.entrances, g)),
    );
    let mut land = routes.land.clone();
    land.sort_unstable();
    let show = |v: u32| {
        if v == u32::MAX {
            "none".to_owned()
        } else {
            v.to_string()
        }
    };
    r.add(
        "land to the nearest entrance: median / p90 blocks",
        format!(
            "{} / {}",
            show(quantile(&land, 0.5)),
            show(quantile(&land, 0.9))
        ),
    );
    for within in [150, 300] {
        let k = land.iter().filter(|d| **d <= within).count() as u64;
        r.add(
            format!("land within {within} blocks of an entrance"),
            format!("{:.0} %", pct(k, land.len() as u64)),
        );
    }

    let s = m.spills;
    r.table("Spill scan: water next to air beside or below it (cover blocks do not count as air)");
    r.add(
        "spilling water blocks below ground, per km²",
        format!("{:.1}", per_km2(s.under, g)),
    );
    r.add(
        "spilling water blocks at the surface, per km²",
        format!("{:.1}", per_km2(s.surface, g)),
    );
    for (name, below) in [("below ground", true), ("at the surface", false)] {
        let sites: Vec<_> = s.sites.iter().filter(|x| x.below_ground == below).collect();
        let single = sites.iter().filter(|x| x.size == 1).count() as u64;
        r.add(
            format!("sites {name} (single blocks: Vanilla springs)"),
            format!("{} ({} single)", count(sites.len() as u64), count(single)),
        );
    }
    r.add(
        "largest site",
        s.sites.first().map_or("–".to_owned(), |x| {
            format!("{} blocks at {} {} {}", x.size, x.at[0], x.at[1], x.at[2])
        }),
    );
}

/// The lists of one world.
fn details(label: &str, path: &str, m: &Measured<'_>) -> String {
    let (c, routes) = (m.census, m.routes);
    let mut s = format!("\n## {label}\n\nWorld `{path}`.\n\nLargest room cores:\n\n");
    for b in c.rooms.iter().take(8) {
        let _ = writeln!(
            s,
            "- {} blocks, {} × {}, Y {}…{}, at {} {} {}",
            count(b.size),
            b.footprint.0,
            b.footprint.1,
            b.y.0,
            b.y.1,
            b.at[0],
            b.at[1],
            b.at[2]
        );
    }
    s.push_str("\nHighlights and legendary sights without a walkable route from the surface:\n\n");
    let mut none = true;
    for (f, to) in c.features.iter().zip(&routes.to) {
        if f.tier >= Tier::Highlight && to.is_none() {
            none = false;
            let _ = writeln!(
                s,
                "- {} ({}) at {} {} {}",
                f.kind,
                count(f.size),
                f.at[0],
                f.at[1],
                f.at[2]
            );
        }
    }
    if none {
        s.push_str("- none\n");
    }
    s.push_str("\nLargest spill sites:\n\n");
    for x in m.spills.sites.iter().take(12) {
        let _ = writeln!(
            s,
            "- {} blocks {} at {} {} {}",
            x.size,
            if x.below_ground {
                "below ground"
            } else {
                "at the surface"
            },
            x.at[0],
            x.at[1],
            x.at[2]
        );
    }
    if m.spills.sites.is_empty() {
        s.push_str("- none\n");
    }
    let groups: Vec<_> = DRESSING.to_vec();
    let _ = writeln!(
        s,
        "\nDressing groups counted for sights: {}.",
        groups.join(", ")
    );
    s
}

/// The whole report.
pub(crate) fn render(columns: &[Column]) -> String {
    let mut tables: Vec<&'static str> = Vec::new();
    for col in columns {
        for row in &col.rows {
            if !tables.contains(&row.table) {
                tables.push(row.table);
            }
        }
    }
    let reference = columns
        .iter()
        .position(|c| c.label.to_ascii_lowercase().contains("vanilla"));
    let mut out = String::from(
        "# Cave census\n\n{METHOD} Openness: the shortest open run through a \
         block along X, Y and Z. Systems and bodies: 6-connected. A walker follows cave floors \
         (steps up 1, down 3, swimming) with a jittered heading; it meets what lies within about \
         16 blocks in sight. Routes: two-way walkable (steps of 1 block, swimming) from the \
         surface.\n\nSights are found by shape: water or lava by its open surface (a \
         lake 400+ blocks under room-sized air, an underground sea 10 000+, a pool or pond 64+ \
         under air 6+ wide, a puddle or lava pool 4+); a great hall is a core of hall air (open \
         20+ along X, Y and Z) 60+ across both ways and 25+ high, a vast cavern 1 000 000+ \
         blocks 150+ across; shafts are vertical runs of 30+ less than 12 across, a chasm a \
         rift of 300+ columns with runs of 40+ over 64+ blocks, an abyss a run of 150+; \
         dressed pockets are 8-block cubes with 8+ dressing blocks of one group (32+ cubes or \
         crystals: notable).\n",
    )
    .replace("{METHOD}", METHOD);
    for table in tables {
        let _ = write!(out, "\n### {table}\n\n| |");
        for col in columns {
            let _ = write!(out, " {} |", col.label);
        }
        out.push_str("\n|---|");
        out.push_str(&"---:|".repeat(columns.len()));
        out.push('\n');
        let mut labels: Vec<&str> = Vec::new();
        for col in columns {
            for row in col.rows.iter().filter(|r| r.table == table) {
                if !labels.contains(&row.label.as_str()) {
                    labels.push(&row.label);
                }
            }
        }
        for label in labels {
            let _ = write!(out, "| {label} |");
            let find = |col| find_row(col, table, label);
            let base = reference
                .and_then(|i| find(&columns[i]))
                .and_then(|r| r.num)
                .filter(|_| COMPARED.contains(&table));
            for (i, col) in columns.iter().enumerate() {
                let row = find(col);
                let value = row.map_or("–", |r| r.value.as_str());
                let versus = match (row.and_then(|r| r.num), base) {
                    (Some(v), Some(b)) if Some(i) != reference && b > 0.0 => {
                        format!(" ({:.2}×)", v / b)
                    }
                    _ => String::new(),
                };
                let _ = write!(out, " {value}{versus} |");
            }
            out.push('\n');
        }
    }
    for col in columns {
        out.push_str(&col.details);
    }
    out
}

fn find_row<'c>(col: &'c Column, table: &str, label: &str) -> Option<&'c Row> {
    col.rows
        .iter()
        .find(|r| r.table == table && r.label == label)
}

/// The summary table of a rendered report.
pub(crate) fn summary(report: &str) -> String {
    let start = report.find("### Summary").unwrap_or(0);
    let end = report[start + 1..]
        .find("\n### ")
        .map_or(report.len(), |e| start + 1 + e);
    format!("{}\n", report[start..end].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_quantiles() {
        assert_eq!(count(4084), "4\u{202f}084");
        assert_eq!(count(57), "57");
        assert_eq!(count(1_000_000), "1\u{202f}000\u{202f}000");
        assert!((quantile(&[1.0_f64, 2.0, 3.0, 4.0, 5.0], 0.5) - 3.0).abs() < 1e-9);
        assert_eq!(quantile::<u32>(&[], 0.5), 0);
    }
}
