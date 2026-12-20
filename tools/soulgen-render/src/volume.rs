//! The biome volume census: each biome's share of the dimension's whole volume (air included,
//! as `soulgen-coverage` counts it in a generated world), with the biome inputs per block as the
//! host's density functions compute them from SoulGen's model (at the sampled columns, without
//! the 4-block lattice between them), every 4 blocks in Y (the host's biome cells). Cave biomes depend on depth and the underground climate, which the column census
//! ([`crate::census`]) cannot show; next to each share stands Vanilla's from the baseline of
//! `soulgen-coverage` (`data/vanilla/baseline.toml`), where one is given.

use std::fmt::Write as _;
use std::sync::OnceLock;

use soulgen_core::density::Role;
use soulgen_core::field::{Field, FieldMaps, FieldSet, Grid};
use soulgen_world::caves::biomes;
use soulgen_world::depth::DEPTH_BLOCKS;
use soulgen_world::model::Model;

use crate::table::{BiomeTable, Layer};

/// Blocks between the biome cells in Y.
const CELL: i32 = 4;
/// The fields read per column.
const FIELDS: [Field; 6] = [
    Field::Height,
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Ridges,
];
/// The climate fields in the table's order, with their density roles.
const CLIMATE: [Field; 5] = [
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Ridges,
];
const ROLES: [Role; 5] = [
    Role::Temperature,
    Role::Humidity,
    Role::Continentalness,
    Role::Erosion,
    Role::Ridges,
];
/// Steps of the depth input between the memo layers of the table.
const DEPTH_STEP: f32 = 0.025;
/// The lowest depth input with a layer of its own; below it (high ground) the first one holds.
const DEPTH_MIN: f32 = -2.0;
/// Layers: from [`DEPTH_MIN`] to about 3.
const LAYERS: usize = 200;
/// The cave biomes, reported first.
const CAVES: [&str; 5] = [
    "minecraft:lush_caves",
    "minecraft:dripstone_caves",
    "minecraft:sulfur_caves",
    "minecraft:ice_caves",
    "minecraft:deep_dark",
];

/// The volume of each biome of `table` in the columns of `grid` from `min_y` to `max_y`
/// (exclusive), as a Markdown section; Vanilla's shares from `baseline` (the text of
/// `data/vanilla/baseline.toml`) where it has them.
pub(crate) fn run(
    model: &Model,
    grid: Grid,
    table: &BiomeTable,
    (min_y, max_y): (i32, i32),
    baseline: Option<&str>,
    threads: usize,
) -> String {
    let fields = FieldMaps::sample(model, grid, FieldSet::of(&FIELDS), threads);
    let layers: Vec<OnceLock<Layer<'_>>> = (0..LAYERS).map(|_| OnceLock::new()).collect();
    let names = table.names();
    let rows: Vec<usize> = (0..grid.depth).collect();
    let per = rows.len().div_ceil(threads.max(1)).max(1);
    let counts: Vec<Vec<u64>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = rows
            .chunks(per)
            .map(|rows| {
                let (layers, fields) = (&layers, &fields);
                scope.spawn(move || {
                    let mut counts = vec![0_u64; names.len()];
                    for &j in rows {
                        for i in 0..grid.width {
                            let (x, z) = (grid.x(i), grid.z(j));
                            let height = fields.get(Field::Height, i, j);
                            let climate = CLIMATE.map(|f| fields.get(f, i, j));
                            let level = model.cave_level(f64::from(x), f64::from(z), height);
                            let biome = model
                                .cave_character()
                                .filter(|c| c.has_biomes())
                                .map(|c| c.at(model, x, z).1);
                            let mut y = min_y + CELL / 2;
                            while y < max_y {
                                #[expect(clippy::cast_precision_loss, reason = "block Y")]
                                let fy = y as f32;
                                let depth = (level - fy) / DEPTH_BLOCKS;
                                let (inputs, depth) = match biome {
                                    Some(b) => {
                                        let below = height - fy;
                                        let input =
                                            |role, v| biomes::input(role, v, depth, below, b);
                                        (
                                            std::array::from_fn(|k| input(ROLES[k], climate[k])),
                                            input(Role::Depth, depth),
                                        )
                                    }
                                    None => (climate, depth),
                                };
                                let layer = layer_of(table, layers, depth);
                                counts[usize::from(layer.biome(inputs))] += 1;
                                y += CELL;
                            }
                        }
                    }
                    counts
                })
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap_or_default())
            .collect()
    });
    let mut total = vec![0_u64; names.len()];
    for c in counts {
        for (t, v) in total.iter_mut().zip(c) {
            *t += v;
        }
    }
    report(names, &total, baseline)
}

/// The memo layer of the table nearest to depth input `depth`.
fn layer_of<'t, 'l>(
    table: &'t BiomeTable,
    layers: &'l [OnceLock<Layer<'t>>],
    depth: f32,
) -> &'l Layer<'t> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "clamped to the layers first"
    )]
    let i = ((depth - DEPTH_MIN) / DEPTH_STEP)
        .round()
        .clamp(0.0, (LAYERS - 1) as f32) as usize;
    #[expect(clippy::cast_precision_loss, reason = "a few hundred layers")]
    layers[i].get_or_init(|| table.layer(DEPTH_MIN + i as f32 * DEPTH_STEP))
}

/// The Markdown table: cave biomes first, then the rest by share.
fn report(names: &[String], total: &[u64], baseline: Option<&str>) -> String {
    let sum: u64 = total.iter().sum::<u64>().max(1);
    let vanilla = baseline.map(parse_baseline).unwrap_or_default();
    let mut order: Vec<usize> = (0..names.len()).filter(|&b| total[b] > 0).collect();
    order.sort_by_key(|&b| {
        (
            CAVES
                .iter()
                .position(|c| *c == names[b])
                .unwrap_or(CAVES.len()),
            std::cmp::Reverse(total[b]),
        )
    });
    let mut out = String::from(
        "\n## Volume (every 4 blocks in Y, air included)\n\n\
         | biome | share of the volume | Vanilla | × Vanilla |\n|---|---:|---:|---:|\n",
    );
    for c in CAVES {
        if !order.iter().any(|&b| names[b] == c) {
            order.insert(0, names.iter().position(|n| n == c).unwrap_or(0));
        }
    }
    for b in order {
        #[expect(clippy::cast_precision_loss, reason = "a share")]
        let share = total[b] as f64 / sum as f64;
        let (v, ratio) = vanilla
            .iter()
            .find(|(n, _)| *n == names[b])
            .map_or(("–".to_owned(), "–".to_owned()), |(_, v)| {
                (format!("{:.3} %", v * 100.0), format!("{:.2}", share / v))
            });
        let _ = writeln!(
            out,
            "| {} | {:.3} % | {v} | {ratio} |",
            names[b].trim_start_matches("minecraft:"),
            share * 100.0
        );
    }
    out
}

/// Each biome's share of the volume in `soulgen-coverage`'s baseline: its `chunks` over the
/// file's `chunks`.
fn parse_baseline(text: &str) -> Vec<(String, f64)> {
    let mut total = None;
    let mut out = Vec::new();
    let mut biome: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("[biomes.\"") {
            biome = rest.strip_suffix("\"]").map(str::to_owned);
            continue;
        }
        if line.starts_with('[') {
            biome = None;
            continue;
        }
        let Some(v) = line
            .strip_prefix("chunks = ")
            .and_then(|v| v.parse::<f64>().ok())
        else {
            continue;
        };
        match &biome {
            Some(b) => out.push((b.clone(), v)),
            None if total.is_none() => total = Some(v),
            None => {}
        }
    }
    let total = total.unwrap_or(1.0).max(1.0);
    out.into_iter().map(|(b, v)| (b, v / total)).collect()
}
