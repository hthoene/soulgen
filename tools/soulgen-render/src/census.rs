//! The biome census: which biomes Vanilla's table chooses from SoulGen's climate over a large
//! area, how much of it each covers, how large its patches are and how far a player typically
//! walks to the nearest one. Straight from the world model, no server needed.
//!
//! Biomes are looked up per sampled column at a few depths of the table ([`LAYERS`]): the
//! surface and two cave levels, where the cave biomes live. Patch sizes and distances are
//! measured on the sample grid, so they are exact to about one grid step.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};

use soulgen_core::field::{Field, FieldMaps, FieldSet, Grid, WorldModel};

use crate::table::{BiomeTable, Layer};

/// The depths of the census, by name: the table's `depth` input (Overworld: 0 at the surface,
/// cave biomes between 0.2 and 0.9, the deep dark around 1.1).
const LAYERS: [(&str, f32); 3] = [("surface", 0.0), ("caves", 0.5), ("deep", 1.1)];
/// The climate fields, in the order the table takes them.
const CLIMATE: [Field; 5] = [
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Ridges,
];
/// Temperature level borders: frozen, cold, temperate, warm, hot.
const TEMPERATURE_LEVELS: [f32; 4] = [-0.45, -0.15, 0.2, 0.55];
/// Distances are measured from every this many grid columns in each direction.
const PROBE_STEP: usize = 4;
/// Threads measuring distances at most (each holds one distance grid).
const DISTANCE_THREADS: usize = 4;
/// Parts of a patch narrower than this are thin: ribbons, strips and small fragments.
const THIN_BLOCKS: f32 = 128.0;

/// What to count.
#[derive(Debug)]
pub(crate) struct Request<'a> {
    pub(crate) grid: Grid,
    pub(crate) threads: usize,
    pub(crate) table: &'a BiomeTable,
    /// The report's first lines (seed, configuration, area).
    pub(crate) heading: String,
}

/// One biome's numbers in one layer.
#[derive(Debug, Clone, Copy, Default)]
struct Stats {
    columns: u64,
    patches: u64,
    /// Sum of the squared patch sizes (columns): over `columns` the mean patch size around a
    /// column.
    squared: f64,
    largest: u64,
    /// Median and 90th percentile distance to the nearest column of the biome, in grid steps.
    distance: (f32, f32),
    /// Columns in parts of its patches narrower than [`THIN_BLOCKS`].
    thin: u64,
    /// The column farthest inside the biome (grid index) and its distance to the nearest other
    /// biome in grid steps: where a test world holds the most of it.
    deepest: (usize, f32),
}

/// Counts the biomes of `request` in `model` and returns the report (Markdown).
pub(crate) fn run(model: &dyn WorldModel, request: &Request<'_>) -> String {
    let grid = request.grid;
    let fields = FieldMaps::sample(model, grid, FieldSet::of(&CLIMATE), request.threads);
    let names = request.table.names();
    let mut out = request.heading.clone();
    let mut found = vec![false; names.len()];
    let mut sections = String::new();
    for (name, depth) in LAYERS {
        let layer = request.table.layer(depth);
        let biomes = classify(&fields, &layer);
        let stats = measure(&biomes, grid, names.len(), request.threads);
        if depth == 0.0 {
            thin_summary(&mut out, &stats, names);
        }
        for (seen, s) in found.iter_mut().zip(&stats) {
            *seen |= s.columns > 0;
        }
        section(&mut sections, name, depth, &stats, names, grid);
    }
    let missing: Vec<&str> = names
        .iter()
        .zip(&found)
        .filter(|(_, f)| !**f)
        .map(|(n, _)| short(n))
        .collect();
    let _ = writeln!(
        out,
        "\nBiomes found: {} of the table's {}. Missing: {}.\n",
        names.len() - missing.len(),
        names.len(),
        if missing.is_empty() {
            "none".to_owned()
        } else {
            missing.join(", ")
        }
    );
    contacts(&mut out, &fields);
    out.push_str(&sections);
    out
}

/// The biome of every column at one depth.
fn classify(fields: &FieldMaps, layer: &Layer<'_>) -> Vec<u16> {
    let grid = fields.grid();
    let mut biomes = Vec::with_capacity(grid.width * grid.depth);
    for j in 0..grid.depth {
        let rows = CLIMATE.map(|f| fields.row(f, j));
        for i in 0..grid.width {
            let climate = rows.map(|r| r.get(i).copied().unwrap_or(0.0));
            biomes.push(layer.biome(climate));
        }
    }
    biomes
}

/// A biome's thin columns and its deepest column with that column's depth (see [`thin`]).
type Inside = (u64, (usize, f32));

/// Shares, patches and distances of every biome in `biomes`.
fn measure(biomes: &[u16], grid: Grid, count: usize, threads: usize) -> Vec<Stats> {
    let mut stats = vec![Stats::default(); count];
    patches(biomes, grid, &mut stats);
    let present: Vec<usize> = (0..count).filter(|b| stats[*b].columns > 0).collect();
    let next = AtomicUsize::new(0);
    let distances: Vec<(usize, (f32, f32), Inside)> = std::thread::scope(|scope| {
        let work = || {
            let mut field = Vec::new();
            let mut done = Vec::new();
            while let Some(&b) = present.get(next.fetch_add(1, Ordering::Relaxed)) {
                let d = distance(biomes, grid, b, &mut field);
                done.push((b, d, thin(biomes, grid, b, &mut field)));
            }
            done
        };
        let handles: Vec<_> = (1..threads.clamp(1, DISTANCE_THREADS))
            .map(|_| scope.spawn(work))
            .collect();
        let mut all = work();
        for handle in handles {
            all.extend(handle.join().unwrap_or_default());
        }
        all
    });
    for (b, d, (t, deepest)) in distances {
        stats[b].distance = d;
        stats[b].thin = t;
        stats[b].deepest = deepest;
    }
    stats
}

/// Columns, patches (4-connected) and patch sizes of every biome.
fn patches(biomes: &[u16], grid: Grid, stats: &mut [Stats]) {
    let (w, h) = (grid.width, grid.depth);
    let mut seen = vec![false; biomes.len()];
    let mut stack = Vec::new();
    for start in 0..biomes.len() {
        if seen[start] {
            continue;
        }
        let biome = biomes[start];
        seen[start] = true;
        stack.push(start);
        let mut size = 0_u64;
        while let Some(k) = stack.pop() {
            size += 1;
            let (i, j) = (k % w, k / w);
            let neighbours = [
                (i > 0).then(|| k - 1),
                (i + 1 < w).then(|| k + 1),
                (j > 0).then(|| k - w),
                (j + 1 < h).then(|| k + w),
            ];
            for n in neighbours.into_iter().flatten() {
                if !seen[n] && biomes[n] == biome {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        if let Some(s) = stats.get_mut(usize::from(biome)) {
            s.columns += size;
            s.patches += 1;
            s.squared += as_f64(size) * as_f64(size);
            s.largest = s.largest.max(size);
        }
    }
}

/// Median and 90th percentile distance (grid steps) from the columns of the inner half of the
/// grid (away from its edges, beyond which biomes are unknown) to the nearest column of
/// `biome`. `field` is scratch space.
fn distance(biomes: &[u16], grid: Grid, biome: usize, field: &mut Vec<f32>) -> (f32, f32) {
    let (w, h) = (grid.width, grid.depth);
    field.clear();
    field.extend(biomes.iter().map(|b| {
        if usize::from(*b) == biome {
            0.0
        } else {
            f32::MAX
        }
    }));
    chamfer(field, w, h);
    let at = |f: &[f32], i: usize, j: usize| f[j * w + i];
    let mut probes: Vec<f32> = (h / 4..h - h / 4)
        .step_by(PROBE_STEP)
        .flat_map(|j| (w / 4..w - w / 4).step_by(PROBE_STEP).map(move |i| (i, j)))
        .map(|(i, j)| at(field, i, j))
        .collect();
    if probes.is_empty() {
        return (0.0, 0.0);
    }
    probes.sort_by(f32::total_cmp);
    let pick = |q: usize| probes[(probes.len() - 1) * q / 100];
    (pick(50), pick(90))
}

/// Columns of `biome` in parts of its patches narrower than [`THIN_BLOCKS`]: those not covered
/// by any disc of that diameter lying wholly inside the biome (a morphological opening), and
/// the biome's deepest column with its distance to another biome. `field` is scratch space.
fn thin(biomes: &[u16], grid: Grid, biome: usize, field: &mut Vec<f32>) -> Inside {
    let (w, h) = (grid.width, grid.depth);
    #[expect(clippy::cast_precision_loss, reason = "grid steps are small")]
    let radius = THIN_BLOCKS / 2.0 / grid.step as f32;
    // Distance to the nearest column of another biome; beyond the grid counts as the biome.
    field.clear();
    field.extend(biomes.iter().map(|b| {
        if usize::from(*b) == biome {
            f32::MAX
        } else {
            0.0
        }
    }));
    chamfer(field, w, h);
    let deepest = field
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map_or((0, 0.0), |(k, d)| (k, *d));
    // Centres of the discs, then everything within a radius of one.
    for d in field.iter_mut() {
        *d = if *d >= radius { 0.0 } else { f32::MAX };
    }
    chamfer(field, w, h);
    let thin = biomes
        .iter()
        .zip(field.iter())
        .filter(|(b, d)| usize::from(**b) == biome && **d > radius)
        .map(|_| 1)
        .sum();
    (thin, deepest)
}

/// Two-pass chamfer distance (Borgefors 1986) in place: each entry becomes its distance in grid
/// steps to the nearest zero entry, within 8% of the true distance.
fn chamfer(field: &mut [f32], w: usize, h: usize) {
    const DIAGONAL: f32 = std::f32::consts::SQRT_2;
    let at = |f: &[f32], i: usize, j: usize| f[j * w + i];
    for j in 0..h {
        for i in 0..w {
            let mut d = at(field, i, j);
            if i > 0 {
                d = d.min(at(field, i - 1, j) + 1.0);
            }
            if j > 0 {
                d = d.min(at(field, i, j - 1) + 1.0);
                if i > 0 {
                    d = d.min(at(field, i - 1, j - 1) + DIAGONAL);
                }
                if i + 1 < w {
                    d = d.min(at(field, i + 1, j - 1) + DIAGONAL);
                }
            }
            field[j * w + i] = d;
        }
    }
    for j in (0..h).rev() {
        for i in (0..w).rev() {
            let mut d = at(field, i, j);
            if i + 1 < w {
                d = d.min(at(field, i + 1, j) + 1.0);
            }
            if j + 1 < h {
                d = d.min(at(field, i, j + 1) + 1.0);
                if i + 1 < w {
                    d = d.min(at(field, i + 1, j + 1) + DIAGONAL);
                }
                if i > 0 {
                    d = d.min(at(field, i - 1, j + 1) + DIAGONAL);
                }
            }
            field[j * w + i] = d;
        }
    }
}

/// The share of the land in thin parts of biome patches. Oceans, beaches, shores and rivers
/// are left out: shores and rivers are narrow by nature.
fn thin_summary(out: &mut String, stats: &[Stats], names: &[String]) {
    let inland = |name: &String| {
        !["ocean", "beach", "shore", "river"]
            .iter()
            .any(|kind| name.contains(kind))
    };
    let land = || stats.iter().zip(names).filter(|(_, n)| inland(n));
    let total: u64 = land().map(|(s, _)| s.columns).sum::<u64>().max(1);
    let thin: u64 = land().map(|(s, _)| s.thin).sum();
    let _ = writeln!(
        out,
        "Thin parts: {:.2}% of the land (without shores and rivers) lies in parts of biome \
         patches narrower than {THIN_BLOCKS} blocks: ribbons, strips, fragments, and the seams \
         where three or more biomes meet.\n",
        100.0 * as_f64(thin) / as_f64(total)
    );
}

/// Neighbouring columns whose temperature levels are two or more apart.
fn contacts(out: &mut String, fields: &FieldMaps) {
    let grid = fields.grid();
    let level = |t: f32| TEMPERATURE_LEVELS.iter().filter(|l| t > **l).count();
    let (mut pairs, mut skip_one, mut frozen_warm) = (0_u64, 0_u64, 0_u64);
    for j in 0..grid.depth {
        let row = fields.row(Field::Temperature, j);
        let below = fields.row(Field::Temperature, j + 1);
        for (i, t) in row.iter().enumerate() {
            let here = level(*t);
            let others = [row.get(i + 1), below.get(i)];
            for other in others.into_iter().flatten() {
                let gap = here.abs_diff(level(*other));
                pairs += 1;
                skip_one += u64::from(gap >= 2);
                frozen_warm += u64::from(gap >= 3);
            }
        }
    }
    let _ = writeln!(
        out,
        "Temperature transitions: of {pairs} neighbouring column pairs, {skip_one} skip a level \
         (e.g. cold next to warm) and {frozen_warm} skip two or more (frozen next to warm or hot).\n"
    );
}

/// The table of one layer.
fn section(
    out: &mut String,
    name: &str,
    depth: f32,
    stats: &[Stats],
    names: &[String],
    grid: Grid,
) {
    let step = f64::from(grid.step);
    let total: u64 = stats.iter().map(|s| s.columns).sum::<u64>().max(1);
    let _ = writeln!(
        out,
        "## {name} (depth {depth})\n\n\
         | biome | share | patches | typical patch, blocks across | largest patch, blocks across | nearest one, median blocks | nearest one, 90% within blocks | thin | deepest point (x, z) | blocks inside |\n\
         |---|--:|--:|--:|--:|--:|--:|--:|--:|--:|"
    );
    let mut order: Vec<usize> = (0..stats.len()).filter(|b| stats[*b].columns > 0).collect();
    order.sort_by(|a, b| stats[*b].columns.cmp(&stats[*a].columns).then(a.cmp(b)));
    for b in order {
        let s = stats[b];
        let typical = (s.squared / as_f64(s.columns)).sqrt() * step;
        let largest = as_f64(s.largest).sqrt() * step;
        let (k, inside) = s.deepest;
        let (x, z) = (grid.x(k % grid.width), grid.z(k / grid.width));
        let _ = writeln!(
            out,
            "| {} | {:.2}% | {} | {typical:.0} | {largest:.0} | {:.0} | {:.0} | {:.0}% | {x}, {z} | \
             {:.0} |",
            short(&names[b]),
            100.0 * as_f64(s.columns) / as_f64(total),
            s.patches,
            f64::from(s.distance.0) * step,
            f64::from(s.distance.1) * step,
            100.0 * as_f64(s.thin) / as_f64(s.columns),
            f64::from(inside) * step,
        );
    }
    out.push('\n');
}

fn short(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "column counts stay far below 2^52"
)]
fn as_f64(n: u64) -> f64 {
    n as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_and_distances_of_a_small_grid() {
        // 0 0 1 1
        // 0 1 1 0
        let biomes = [0, 0, 1, 1, 0, 1, 1, 0];
        let grid = Grid {
            x0: 0,
            z0: 0,
            width: 4,
            depth: 2,
            step: 1,
        };
        let mut stats = vec![Stats::default(); 2];
        patches(&biomes, grid, &mut stats);
        assert_eq!(
            (stats[0].columns, stats[0].patches, stats[0].largest),
            (4, 2, 3)
        );
        assert_eq!((stats[1].columns, stats[1].patches), (4, 1));
        let mut field = Vec::new();
        assert_eq!(distance(&biomes, grid, 1, &mut field), (1.0, 1.0));
        assert_eq!(distance(&biomes, grid, 0, &mut field), (0.0, 0.0));
    }
}
