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
//! into an estuary at the sea; where its water drops far, it falls as a waterfall into a plunge
//! pool or steps down a terraced cascade, and the valley walls step down with it. Some reaches
//! take a special [`Form`]: an island, gravel braids, an oxbow lake beside a bend, a delta
//! fanning out to the sea. Beside the drainage, [`basins`] hold ponds, tarns, kettle lakes and
//! crater lakes at their own levels.

mod basins;
mod plan;

use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::cache::Cache;
use soulgen_core::course::Course;
use soulgen_core::role::{
    Bounds, ColumnContext, Form, Hydrology, Land, Reach, WaterBodies, WaterSample,
};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::outline::Lobes;
use soulgen_noise::{Fractal, FractalParams};

use basins::Basins;
pub use basins::LakesConfig;
use plan::{Forms, Kind, Plan, Settings};

/// Steps of the scan for continent cells in an area, blocks: cells are far larger.
const CELL_SCAN_BLOCKS: f64 = 1024.0;
/// Radius of the lattice nodes' influence on where a lake's water stands, in spacings.
const LAKE_KERNEL: f64 = 1.5;
/// How much the shore noise moves a lake's shore, as a share of the nodes' influence.
const SHORE_NOISE: f64 = 0.12;
/// How much deeper a lake gets towards its middle than at its shore, at least, in blocks.
const LAKE_DEPTH_BLOCKS: f64 = 4.0;
/// How steeply land higher than a lake falls to its shore, in blocks per block: a bank cut
/// in rough steps instead of a sheer wall along the shore.
const LAKE_BANK_SLOPE: f64 = 1.3;
/// Height of the steps of a lake's bank cut, in blocks.
const LAKE_BANK_STEP: f64 = 7.0;
/// How far above the sea a river's level lies where the sea holds its water, blocks: there
/// neither banks nor channel floors raise the ground, so mouths open into the sea.
const MOUTH_BLOCKS: f32 = 1.5;
/// Width over which valley shapes blend into each other and into the land, blocks.
const BLEND_BLOCKS: f64 = 6.0;
/// Width of the raised bank beside a channel, blocks: holds the water where the land beside
/// the river lies lower than its level.
const BANK_BLOCKS: f64 = 2.0;
/// How strongly the rim noise bends the falloff of [`soulgen_core::field::Field::River`]
/// between a channel's edge and the reach's outer rim: the river's biome reaches from about a
/// third to four fifths of the way out, so its edge winds and frays instead of tracing a strip
/// parallel to the river, or a disc around a river's end.
const RIM_WARP: f64 = 0.9;
/// River width from which reaches may take a form shaping land beyond their valley (oxbow lakes
/// and deltas), and how far that reaches from their upstream node, blocks.
const FORM_WIDTH: f32 = 5.0;
const FORM_BLOCKS: f64 = 200.0;
/// A delta: where along its reach it begins (`0..1`), how far it fans out as a share of the
/// reach's length, its half angle, and the width of its edge, blocks.
const DELTA_APEX: f64 = 0.3;
const DELTA_LENGTH: f64 = 2.2;
const DELTA_SPREAD: f64 = 0.65;
const DELTA_EDGE: f64 = 16.0;
/// How far a delta's sides bulge and dent, as a share of its width.
const DELTA_RAGGED: f64 = 0.15;
/// How far an oxbow lake's bend wanders in and out, as a share of its radius.
const OXBOW_LOBES: f64 = 0.2;
/// How far below a river's water the land beside its channel may lie, blocks: lower, the river
/// would run raised above the land between walls, so its water falls before.
const PERCH_BLOCKS: f64 = 2.0;
/// Spacing of the samples along a reach where the land beside it is checked, blocks.
const PERCH_STEP_BLOCKS: f64 = 3.0;

/// The fewest plans kept, whatever [`RiversConfig::cached_plans`] says: worlds pinned with the
/// former default of 8 would compute every plan of their start dozens of times.
const MIN_PLANS: usize = 64;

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
        /// Share of waterfalls dropping at least two steps that step down as terraced cascades,
        /// a pool below each fall, `0..=1`.
        pub cascades: f64 = 0.6, 0.0..=1.0;
        /// Height of each fall of a terraced cascade, in blocks.
        pub cascade_step_blocks: f64 = 4.0, 2.0..=32.0;
        /// Share of streams joining a much bigger river that keep their height: hanging valleys
        /// whose water falls into the main valley, `0..=1`.
        pub hanging_valleys: f64 = 0.4, 0.0..=1.0;
        /// Share of calm reaches of wide rivers that flow around an island, `0..=1`.
        pub river_islands: f64 = 0.2, 0.0..=1.0;
        /// Share of stretches of rivers on moderate slopes (below mountains) that braid into
        /// channels between gravel bars, `0..=1`.
        pub braided: f64 = 0.25, 0.0..=1.0;
        /// Share of wide meander bends with an oxbow lake beside them, `0..=1`.
        pub oxbows: f64 = 0.35, 0.0..=1.0;
        /// Share of big rivers reaching the sea over low land that fan out into a delta, `0..=1`.
        pub deltas: f64 = 0.7, 0.0..=1.0;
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
        /// Drainage plans of continents kept in memory, about 25 KiB each. At least 64 are kept: a
        /// new world's start asks for about 50, and plans thrown away are computed again.
        pub cached_plans: u32 = 64, 1..=1024;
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
    basins: Basins,
}

/// How a river shapes the columns around it.
#[derive(Debug)]
struct Shape {
    valley_slope: f64,
    valley_width: f64,
    /// Moves lake shores.
    shore: Fractal,
    /// Spurs and gullies in the banks of lakes cut into higher land.
    banks: Fractal,
    /// Bends the outline of the land a river claims ([`RIM_WARP`]).
    rim: Fractal,
}

impl Drainage {
    pub(crate) fn new(
        config: &RiversConfig,
        lakes: &LakesConfig,
        seed: WorldSeed,
        sea_level: i32,
    ) -> Self {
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
                valley_slope: f(config.valley_slope),
                forms: Forms {
                    cascade_step: f(config.cascade_step_blocks),
                    cascades: f(config.cascades),
                    hanging_valleys: f(config.hanging_valleys),
                    islands: f(config.river_islands),
                    braided: f(config.braided),
                    oxbows: f(config.oxbows),
                    deltas: f(config.deltas),
                },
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
                banks: Fractal::new(
                    seed.derive("rivers.banks"),
                    FractalParams {
                        octaves: 3,
                        frequency: 1.0 / 20.0,
                        ..FractalParams::default()
                    },
                ),
                rim: Fractal::new(
                    seed.derive("rivers.rim"),
                    FractalParams {
                        octaves: 3,
                        frequency: 1.0 / 48.0,
                        ..FractalParams::default()
                    },
                ),
            },
            plans: Cache::unsharded(
                usize::try_from(config.cached_plans).map_or(MIN_PLANS, |n| n.max(MIN_PLANS)),
            ),
            basins: Basins::new(lakes, seed, sea_level),
        }
    }

    fn plan(&self, cell: [i32; 2], land: &dyn Land) -> Arc<Option<Plan>> {
        self.plans.get_or_compute(cell, || {
            let mut plan = Plan::compute(cell, land, &self.settings)?;
            settle_falls(&mut plan, &self.shape, land);
            Some(plan)
        })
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
            Some(plan) => {
                let mut out = column(plan, &self.shape, at.x, at.z, ground);
                self.basins.shape(at, ground, plan, land, &mut out);
                out
            }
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
    let outside = past(i, width) || past(j, depth);
    // Where the last reaches of rivers run on to the open sea.
    let mouths = plan.mouths().iter().filter(|mouth| {
        let half = mouth.reach.reach_blocks() * 0.5;
        mouth
            .course
            .bounds
            .grown(valley(shape, half))
            .contains(x, z)
    });
    if outside && mouths.clone().next().is_none() {
        return out;
    }
    let (shaped, lake) = lake_shore(plan, shape, x, z, f64::from(ground));
    if let Some(level) = lake {
        out.level = level;
    }
    let at = Spot {
        x,
        z,
        shaped,
        sea: plan.sea_level(),
    };
    let mut cuts = Cuts {
        valley_floor: shaped,
        bed: f64::INFINITY,
        bank: f64::NEG_INFINITY,
        beside: None,
        built: f64::NEG_INFINITY,
    };
    // Valley walls rise from the water, never below the sea: they meet the ground in reach.
    let rise = (shaped - f64::from(plan.sea_level()) - 1.0).max(0.0) / shape.valley_slope;
    let near = |half: f64| valley(shape, half).min(3.0 * half + BANK_BLOCKS + rise);
    let widen = 1.0 + f64::from(plan.estuary());
    let sea = plan.sea_level();
    for nj in j - reach..=j + reach {
        for (ni, node) in plan.row(nj, i - reach, i + reach) {
            if node.kind != Kind::River {
                continue;
            }
            let from = plan.position_at(ni, nj);
            let near = near(f64::from(node.width()) * 0.5 * widen) + longest;
            let far = if node.width() >= FORM_WIDTH {
                near.max(FORM_BLOCKS + longest)
            } else {
                near
            };
            let d2 = (from[0] - x) * (from[0] - x) + (from[1] - z) * (from[1] - z);
            if d2 > far * far {
                continue;
            }
            let Some(reach) = plan.reach_at(ni, nj, node) else {
                continue;
            };
            cuts.add_form(&reach, at);
            if d2 <= near * near {
                cuts.add(&reach, &reach.course(), shape, at, &mut out);
            }
        }
    }
    for mouth in mouths {
        let half = mouth.reach.reach_blocks() * 0.5;
        if mouth.course.bounds.grown(near(half)).contains(x, z) {
            cuts.add(&mouth.reach, &mouth.course, shape, at, &mut out);
        }
    }
    let Cuts {
        valley_floor,
        bed,
        bank,
        beside,
        built,
    } = cuts;
    // Channels and banks hold the water even where the land lies lower, except in a lake.
    // Near the sea's level, the sea holds the water: channels only deepen the ground there.
    let at_sea = bed.is_finite() && out.level < sea + MOUTH_BLOCKS;
    let mut height = match (lake.is_some() || at_sea, bed.is_finite()) {
        (true, _) => valley_floor.min(bed),
        (false, true) => bed,
        (false, false) => valley_floor.max(bank),
    };
    // Deltas build land out into the sea; oxbow lakes lie beside the rivers, below their banks.
    if !bed.is_finite() && !bank.is_finite() && lake.is_none() {
        height = height.max(built);
        if let Some((floor, level)) = beside {
            height = height.min(floor);
            out.level = level;
        }
    }
    out.carve = ground - crate::to_f32(height);
    out
}

/// A column the reaches near it carve: its ground as lakes shaped it, and the sea's level.
#[derive(Debug, Clone, Copy)]
struct Spot {
    x: f64,
    z: f64,
    shaped: f64,
    sea: f32,
}

/// What the reaches near a column carve there.
struct Cuts {
    /// The lowest valley floor and channel bed, and the highest bank.
    valley_floor: f64,
    bed: f64,
    bank: f64,
    /// The water of oxbow lakes: their floor and level.
    beside: Option<(f64, f32)>,
    /// The highest ground a delta builds out into the sea.
    built: f64,
}

impl Cuts {
    /// Adds the land and water the form of `reach` shapes beside its valley at the column `at`.
    fn add_form(&mut self, reach: &Reach, at: Spot) {
        let Spot { x, z, shaped, sea } = at;
        match reach.form {
            Form::Oxbow => {
                if let Some((ground, water)) = oxbow(reach, x, z, shaped) {
                    self.valley_floor = self.valley_floor.min(ground);
                    if let Some((floor, level)) = water
                        && self.beside.is_none_or(|(f, _)| floor < f)
                    {
                        self.beside = Some((floor, level));
                    }
                }
            }
            Form::Delta => match delta(reach, sea, x, z, shaped) {
                Some(ground) if ground > shaped => self.built = self.built.max(ground),
                Some(ground) => self.valley_floor = self.valley_floor.min(ground),
                None => {}
            },
            Form::Plain | Form::Island | Form::Braided => {}
        }
    }

    /// Adds what `reach` along `course` carves at the column `at`; `out` gets its
    /// weight and, in its channel, its level.
    fn add(
        &mut self,
        reach: &Reach,
        course: &Course,
        shape: &Shape,
        at: Spot,
        out: &mut WaterSample,
    ) {
        let Some(cut) = reach_cut(reach, course, shape, [at.x, at.z], at.shaped) else {
            return;
        };
        out.river = out.river.max(cut.weight);
        if cut.channel {
            if cut.height < self.bed {
                self.bed = cut.height;
                out.level = cut.level;
            }
            return;
        }
        // Blended only well below the land: at a valley's edge, where another ends, the ground
        // stays continuous.
        let below = at.shaped - self.valley_floor.min(cut.height);
        self.valley_floor = smooth_min(self.valley_floor, cut.height, BLEND_BLOCKS.min(below));
        // Banks hold a river above the sea on dry land; on the sea's floor they would dam its
        // mouth off from the sea.
        if cut.bank && cut.level >= at.sea + MOUTH_BLOCKS && at.shaped > f64::from(at.sea) {
            self.bank = self.bank.max(f64::from(cut.level) + 1.0);
        }
    }
}

/// Moves each waterfall of `plan` upstream to where the land beside its river, as the rivers
/// around carve it, first drops below the water above the fall: into the valley of the river it
/// joins (whose floodplain the plan only estimates), past a dip between the lattice's nodes. So
/// no river runs raised above the land on walls of rock: its water falls over the edge where
/// the land drops. A terraced cascade whose upper steps would still run raised drops in fewer
/// falls.
fn settle_falls(plan: &mut Plan, shape: &Shape, land: &dyn Land) {
    let (_, depth) = plan.size();
    let mut settled = Vec::new();
    for j in (0..).take(depth) {
        for (i, node) in plan.row(j, 0, i32::MAX) {
            if node.kind != Kind::River || node.fall().is_none() {
                continue;
            }
            let Some(reach) = plan.reach_at(i, j, node) else {
                continue;
            };
            if let Some((at, steps)) = settled_fall(plan, shape, land, &reach) {
                settled.push(((i, j), at, steps));
            }
        }
    }
    for (node, at, steps) in settled {
        plan.settle_fall(node, at, steps);
    }
}

/// Where the first waterfall of `reach` in `plan` lies and in how many falls it drops, if it
/// must move: see [`settle_falls`].
fn settled_fall(plan: &Plan, shape: &Shape, land: &dyn Land, reach: &Reach) -> Option<(f32, u8)> {
    let first = reach.fall?;
    let (dx, dz) = (reach.to[0] - reach.from[0], reach.to[1] - reach.from[1]);
    let length = (dx * dx + dz * dz).sqrt();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few dozen samples"
    )]
    let n = (length / PERCH_STEP_BLOCKS).ceil().clamp(4.0, 64.0) as u32;
    let at = |s: u32| f64::from(s) / f64::from(n);
    // Per sample, how high the land or water beside the channel holds the river's water: the
    // lower of both sides.
    let mut holds = [f64::INFINITY; 64];
    for (s, hold) in (0..n).zip(holds.iter_mut()) {
        let t = at(s);
        let ([ax, az], [bx, bz]) = (reach.point((t - 0.01).max(0.0)), reach.point(t + 0.01));
        let (tx, tz) = (bx - ax, bz - az);
        let norm = (tx * tx + tz * tz).sqrt().max(1e-9);
        let [px, pz] = reach.point(t);
        let off = reach.width_at(t) * 0.5 + BANK_BLOCKS + 1.0;
        for side in [-1.0, 1.0] {
            let (x, z) = (px - tz / norm * off * side, pz + tx / norm * off * side);
            let ground = land.column(x, z).1;
            let beside = column(plan, shape, x, z, ground);
            let height = f64::from(ground - beside.carve);
            *hold = hold.min(height.max(f64::from(beside.level)));
        }
    }
    let raised = |r: &Reach| {
        (0..n)
            .zip(holds)
            .find(|&(s, hold)| hold < f64::from(r.level_at(at(s))) - PERCH_BLOCKS)
    };
    raised(reach)?;
    // The water falls before the first sample where the land beside lies below its upper level.
    let top = f64::from(reach.level[0]) - PERCH_BLOCKS;
    let moved = (0..n)
        .zip(holds)
        .find(|&(_, hold)| hold < top)
        .map_or(first, |(s, _)| {
            crate::to_f32(at(s.saturating_sub(1))).min(first)
        });
    let mut settled = *reach;
    settled.fall = Some(moved);
    for steps in (1..=reach.steps).rev() {
        settled.steps = steps;
        if raised(&settled).is_none() {
            break;
        }
    }
    Some((moved, settled.steps))
}

/// The land beside oxbow `reach` at `(x, z)` with `ground`: lowered to a flat floodplain around
/// a crescent lake on the outside of its bend, the meander the river has cut off. `None` far
/// from it; else the ground and, in the lake, its floor and level.
fn oxbow(reach: &Reach, x: f64, z: f64, ground: f64) -> Option<(f64, Option<(f64, f32)>)> {
    let (dx, dz) = (reach.to[0] - reach.from[0], reach.to[1] - reach.from[1]);
    let length = (dx * dx + dz * dz).sqrt();
    if length <= 0.0 {
        return None;
    }
    // Outwards from the bend: to the side the course swings to.
    let side = f64::from(reach.meander.signum());
    let normal = [dz / length * side, -dx / length * side];
    let width = reach.width_at(0.5);
    let radius = (1.5 * width + 8.0).clamp(14.0, 40.0);
    let thick = (0.8 * width).clamp(8.0, 12.0);
    let apex = reach.point(0.5);
    let off = 1.5 * width + BANK_BLOCKS + 6.0 + radius + 0.5 * thick;
    let center = [apex[0] + normal[0] * off, apex[1] + normal[1] * off];
    let (vx, vz) = (x - center[0], z - center[1]);
    let d = (vx * vx + vz * vz).sqrt();
    // The meander was no circle: its bend and the floodplain around it wander in and out.
    if d >= radius * (1.0 + OXBOW_LOBES) + 0.5 * thick + 12.0 {
        return None;
    }
    let seed = reach.seed();
    let radius = radius * (1.0 + OXBOW_LOBES * Lobes::new(seed, 1, 3).towards(vx, vz));
    let thick = thick * (0.8 + 0.2 * Lobes::new(!seed, 2, 4).towards(vx, vz));
    let outer = radius + 0.5 * thick + 12.0;
    if d >= outer {
        return None;
    }
    let level = reach.level_at(0.5);
    let flat = shore(level);
    let ground = ground + (ground.min(flat) - ground) * smoothstep(outer, outer - 10.0, d);
    // The crescent opens towards the river, where the river cut through its neck.
    let facing = if d > 0.0 {
        -(vx * normal[0] + vz * normal[1]) / d
    } else {
        1.0
    };
    let half = 0.5 * thick * smoothstep(0.55, 0.2, facing);
    let r = (d - radius).abs();
    let water = (r < half).then(|| {
        let depth = (0.5 * f64::from(reach.depth) + 1.0).clamp(2.0, 4.0);
        let s = r / half;
        (f64::from(level) - 1.0 - depth * (1.0 - s * s), level)
    });
    Some((ground, water))
}

/// The land of delta `reach` at `(x, z)` with `ground` (the sea at `sea`): levelled just above
/// the sea in a fan from the reach out into the shallow sea, through which its arms and its outlet
/// ([`plan::Mouth`]) run; `None` outside the fan.
fn delta(reach: &Reach, sea: f32, x: f64, z: f64, ground: f64) -> Option<f64> {
    let (dx, dz) = (reach.to[0] - reach.from[0], reach.to[1] - reach.from[1]);
    let length = (dx * dx + dz * dz).sqrt();
    if length <= 0.0 {
        return None;
    }
    let [ax, az] = reach.point(DELTA_APEX);
    let (ux, uz) = (dx / length, dz / length);
    let (rx, rz) = (x - ax, z - az);
    let u = rx * ux + rz * uz;
    let v = rx * uz - rz * ux;
    let extent = DELTA_LENGTH * length;
    if u <= 0.0 || u >= extent {
        return None;
    }
    let half = 0.5 * f64::from(reach.width[0]);
    // Each side of the fan bulges and dents on its own, not along a ruler.
    let seed = reach.seed();
    let side = if v < 0.0 { 1 } else { 2 };
    let fan = (u * DELTA_SPREAD.tan() + half) * (1.0 + DELTA_RAGGED * wander(seed ^ side, u));
    if v.abs() >= fan + DELTA_EDGE {
        return None;
    }
    let sea64 = f64::from(sea);
    let w = smoothstep(fan + DELTA_EDGE, fan, v.abs())
        * smoothstep(0.0, 0.2 * extent, u)
        * smoothstep(extent, 0.8 * extent, u);
    // Low land is levelled just above the sea, and the shallow sea before it filled up to there:
    // the delta grows out into the sea, not where it is deep.
    let shelf = smoothstep(sea64 - 14.0, sea64 - 4.0, ground);
    Some(ground + (sea64 + 1.0 - ground) * w * shelf.max(f64::from(ground > sea64 + 1.0)))
}

/// A wandering value along `u` (blocks) drawn from `seed`, about `-1..=1`: two waves of
/// unrelated lengths, so it never repeats evenly.
fn wander(seed: u64, u: f64) -> f64 {
    let phase = |k: u64| {
        soulgen_noise::hash::unit(soulgen_noise::hash::mix64(seed ^ k)) * std::f64::consts::TAU
    };
    0.6 * (u / 23.0 + phase(1)).sin() + 0.4 * (u / 9.7 + phase(2)).sin()
}

/// The ground at `(x, z)` shaped by the lakes nearby: a basin at least a block below its level
/// where a lake's water stands, a shore at least a block above it around, higher land falling to
/// it in a rough, stepped bank; and the level of the water there. Where the water stands follows
/// each lake's lattice nodes, smoothly, with a ragged shore. Lakes at different levels near each
/// other each keep their own water: a higher lake never stands over a lower one's nodes, its
/// shore holds it above the land between them.
fn lake_shore(plan: &Plan, shape: &Shape, x: f64, z: f64, ground: f64) -> (f64, Option<f32>) {
    let (i, j) = plan.locate(x, z);
    let lake_near = (j - 1..=j + 2).any(|nj| {
        plan.row(nj, i - 1, i + 2)
            .any(|(_, n)| n.kind == Kind::Lake)
    });
    if !lake_near {
        return (ground, None);
    }
    let radius = LAKE_KERNEL * plan.spacing;
    // The weight of each lake's nodes nearby, by level (a lake's nodes share its level).
    let mut lakes = [(f32::NEG_INFINITY, 0.0); 16];
    let (mut count, mut total) = (0, 0.0);
    for nj in j - 1..=j + 2 {
        for ni in i - 1..=i + 2 {
            let Some(node) = plan.node(ni, nj) else {
                continue;
            };
            let [nx, nz] = plan.position_at(ni, nj);
            let d2 = ((nx - x) * (nx - x) + (nz - z) * (nz - z)) / (radius * radius);
            if d2 >= 1.0 {
                continue;
            }
            let weight = (1.0 - d2) * (1.0 - d2);
            total += weight;
            if node.kind == Kind::Lake {
                let same = |l: &&mut (f32, f64)| l.0.to_bits() == node.level.to_bits();
                if let Some((_, wet)) = lakes[..count].iter_mut().find(same) {
                    *wet += weight;
                } else {
                    lakes[count] = (node.level, weight);
                    count += 1;
                }
            }
        }
    }
    let lakes = &mut lakes[..count];
    if lakes.is_empty() {
        return (ground, None);
    }
    let noise = SHORE_NOISE * (shape.shore.sample2(x, z) * 2.5).clamp(-1.0, 1.0);
    // The water of the lake the column lies most inside of.
    let (level, wet) =
        lakes.iter().copied().fold(
            (f32::NEG_INFINITY, 0.0),
            |a, l| if l.1 > a.1 { l } else { a },
        );
    let w = wet / total + noise;
    if w > 0.5 {
        let basin = f64::from(level) - 1.0 - LAKE_DEPTH_BLOCKS * smoothstep(0.5, 0.9, w);
        return (ground.min(basin), Some(level));
    }
    // Beside the water, each lake's shore and bank in turn, the higher lakes' last: their shores
    // hold their water above the lower lakes' banks.
    lakes.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let shore = lakes.iter().fold(ground, |ground, &(level, wet)| {
        lake_bank(
            plan,
            shape,
            (x, z),
            ground,
            f64::from(level),
            wet / total + noise,
        )
    });
    (shore, None)
}

/// The ground at `(x, z)` beside a lake with its surface at `surface`, `w` how much its nodes
/// weigh there (below 0.5 outside its water): a shore at least a block above it, higher land
/// falling to it in a rough, stepped bank.
fn lake_bank(
    plan: &Plan,
    shape: &Shape,
    (x, z): (f64, f64),
    ground: f64,
    surface: f64,
    w: f64,
) -> f64 {
    let shore = ground.max(surface + 1.0);
    let ground = ground + (shore - ground) * smoothstep(0.15, 0.3, w);
    // About the distance from the shore, in blocks: `w` falls from 0.5 at the shore to 0
    // about a spacing beyond it, where the lake's reach ends; spurs and gullies vary it.
    let rough = (shape.banks.sample2(x, z) * 2.0).clamp(-1.0, 1.0);
    let w = w.max(0.0);
    let beyond = plan.spacing * (0.5 - w) / (0.2 + 1.6 * w) * (1.0 + 0.4 * rough);
    let rise = LAKE_BANK_SLOPE * beyond / LAKE_BANK_STEP;
    let steps = rise.floor() + smoothstep(0.5, 1.0, rise.fract());
    ground.min(surface + 1.0 + LAKE_BANK_STEP * steps)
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

/// The cut of `reach` along `course` at `(x, z)` with `ground`, `None` beyond its valley.
fn reach_cut(
    reach: &Reach,
    course: &Course,
    shape: &Shape,
    [x, z]: [f64; 2],
    ground: f64,
) -> Option<Cut> {
    let widest = valley(shape, reach.reach_blocks() * 0.5);
    let c = reach.channel(course, x, z, widest)?;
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
        // From the channel's edge (0) to the outer rim (1), bent by noise but fixed at both
        // ends, so the weight stays continuous and ends where it did.
        let outer = 3.0 * half + BANK_BLOCKS + 4.0;
        let u = ((distance - half) / (outer - half)).clamp(0.0, 1.0);
        let n = (2.0 * shape.rim.sample2(x, z)).clamp(-1.0, 1.0);
        let banks = 1.0 - smoothstep(0.0, 1.0, u.powf((RIM_WARP * n).exp()));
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

/// Ground height of a shore beside still water at `level`: its top block lies level with the
/// water's top block, so reeds and other plants that need water beside their soil grow there.
fn shore(level: f32) -> f64 {
    f64::from(level).floor() - 0.5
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
