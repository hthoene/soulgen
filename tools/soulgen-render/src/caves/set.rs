//! `soulgen-render caves --set representative`: the cave volume of a fixed set of areas that
//! tuning can trust. Each world is censused on every area of the set; each 128-block tile
//! belongs to the cave province at its centre (SoulGen's world model of `--level-seed` and
//! `--config`/`--preset`), and the tiles of all areas pool per province. The world's mean
//! weighs each province by its share of the land, so a set with two areas of a rare province
//! does not count it twice; every number of a world compares with the world labelled
//! `vanilla` on the same tiles.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use soulgen_core::cave::Character;
use soulgen_core::field::{Field, FieldMaps, FieldSet};
use soulgen_core::role::Bounds;

use super::Spec;
use super::measure::{TILE, Tile};
use super::walls::{EVEN_SIZES, SIZES, Wall};
use crate::args::Args;
use crate::world::{Area, World};

type Error = Box<dyn std::error::Error>;

/// Edge of each area of a set.
const SIZE: u32 = 512;
/// The representative set (`data/representative-areas.txt`): name and centre of each area.
const REPRESENTATIVE: &str = include_str!("../../data/representative-areas.txt");
/// The square the land share of each province is sampled in: centre, edge and step in
/// blocks (32 km around the set).
const SHARES: ((i32, i32), i32, i32) = ((4096, 0), 32_768, 256);
/// The level seed of the set's worlds.
pub(crate) const LEVEL_SEED: &str = "soulgen";

/// The tiles of one world, by area.
struct Measured {
    label: String,
    tiles: Vec<(usize, Tile)>,
    walls: Vec<(usize, Wall)>,
}

/// The `caves --set` command: writes DIR/caves-set.md and prints it.
pub(crate) fn run(
    args: &Args,
    threads: usize,
    specs: &[Spec],
    dir: &std::path::Path,
) -> Result<String, Error> {
    let set = args.set.as_deref().unwrap_or_default();
    let own = match set {
        "representative" => REPRESENTATIVE.to_owned(),
        file => std::fs::read_to_string(file)
            .map_err(|e| format!("set {file}: representative or a file of areas ({e})"))?,
    };
    let areas = areas(&own)?;
    let provinces = Provinces::new(args, threads)?;
    let mut worlds = Vec::new();
    for spec in specs {
        let started = std::time::Instant::now();
        let world = World::open(&spec.path)?;
        let (mut tiles, mut list) = (Vec::new(), String::from("area,x,y,z,faces\n"));
        let mut walls = Vec::new();
        let mut flat = String::from("area,x,y,z,facing,width,height,faces,open,even,source\n");
        for (k, (name, area)) in areas.iter().enumerate() {
            let (mut g, tally) = super::grid::load(&world, *area, &[], threads)
                .map_err(|e| format!("{}, area {name}: {e}", spec.label))?;
            let (census, _) = super::measure::volume(&mut g, threads);
            for o in &census.openings {
                let [x, y, z] = o.at;
                let _ = writeln!(list, "{name},{x},{y},{z},{}", o.faces);
            }
            tiles.extend(census.tiles.into_iter().map(|t| (k, t)));
            for w in super::walls::measure(&g, &tally, threads) {
                let [x, y, z] = w.middle();
                let _ = writeln!(
                    flat,
                    "{name},{x},{y},{z},{},{},{},{},{},{},{}",
                    w.facing,
                    w.width,
                    w.height,
                    w.faces,
                    w.open,
                    w.even,
                    provinces.source([x, y, z])
                );
                walls.push((k, w));
            }
        }
        let file = format!("openings-{}.csv", super::file_name(&spec.label));
        std::fs::write(dir.join(file), list)?;
        let file = format!("walls-{}.csv", super::file_name(&spec.label));
        std::fs::write(dir.join(file), flat)?;
        eprintln!(
            "{}: {} areas in {:.1} s",
            spec.label,
            areas.len(),
            started.elapsed().as_secs_f64()
        );
        worlds.push(Measured {
            label: spec.label.clone(),
            tiles,
            walls,
        });
    }
    let text = render(set, &areas, &provinces, &worlds);
    let out = dir.join("caves-set.md");
    std::fs::write(&out, &text)?;
    print!("{text}");
    Ok(out.display().to_string())
}

/// The areas of a set file: `NAME X Z` per line, `#` comments.
fn areas(text: &str) -> Result<Vec<(&str, Area)>, Error> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let v: Vec<&str> = l.split_whitespace().collect();
            let [name, x, z] = v[..] else {
                return Err(format!("set line {l:?}: NAME X Z expected").into());
            };
            Ok((name, Area::centered((x.parse()?, z.parse()?), (SIZE, SIZE))))
        })
        .collect()
}

/// The cave provinces of the world model and the land share of each.
struct Provinces {
    caves: Option<soulgen_world::caves::Caves>,
    model: std::sync::Arc<soulgen_world::model::Model>,
    /// Land share per [`Character::ALL`].
    shares: [f64; 8],
}

impl Provinces {
    fn new(args: &Args, threads: usize) -> Result<Self, Error> {
        let config = crate::config(args)?;
        let seed = soulgen_core::seed::WorldSeed::new(level_seed(
            args.level_seed.as_deref().unwrap_or(LEVEL_SEED),
        ));
        let model = std::sync::Arc::new(soulgen_world::model::Model::new(&config, seed)?);
        let plan = soulgen_world::cave_plan(&config, seed)?;
        let caves = plan
            .any()
            .then(|| soulgen_world::caves::Caves::on(std::sync::Arc::new(plan), model.clone()));
        let mut shares = [0.0; 8];
        if let Some(caves) = &caves {
            let ((cx, cz), edge, step) = SHARES;
            let n = usize::try_from(edge / step).unwrap_or(1);
            let grid = soulgen_core::field::Grid {
                x0: cx - edge / 2,
                z0: cz - edge / 2,
                width: n,
                depth: n,
                step,
            };
            let fields = FieldMaps::sample(
                model.as_ref(),
                grid,
                FieldSet::of(&[Field::Height, Field::WaterLevel]),
                threads,
            );
            for j in 0..n {
                for i in 0..n {
                    if fields.get(Field::Height, i, j) >= fields.get(Field::WaterLevel, i, j) {
                        let p = caves.province(grid.x(i), grid.z(j)).dominant();
                        shares[p as usize] += 1.0;
                    }
                }
            }
            let land: f64 = shares.iter().sum();
            for s in &mut shares {
                *s /= land.max(1.0);
            }
        }
        Ok(Self {
            caves,
            model,
            shares,
        })
    }

    /// The land share of the province named `name`, `None` for another name.
    fn share(&self, name: &str) -> Option<f64> {
        Character::ALL
            .iter()
            .find(|c| c.name() == name)
            .map(|c| self.shares[*c as usize])
    }

    /// What of SoulGen's own shapes reaches the block at `at`: the cavern whose air lies within
    /// two blocks, else the sculpted wonder whose box holds it, else `host` for the caves and
    /// carvers of the host.
    fn source(&self, at: [i32; 3]) -> String {
        let [x, _, z] = at;
        let mut found = Vec::new();
        if let Some(caves) = &self.caves {
            caves.caves_in([x, z, x, z], &mut found);
        }
        let pos = at.map(f64::from);
        if let Some(s) = found
            .iter()
            .find(|s| s.shape.carve(pos[0], pos[1], pos[2]) < 2.0)
        {
            let kind = soulgen_world::caves::CavePlan::kind(s.cavern.kind);
            return kind.map_or("cavern", |k| k.name()).to_owned();
        }
        let mut placed = Vec::new();
        let column = Bounds {
            x0: pos[0],
            z0: pos[2],
            x1: pos[0],
            z1: pos[2],
        };
        let sculpts = self.model.sculpts();
        sculpts.collect(column, self.model.as_ref(), &mut placed);
        #[expect(clippy::cast_precision_loss, reason = "block positions")]
        let at = at.map(|v| v as f32);
        placed
            .iter()
            .find(|p| p.sculpture.bounds.contains(at))
            .and_then(|p| sculpts.name(p.sculpt))
            .unwrap_or("host")
            .to_owned()
    }

    /// The province at the centre of tile `t` of `area`, `None` without cave provinces.
    fn of(&self, area: Area, t: &Tile) -> Option<Character> {
        let half = crate::caves::grid::to_i32(TILE / 2);
        let x = area.x0 + crate::caves::grid::to_i32(t.at.0) + half;
        let z = area.z0 + crate::caves::grid::to_i32(t.at.1) + half;
        self.caves.as_ref().map(|c| c.province(x, z).dominant())
    }
}

/// A level seed as the server reads it: a number, or else the Java hash of the text.
pub(crate) fn level_seed(text: &str) -> i64 {
    text.trim().parse().unwrap_or_else(|_| {
        let hash = text
            .encode_utf16()
            .fold(0_i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)));
        i64::from(hash)
    })
}

/// Sums of tiles.
#[derive(Debug, Clone, Copy, Default)]
struct Sum {
    underground: u64,
    air: u64,
    water: u64,
}

impl Sum {
    fn add(&mut self, t: &Tile) {
        self.underground += t.underground;
        self.air += t.air;
        self.water += t.water;
    }

    /// Air, water and both in percent of the underground.
    fn pct(&self) -> [f64; 3] {
        let air = 100.0 * super::measure::ratio(self.air, self.underground);
        let water = 100.0 * super::measure::ratio(self.water, self.underground);
        [air, water, air + water]
    }
}

/// The `q` quantile of values with weights.
fn weighted_quantile(values: &mut [(f64, f64)], q: f64) -> f64 {
    values.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = values.iter().map(|v| v.1).sum();
    let mut seen = 0.0;
    for &(v, w) in values.iter() {
        seen += w;
        if seen >= q * total {
            return v;
        }
    }
    values.last().map_or(0.0, |v| v.0)
}

/// The report.
#[expect(clippy::too_many_lines, reason = "one table after the other")]
fn render(set: &str, areas: &[(&str, Area)], provinces: &Provinces, worlds: &[Measured]) -> String {
    let reference = worlds
        .iter()
        .position(|w| w.label.to_ascii_lowercase().contains("vanilla"));
    let name = |p: Option<Character>| p.map_or("all", Character::name);
    let mut out = format!(
        "# Cave volume: the {set} set\n\n{} Each area is {SIZE} × {SIZE} blocks; each \
         {TILE}-block tile belongs to the cave province at its centre (SoulGen's world model), \
         and the tiles of all areas pool per province. The world's mean weighs each province \
         by its share of the land (sampled over {} km around the set); pooled counts every \
         tile alike. Ratios (×) compare with the world labelled vanilla on the same tiles. \
         Rooms: air of openness room or hall (open 12+ along X, Y and Z), per tile.\n",
        super::report::METHOD,
        SHARES.1 / 1000
    );
    // Per world and province: sums and (rooms %, tile) per tile.
    let mut by: Vec<BTreeMap<&str, (Sum, Vec<f64>)>> = Vec::new();
    let mut per_area: Vec<Vec<Sum>> = Vec::new();
    for w in worlds {
        let mut m: BTreeMap<&str, (Sum, Vec<f64>)> = BTreeMap::new();
        let mut a = vec![Sum::default(); areas.len()];
        for (k, t) in &w.tiles {
            let p = name(provinces.of(areas[*k].1, t));
            let e = m.entry(p).or_default();
            e.0.add(t);
            e.1.push(t.rooms_pct());
            a[*k].add(t);
        }
        by.push(m);
        per_area.push(a);
    }
    let versus = |v: f64, base: Option<f64>| match base {
        Some(b) if b > 0.0 => format!(" ({:.2}×)", v / b),
        _ => String::new(),
    };
    let header = |out: &mut String, first: &str, extra: &str| {
        let _ = write!(out, "| {first} |{extra}");
        for w in worlds {
            let _ = write!(out, " {} air | water | air + water |", w.label);
        }
        out.push_str("\n|---|");
        out.push_str(&"---:|".repeat(extra.matches('|').count() + 3 * worlds.len()));
        out.push('\n');
    };
    let cells = |out: &mut String, sums: &[Sum]| {
        let base = reference.map(|r| sums[r].pct());
        for (i, s) in sums.iter().enumerate() {
            let p = s.pct();
            for k in 0..3 {
                let b = base.filter(|_| Some(i) != reference).map(|b| b[k]);
                let _ = write!(out, " {:.2} %{} |", p[k], versus(p[k], b));
            }
        }
        out.push('\n');
    };

    out.push_str("\n## World mean\n\n");
    header(&mut out, "", "");
    let mut weighted = vec![[0.0; 3]; worlds.len()];
    let mut pooled = vec![Sum::default(); worlds.len()];
    let covered: f64 = by
        .first()
        .map(|m| m.keys().filter_map(|p| provinces.share(p)).sum())
        .unwrap_or_default();
    for (i, m) in by.iter().enumerate() {
        for (p, (s, _)) in m {
            pooled[i].underground += s.underground;
            pooled[i].air += s.air;
            pooled[i].water += s.water;
            let share = provinces.share(p).map_or(1.0, |v| v / covered.max(1e-9));
            for (k, v) in s.pct().into_iter().enumerate() {
                weighted[i][k] += share * v;
            }
        }
    }
    let _ = write!(out, "| weighted by land share |");
    for (i, w) in weighted.iter().enumerate() {
        for k in 0..3 {
            let b = reference.filter(|r| *r != i).map(|r| weighted[r][k]);
            let _ = write!(out, " {:.2} %{} |", w[k], versus(w[k], b));
        }
    }
    out.push('\n');
    let _ = write!(out, "| pooled |");
    cells(&mut out, &pooled);
    let _ = writeln!(
        out,
        "\nThe provinces with tiles in the set hold {:.0} % of the land.",
        100.0 * covered
    );

    out.push_str("\n## Rooms and halls per tile (the regional spread)\n\n");
    out.push_str("| | p10 | median | p90 | p90 − p10 |\n|---|---:|---:|---:|---:|\n");
    for (i, m) in by.iter().enumerate() {
        let mut values: Vec<(f64, f64)> = Vec::new();
        for (p, (_, rooms)) in m {
            let share = provinces.share(p).unwrap_or(1.0);
            #[expect(clippy::cast_precision_loss, reason = "a few hundred tiles")]
            let w = share / rooms.len().max(1) as f64;
            values.extend(rooms.iter().map(|r| (*r, w)));
        }
        let q = |values: &mut Vec<(f64, f64)>, q| weighted_quantile(values, q);
        let (p10, p50, p90) = (
            q(&mut values, 0.1),
            q(&mut values, 0.5),
            q(&mut values, 0.9),
        );
        let _ = writeln!(
            out,
            "| {} (weighted by land share) | {p10:.2} % | {p50:.2} % | {p90:.2} % | {:.2} |",
            worlds[i].label,
            p90 - p10
        );
    }

    out.push_str("\n## Per province (tiles of all areas)\n\n");
    header(&mut out, "province", " land | tiles |");
    let names: Vec<&str> = by
        .first()
        .map(|m| m.keys().copied().collect())
        .unwrap_or_default();
    for p in &names {
        let share = provinces.share(p).unwrap_or(1.0);
        let tiles = by[0].get(p).map_or(0, |e| e.1.len());
        let _ = write!(out, "| {p} | {:.0} % | {tiles} |", 100.0 * share);
        let sums: Vec<Sum> = by
            .iter()
            .map(|m| m.get(p).map(|e| e.0).unwrap_or_default())
            .collect();
        cells(&mut out, &sums);
    }
    let _ = write!(out, "\n| province |");
    for w in worlds {
        let _ = write!(out, " {} rooms p10 / median / p90 |", w.label);
    }
    out.push_str("\n|---|");
    out.push_str(&"---:|".repeat(worlds.len()));
    out.push('\n');
    for p in &names {
        let _ = write!(out, "| {p} |");
        for m in &by {
            let mut rooms = m.get(p).map(|e| e.1.clone()).unwrap_or_default();
            rooms.sort_unstable_by(f64::total_cmp);
            let q = |q: f64| super::report::quantile(&rooms, q);
            let _ = write!(out, " {:.2} / {:.2} / {:.2} % |", q(0.1), q(0.5), q(0.9));
        }
        out.push('\n');
    }

    out.push_str(&openings(areas, provinces, worlds));
    out.push_str(&flat_walls(areas, worlds));

    out.push_str("\n## Per area\n\n");
    header(&mut out, "area", " centre | provinces of its tiles |");
    for (k, (label, area)) in areas.iter().enumerate() {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, t) in worlds
            .first()
            .map(|w| w.tiles.as_slice())
            .unwrap_or_default()
            .iter()
            .filter(|(a, _)| *a == k)
        {
            *count.entry(name(provinces.of(*area, t))).or_default() += 1;
        }
        let mut list: Vec<(&str, usize)> = count.into_iter().collect();
        list.sort_by_key(|e| std::cmp::Reverse(e.1));
        let list: Vec<String> = list.iter().map(|(p, n)| format!("{p} {n}")).collect();
        let _ = write!(
            out,
            "| {label} | {}, {} | {} |",
            area.x0 + SIZE.cast_signed() / 2,
            area.z0 + SIZE.cast_signed() / 2,
            list.join(", ")
        );
        let sums: Vec<Sum> = per_area.iter().map(|a| a[k]).collect();
        cells(&mut out, &sums);
    }
    out
}

/// The ground of a set of tiles: how whole it is.
#[derive(Debug, Clone, Copy, Default)]
struct Ground {
    land: u64,
    broken: u64,
    openings: u64,
    big: u64,
    near: u64,
    near_air: u64,
}

impl Ground {
    fn add(&mut self, t: &Tile) {
        self.land += t.land;
        self.broken += t.broken;
        self.openings += t.openings;
        self.big += t.big_openings;
        self.near += t.near;
        self.near_air += t.near_air;
    }

    /// Openings and big openings per km² of dry land, broken columns and air near the ground
    /// in percent.
    fn values(&self) -> [f64; 4] {
        [
            1e6 * super::measure::ratio(self.openings, self.land),
            1e6 * super::measure::ratio(self.big, self.land),
            100.0 * super::measure::ratio(self.broken, self.land),
            100.0 * super::measure::ratio(self.near_air, self.near),
        ]
    }
}

/// The tables of the openings of caves on dry land: per province and per area.
fn openings(areas: &[(&str, Area)], provinces: &Provinces, worlds: &[Measured]) -> String {
    use super::openings::{BIG, NEAR};
    let mut out = format!(
        "\n## Openings on dry land\n\nPer world: openings of caves of 500+ blocks to the open \
         air per km² of dry land / big ones ({BIG}+ faces) / land columns whose ground a cave \
         breaks through / cave air in the top {NEAR} blocks. Every opening with its place: \
         openings-WORLD.csv.\n\n"
    );
    let head = |out: &mut String, first: &str| {
        let _ = write!(out, "| {first} | land km² |");
        for w in worlds {
            let _ = write!(out, " {} |", w.label);
        }
        let _ = writeln!(out, "\n|---|---:|{}", "---:|".repeat(worlds.len()));
    };
    let row = |out: &mut String, name: &str, take: &dyn Fn(usize, &Tile) -> bool| {
        let sums: Vec<Ground> = worlds
            .iter()
            .map(|w| {
                let mut sum = Ground::default();
                for (_, t) in w.tiles.iter().filter(|(k, t)| take(*k, t)) {
                    sum.add(t);
                }
                sum
            })
            .collect();
        #[expect(clippy::cast_precision_loss, reason = "a few million columns")]
        let land = sums.first().map_or(0.0, |s| s.land as f64 / 1e6);
        let _ = write!(out, "| {name} | {land:.2} |");
        for s in sums {
            let [n, big, broken, air] = s.values();
            let _ = write!(out, " {n:.0} / {big:.0} / {broken:.2} % / {air:.2} % |");
        }
        out.push('\n');
    };
    head(&mut out, "province");
    for c in Character::ALL {
        let of = |k: usize, t: &Tile| provinces.of(areas[k].1, t) == Some(c);
        if worlds
            .first()
            .is_some_and(|w| w.tiles.iter().any(|(k, t)| of(*k, t)))
        {
            row(&mut out, c.name(), &of);
        }
    }
    row(&mut out, "all", &|_, _| true);
    out.push('\n');
    head(&mut out, "area");
    for (k, (name, _)) in areas.iter().enumerate() {
        row(&mut out, name, &|a, _| a == k);
    }
    out
}

/// The table of the flat walls: per area, by size.
fn flat_walls(areas: &[(&str, Area)], worlds: &[Measured]) -> String {
    let [a, b, c] = SIZES.map(|(w, h)| format!("{w} × {h}"));
    let [d, e] = EVEN_SIZES.map(|(w, h)| format!("{w} × {h}"));
    let mut out = format!(
        "\n## Flat walls\n\nPer world: patches of rock in one plane across X or Z facing the air \
         of caves or open pits, holding a full rectangle of {a} / {b} / {c} blocks (width × \
         height), then even walls, whose rock stands in two planes side by side, of {d} / {e}; per \
         km². Structures are left out. Every wall with its place and source: walls-WORLD.csv.\n\n| area | km² |"
    );
    for w in worlds {
        let _ = write!(out, " {} |", w.label);
    }
    let _ = writeln!(out, "\n|---|---:|{}", "---:|".repeat(worlds.len()));
    let edge = f64::from(SIZE) / 1000.0;
    let mut row = |name: &str, km2: f64, take: &dyn Fn(usize) -> bool| {
        let _ = write!(out, "| {name} | {km2:.2} |");
        for w in worlds {
            #[expect(clippy::cast_precision_loss, reason = "a few thousand walls")]
            let count = |even: bool, size: (usize, usize)| {
                let held = |(k, w): &&(usize, Wall)| take(*k) && w.even == even && w.holds(size);
                w.walls.iter().filter(held).count() as f64 / km2
            };
            let [a, b, c] = SIZES.map(|size| count(false, size));
            let [d, e] = EVEN_SIZES.map(|size| count(true, size));
            let _ = write!(out, " {a:.0} / {b:.0} / {c:.1}, {d:.0} / {e:.0} |");
        }
        out.push('\n');
    };
    row("all", areas.iter().map(|_| edge * edge).sum(), &|_| true);
    for (k, (name, _)) in areas.iter().enumerate() {
        row(name, edge * edge, &|a| a == k);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_representative_set_has_18_areas() {
        let a = areas(REPRESENTATIVE).unwrap();
        assert_eq!(a.len(), 18);
        assert_eq!((a[0].0, a[0].1.x0, a[0].1.z0), ("A1", 1280, -4864));
    }

    #[test]
    fn level_seeds_read_as_the_server_does() {
        assert_eq!(level_seed("soulgen"), -2_022_051_715);
        assert_eq!(level_seed("-5"), -5);
    }

    #[test]
    fn weighted_quantiles() {
        let mut v = vec![(3.0, 1.0), (1.0, 1.0), (2.0, 2.0)];
        assert!((weighted_quantile(&mut v, 0.5) - 2.0).abs() < 1e-9);
        assert!((weighted_quantile(&mut v, 0.1) - 1.0).abs() < 1e-9);
        assert!((weighted_quantile(&mut v, 0.9) - 3.0).abs() < 1e-9);
    }
}
