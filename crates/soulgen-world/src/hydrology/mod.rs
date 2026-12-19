//! Rivers and lakes: the drainage of each continent on a coarse lattice, the river graph
//! flowing downhill to the sea or a lake, water levels, and the valleys rivers carve
//! (`docs/ARCHITECTURE.md`, "Rivers").
//!
//! A continent's drainage plan ([`plan`]) is computed once from its cell alone, the first time
//! a column of the cell needs it, and kept in a bounded cache. Per column, [`Drainage`] carves
//! the channel and valley of every river reach nearby into the ground (between the lattice's
//! jittered nodes) and gives the water level of rivers and lakes.
//!
//! Each reach runs along a curved, meandering course ([`soulgen_core::course`]) that widens
//! into an estuary at the sea; where its water drops far, it falls at once as a waterfall into
//! a plunge pool, and the valley walls step down with it.

mod plan;

use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::cache::Cache;
use soulgen_core::role::{Bounds, ColumnContext, Hydrology, Land, Reach, WaterBodies, WaterSample};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::{Fractal, FractalParams};

use plan::{Kind, Plan, Settings};

/// Steps of the scan for continent cells in an area, blocks: cells are far larger.
const CELL_SCAN_BLOCKS: f64 = 1024.0;
/// Radius of the lattice nodes' influence on where a lake's water stands, in spacings.
const LAKE_KERNEL: f64 = 1.5;
/// How much the shore noise moves a lake's shore, as a share of the nodes' influence.
const SHORE_NOISE: f64 = 0.12;
/// How much deeper a lake gets towards its middle than at its shore, at least, in blocks.
const LAKE_DEPTH_BLOCKS: f64 = 4.0;
/// How far above the sea a river's level lies where the sea holds its water, blocks: there
/// neither banks nor channel floors raise the ground, so mouths open into the sea.
const MOUTH_BLOCKS: f32 = 1.5;
/// Width over which valley shapes blend into each other and into the land, blocks.
const BLEND_BLOCKS: f64 = 6.0;
/// Width of the raised bank beside a channel, blocks: holds the water where the land beside
/// the river lies lower than its level.
const BANK_BLOCKS: f64 = 2.0;

soulgen_config::options! {
    /// Rivers and lakes: where rivers begin, how wide and deep they grow, how deep their valleys
    /// cut into the land, and which depressions hold lakes. Every river flows downhill into the
    /// sea or a lake.
    pub struct RiversConfig {
        /// Whether rivers and lakes are generated; without them water stands at sea level only.
        pub enabled: bool = true;
        /// Spacing of the drainage lattice, in blocks: smaller lets river courses follow the land
        /// more closely and costs memory and time per continent (with its square).
        pub lattice_spacing_blocks: u32 = 64, 32..=256;
        /// Catchment at which streams begin, in km² (1 km² = 1 000 000 square blocks) at average
        /// rainfall: smaller gives more and longer streams. Wet climates need less, dry ones more.
        pub source_area_km2: f64 = 0.15, 0.02..=50.0;
        /// Catchment at which a river reaches its full width and depth, in km².
        pub big_river_area_km2: f64 = 6.0, 0.1..=1000.0;
        /// Width of a stream where it begins, in blocks.
        pub min_width_blocks: f64 = 2.0, 1.0..=16.0;
        /// Width of a big river, in blocks.
        pub max_width_blocks: f64 = 40.0, 2.0..=60.0;
        /// Depth of a stream where it begins, in blocks.
        pub min_depth_blocks: f64 = 2.0, 1.0..=8.0;
        /// Depth of a big river's middle, in blocks.
        pub max_depth_blocks: f64 = 12.0, 1.0..=24.0;
        /// How strongly rivers cut into the land: 0 lets them run on the surface, 2 carves deep
        /// valleys far inland.
        pub erosion: f64 = 0.6, 0.0..=4.0;
        /// The deepest a river valley cuts into the land, in blocks.
        pub max_incision_blocks: f64 = 40.0, 0.0..=120.0;
        /// Steepness of valley walls: blocks they rise per block away from the river. Big rivers
        /// get a flat floodplain as wide as the river on each side first.
        pub valley_slope: f64 = 0.8, 0.1..=4.0;
        /// The farthest a valley reaches from its river, in blocks; beyond it the land is
        /// untouched, so deep valleys in high land get steeper walls near this distance.
        pub valley_width_blocks: f64 = 160.0, 16.0..=384.0;
        /// Drop of the water along one reach of the river lattice above which it falls as a
        /// waterfall, in blocks.
        pub waterfall_drop_blocks: f64 = 6.0, 1.0..=64.0;
        /// How deep the plunge pool below a waterfall gets at most, blocks below the river's
        /// bed: 40 % of the fall's height, at least 2.
        pub plunge_pool_depth_blocks: f64 = 8.0, 0.0..=24.0;
        /// How much rivers meander on flat land: 0 keeps their courses smooth, 1 swings them
        /// sideways by up to twice their width (a quarter of a lattice spacing at most).
        pub meander: f64 = 0.8, 0.0..=1.0;
        /// How much wider a river gets where it meets the sea, as a share of its width: its
        /// estuary.
        pub estuary_widening: f64 = 1.5, 0.0..=4.0;
        /// Shallowest lake, in blocks: shallower depressions are cut open and drain.
        pub min_lake_depth_blocks: f64 = 5.0, 0.0..=16.0;
        /// Smallest lake, in km²: smaller depressions are cut open and drain.
        pub min_lake_area_km2: f64 = 0.2, 0.0..=100.0;
        /// The deepest cut that opens a depression, in blocks: deeper ones stay lakes however
        /// small they are.
        pub max_breach_blocks: f64 = 24.0, 0.0..=120.0;
        /// Drainage plans of continents kept in memory, each up to about 1 MiB (360 KiB for a
        /// default continent).
        pub cached_plans: u32 = 8, 1..=64;
    }
}

impl Section for RiversConfig {
    const NAME: &'static str = "rivers";

    fn rules(&self, problems: &mut Problems) {
        if self.min_width_blocks > self.max_width_blocks {
            problems.push(
                "rivers.min_width_blocks",
                "is more than rivers.max_width_blocks",
            );
        }
        if self.min_depth_blocks > self.max_depth_blocks {
            problems.push(
                "rivers.min_depth_blocks",
                "is more than rivers.max_depth_blocks",
            );
        }
        if self.source_area_km2 >= self.big_river_area_km2 {
            problems.push(
                "rivers.source_area_km2",
                "is not less than rivers.big_river_area_km2",
            );
        }
    }
}

/// Rivers and lakes from each continent's drainage plan.
#[derive(Debug)]
pub(crate) struct Drainage {
    enabled: bool,
    settings: Settings,
    shape: Shape,
    /// Plans by continent cell; `None` for cells without land.
    plans: Cache<[i32; 2], Option<Plan>>,
}

/// How a river shapes the columns around it.
#[derive(Debug)]
struct Shape {
    valley_slope: f64,
    valley_width: f64,
    /// Moves lake shores.
    shore: Fractal,
}

impl Drainage {
    pub(crate) fn new(config: &RiversConfig, seed: WorldSeed, sea_level: i32) -> Self {
        let f = crate::to_f32;
        Self {
            enabled: config.enabled,
            settings: Settings {
                seed: seed.derive("rivers"),
                sea_level: crate::as_f32(sea_level),
                spacing: f64::from(config.lattice_spacing_blocks),
                source_area_km2: f(config.source_area_km2),
                big_river_area_km2: f(config.big_river_area_km2),
                width: [f(config.min_width_blocks), f(config.max_width_blocks)],
                depth: [f(config.min_depth_blocks), f(config.max_depth_blocks)],
                erosion: f(config.erosion),
                max_incision: f(config.max_incision_blocks),
                waterfall_drop: f(config.waterfall_drop_blocks),
                min_lake_depth: f(config.min_lake_depth_blocks),
                min_lake_area_km2: f(config.min_lake_area_km2),
                max_breach: f(config.max_breach_blocks),
                meander: f(config.meander),
                estuary: f(config.estuary_widening),
                pool: f(config.plunge_pool_depth_blocks),
            },
            shape: Shape {
                valley_slope: config.valley_slope,
                valley_width: config.valley_width_blocks,
                shore: Fractal::new(
                    seed.derive("rivers.shore"),
                    FractalParams {
                        octaves: 3,
                        frequency: 1.0 / 96.0,
                        ..FractalParams::default()
                    },
                ),
            },
            plans: Cache::new(usize::try_from(config.cached_plans).unwrap_or(8)),
        }
    }

    fn plan(&self, cell: [i32; 2], land: &dyn Land) -> Arc<Option<Plan>> {
        self.plans
            .get_or_compute(cell, || Plan::compute(cell, land, &self.settings))
    }

    fn sea(&self) -> WaterSample {
        WaterSample {
            level: self.settings.sea_level,
            river: 0.0,
            carve: 0.0,
        }
    }
}

impl Hydrology for Drainage {
    fn sample(&self, at: &ColumnContext, ground: f32, land: &dyn Land) -> WaterSample {
        if !self.enabled {
            return self.sea();
        }
        match &*self.plan(at.continent.cell, land) {
            Some(plan) => column(plan, &self.shape, at.x, at.z, ground),
            None => self.sea(),
        }
    }

    fn water_bodies(&self, area: Bounds, land: &dyn Land, out: &mut WaterBodies) {
        if !self.enabled {
            return;
        }
        // Few cells meet in an area: they are kept on the stack, more in `others`.
        let (mut near, mut count, mut others) = ([[0; 2]; 4], 0, Vec::new());
        let steps = |a: f64, b: f64| ((b - a) / CELL_SCAN_BLOCKS).ceil().max(1.0);
        let (nx, nz) = (steps(area.x0, area.x1), steps(area.z0, area.z1));
        let mut j = 0.0;
        while j <= nz {
            let mut i = 0.0;
            while i <= nx {
                let x = area.x0 + (area.x1 - area.x0) * i / nx;
                let z = area.z0 + (area.z1 - area.z0) * j / nz;
                let cell = land.cell(x, z);
                if !near[..count].contains(&cell) && !others.contains(&cell) {
                    match near.get_mut(count) {
                        Some(slot) => {
                            *slot = cell;
                            count += 1;
                        }
                        None => others.push(cell),
                    }
                }
                i += 1.0;
            }
            j += 1.0;
        }
        for &cell in near[..count].iter().chain(&others) {
            if let Some(plan) = &*self.plan(cell, land) {
                plan.water_bodies(area, out);
            }
        }
    }
}

/// The water and carved ground of the column at `(x, z)` with `ground`, from `plan`.
fn column(plan: &Plan, shape: &Shape, x: f64, z: f64, ground: f32) -> WaterSample {
    let (i, j) = plan.locate(x, z);
    // A course runs at most this far from its upstream node, swing included.
    let longest = plan.extent();
    let reach = to_nodes((shape.valley_width + longest) / plan.spacing) + 1;
    let (width, depth) = plan.size();
    let past = |v: i32, n: usize| v < -reach || usize::try_from(v - reach).is_ok_and(|v| v >= n);
    let mut out = WaterSample {
        level: plan.sea_level(),
        river: 0.0,
        carve: 0.0,
    };
    if past(i, width) || past(j, depth) {
        return out;
    }
    let (shaped, lake) = lake_shore(plan, shape, x, z, f64::from(ground));
    if let Some(level) = lake {
        out.level = level;
    }
    // The lowest valley floor and channel bed of the reaches nearby, and the highest bank.
    let (mut valley_floor, mut bed, mut bank) = (shaped, f64::INFINITY, f64::NEG_INFINITY);
    // Valley walls rise from the water, never below the sea: they meet the ground in reach.
    let rise = (shaped - f64::from(plan.sea_level()) - 1.0).max(0.0) / shape.valley_slope;
    let widen = 1.0 + f64::from(plan.estuary());
    let sea = plan.sea_level();
    for nj in j - reach..=j + reach {
        let (first, row) = plan.row(nj, i - reach, i + reach);
        let i0 = i32::try_from(first % width.max(1)).unwrap_or(0);
        for (ni, node) in (i0..).zip(row) {
            if node.kind != Kind::River {
                continue;
            }
            let from = plan.position_at(ni, nj);
            let half = f64::from(node.width()) * 0.5 * widen;
            let near = valley(shape, half).min(3.0 * half + BANK_BLOCKS + rise) + longest;
            if (from[0] - x) * (from[0] - x) + (from[1] - z) * (from[1] - z) > near * near {
                continue;
            }
            let Some(reach) = plan.reach_at(ni, nj, *node) else {
                continue;
            };
            let Some(cut) = reach_cut(&reach, shape, x, z, shaped) else {
                continue;
            };
            out.river = out.river.max(cut.weight);
            if cut.channel {
                if cut.height < bed {
                    bed = cut.height;
                    out.level = cut.level;
                }
            } else {
                // Blended only well below the land: at a valley's edge, where another ends,
                // the ground stays continuous.
                let below = shaped - valley_floor.min(cut.height);
                valley_floor = smooth_min(valley_floor, cut.height, BLEND_BLOCKS.min(below));
                // Banks hold a river above the sea on dry land; on the sea's floor they would
                // dam its mouth off from the sea.
                if cut.bank && cut.level >= sea + MOUTH_BLOCKS && shaped > f64::from(sea) {
                    bank = bank.max(f64::from(cut.level) + 1.0);
                }
            }
        }
    }
    // Channels and banks hold the water even where the land lies lower, except in a lake.
    // Near the sea's level, the sea holds the water: channels only deepen the ground there.
    let at_sea = bed.is_finite() && out.level < sea + MOUTH_BLOCKS;
    let height = match (lake.is_some() || at_sea, bed.is_finite()) {
        (true, _) => valley_floor.min(bed),
        (false, true) => bed,
        (false, false) => valley_floor.max(bank),
    };
    out.carve = ground - crate::to_f32(height);
    out
}

/// The ground at `(x, z)` shaped by a lake nearby: a basin at least a block below its level
/// where its water stands, a shore at least a block above it around; and its level there.
/// Where the water stands follows the lake's lattice nodes, smoothly, with a ragged shore.
fn lake_shore(plan: &Plan, shape: &Shape, x: f64, z: f64, ground: f64) -> (f64, Option<f32>) {
    let (i, j) = plan.locate(x, z);
    let lake_near = (j - 1..=j + 2).any(|nj| {
        let (_, row) = plan.row(nj, i - 1, i + 2);
        row.iter().any(|n| n.kind == Kind::Lake)
    });
    if !lake_near {
        return (ground, None);
    }
    let radius = LAKE_KERNEL * plan.spacing;
    let (mut wet, mut total, mut level) = (0.0, 0.0, f32::NEG_INFINITY);
    for nj in j - 1..=j + 2 {
        for ni in i - 1..=i + 2 {
            let Some((k, node)) = plan.node(ni, nj) else {
                continue;
            };
            let [nx, nz] = plan.position(k);
            let d2 = ((nx - x) * (nx - x) + (nz - z) * (nz - z)) / (radius * radius);
            if d2 >= 1.0 {
                continue;
            }
            let weight = (1.0 - d2) * (1.0 - d2);
            total += weight;
            if node.kind == Kind::Lake {
                wet += weight;
                level = level.max(node.level);
            }
        }
    }
    if wet <= 0.0 {
        return (ground, None);
    }
    let w = wet / total + SHORE_NOISE * (shape.shore.sample2(x, z) * 2.5).clamp(-1.0, 1.0);
    let surface = f64::from(level);
    if w > 0.5 {
        let basin = surface - 1.0 - LAKE_DEPTH_BLOCKS * smoothstep(0.5, 0.9, w);
        (ground.min(basin), Some(level))
    } else {
        let shore = ground.max(surface + 1.0);
        (ground + (shore - ground) * smoothstep(0.15, 0.3, w), None)
    }
}

/// A reach's shape at a column.
struct Cut {
    /// The column's ground height as the reach carves it.
    height: f64,
    /// The river's water level beside the column.
    level: f32,
    /// Whether the column lies in the channel.
    channel: bool,
    /// Whether the column lies on the channel's bank.
    bank: bool,
    /// See [`soulgen_core::field::Field::River`].
    weight: f32,
}

/// The cut of `reach` at `(x, z)` with `ground`, `None` beyond its valley.
fn reach_cut(reach: &Reach, shape: &Shape, x: f64, z: f64, ground: f64) -> Option<Cut> {
    let widest = valley(shape, reach.reach_blocks() * 0.5);
    let course = reach.course();
    let c = reach.channel(&course, x, z, widest)?;
    let (half, distance) = (c.half_width, c.distance);
    let valley = valley(shape, half);
    if distance >= valley && c.bed.is_none() {
        return None;
    }
    let level = f64::from(c.level);
    let (height, weight) = if let Some(bed) = c.bed {
        (bed, 1.0)
    } else {
        // A flat floodplain as wide as the river on each side, then valley walls; near the
        // valley's edge the land takes over again.
        let plain = soft_ramp(distance - half - 2.0 * half, BLEND_BLOCKS);
        let wall = smooth_min(
            level + 1.0 + shape.valley_slope * plain,
            ground,
            BLEND_BLOCKS,
        );
        let fade = smoothstep(valley, 0.4 * valley, distance);
        let banks = smoothstep(3.0 * half + BANK_BLOCKS + 4.0, half, distance);
        (ground + (wall - ground) * fade, crate::to_f32(banks))
    };
    Some(Cut {
        height,
        level: c.level,
        channel: c.bed.is_some(),
        // Not around the ends: there the next reach (or the sea or a lake) takes over.
        bank: distance < half + BANK_BLOCKS && c.t > 0.0 && c.t < 1.0,
        weight,
    })
}

/// How far the valley of a river `2 half` wide reaches from its middle, in blocks.
fn valley(shape: &Shape, half: f64) -> f64 {
    shape.valley_width.max(4.0 * half + 8.0)
}

/// The smaller of `a` and `b`, rounded off where they are within `k` of each other: where
/// valleys of neighbouring reaches meet, and where valley walls meet the land, the ground
/// bends instead of creasing.
fn smooth_min(a: f64, b: f64, k: f64) -> f64 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// `v` above 0, 0 below, with the corner rounded over `k`: the floodplain's edge.
fn soft_ramp(v: f64, k: f64) -> f64 {
    if v <= -k {
        0.0
    } else if v >= k {
        v
    } else {
        (v + k) * (v + k) / (4.0 * k)
    }
}

/// 0 at `edge0`, 1 at `edge1`, smooth between (either order).
fn smoothstep(edge0: f64, edge1: f64, v: f64) -> f64 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whole lattice spacings covering `v` (small and positive).
#[expect(
    clippy::cast_possible_truncation,
    reason = "valley widths over lattice spacings are a few nodes"
)]
fn to_nodes(v: f64) -> i32 {
    v.ceil().clamp(0.0, 64.0) as i32
}

#[cfg(test)]
mod tests;
