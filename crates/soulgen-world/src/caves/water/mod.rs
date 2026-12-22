//! Underground water (`docs/design/caves.md`, C9–C11): the shapes of underground lakes and
//! rivers. The surface step fills their pools and seals them ([`crate::cave_water`]).
//!
//! - **Underground lakes**: halls whose floor sinks into a ragged basin holding a still lake
//!   2 or more blocks below its lowest rim, now and then with an island; the hall's columns
//!   stand in the water, its bridge spans it. A share of the great halls holds such a lake
//!   too ([`hall_lake`]).
//! - **Falls**: now and then a narrow fall pours from the roof into a lake, and at a river's
//!   spring.
//! - **Underground rivers** ([`river`]): galleries whose water steps down from reach to reach
//!   with small falls, banks to walk on; in karst some begin under a ponor beside a surface
//!   river or leave through a resurgence on a valley side.
//!
//! Every lake and river gets an approach up to a walk-in mouth, as the great halls do.

mod river;

use std::f64::consts::TAU;
use std::sync::Arc;

use soulgen_core::cave::{
    CaveKind, CaveLayer, CaveTier, Cavern, CavernShape, Character, Fall, Opening, ProvinceMix,
};
use soulgen_core::field::{ColumnSample, WorldModel};

use super::caverns::{
    Box3, HallVariant, Part, ROCK, Shaft, Shape, Site, approach_on, between, build_hall, ground,
    river_at, shape, sub, unit, whole,
};
use super::highlights::{Basin, Lake, main_hall};
use super::kinds::{self, Profile};
use river::River;

/// How far an approach, an outlet or a ponor reaches beyond a cavern's radius.
const APPROACH_REACH: i32 = 400;
/// The share of great halls whose floor holds a lake.
pub(in crate::caves) const HALL_LAKES: f64 = 0.25;
/// The share of lakes with an island.
const ISLANDS: f64 = 0.3;
/// The share of rivers in karst beginning under a ponor, and leaving through a resurgence.
const PONORS: f64 = 0.4;
const RESURGENCES: f64 = 0.5;
/// The share of rivers rising under a fall from the roof.
const SPRING_FALLS: f64 = 0.6;
/// Blocks a river's gallery needs below the ceiling limit of the ground above it.
const RIVER_ROOM: f64 = 13.0;
/// Points before a resurgence's outlet whose rock may thin out towards the valley.
const OUTLET_POINTS: usize = 3;
/// Headings a river tries.
const HEADINGS: u32 = 6;
/// How far below the sea a river's first reach may lie: the upper caves.
const RIVER_DEPTH: f64 = 90.0;

/// What a kind's cavern is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    Lake,
    River,
}

/// One kind of underground water: its profile in the plan and its body.
#[derive(Debug)]
pub(in crate::caves) struct WaterKind {
    profile: Profile,
    body: Body,
}

/// C9.
pub(in crate::caves) const UNDERGROUND_LAKES: WaterKind = WaterKind {
    profile: kinds::UNDERGROUND_LAKES,
    body: Body::Lake,
};
/// C10.
pub(in crate::caves) const UNDERGROUND_RIVERS: WaterKind = WaterKind {
    profile: kinds::UNDERGROUND_RIVERS,
    body: Body::River,
};

impl CaveKind for WaterKind {
    fn name(&self) -> &str {
        self.profile.name()
    }

    fn tier(&self) -> CaveTier {
        self.profile.tier()
    }

    fn fantasy(&self) -> bool {
        self.profile.fantasy()
    }

    fn sizes(&self) -> (i32, i32) {
        self.profile.sizes()
    }

    fn layers(&self) -> &[CaveLayer] {
        self.profile.layers()
    }

    fn weight(&self, mix: &ProvinceMix, column: &ColumnSample, landform: Option<&str>) -> f64 {
        self.profile.weight(mix, column, landform)
    }

    fn extent(&self, size: i32) -> (i32, i32) {
        self.profile.extent(size)
    }

    fn reach(&self) -> i32 {
        APPROACH_REACH
    }

    fn build(&self, cavern: &Cavern, model: &dyn WorldModel) -> Option<Arc<dyn CavernShape>> {
        match self.body {
            Body::Lake => lake(cavern, model).map(|l| Arc::new(l) as Arc<dyn CavernShape>),
            Body::River => river(cavern, model).map(|r| Arc::new(r) as Arc<dyn CavernShape>),
        }
    }
}

/// An underground lake: a hall about a third wider than its lake.
fn lake(cavern: &Cavern, model: &dyn WorldModel) -> Option<Lake> {
    let seed = cavern.seed;
    let share = between(seed, 1, 0.55, 0.8);
    let site = Site {
        x: f64::from(cavern.x),
        z: f64::from(cavern.z),
        y: f64::from(cavern.y),
        size: (f64::from(cavern.size) / share).clamp(40.0, 160.0),
        seed: sub(seed, 2),
    };
    let variant = match whole(between(seed, 3, 0.0, 2.99)) {
        0 => HallVariant::Plain,
        1 => HallVariant::Columns,
        _ => HallVariant::Bridge,
    };
    let shape = build_hall(&site, model, Some(variant))?;
    lake_in(shape, share - 0.05, share + 0.05, seed).ok()
}

/// A lake between `low` and `high` of the width of `shape`'s hall across, drawn from `seed`;
/// the shape back where its floor does not close around one.
pub(in crate::caves) fn lake_in(
    shape: Shape,
    low: f64,
    high: f64,
    seed: u64,
) -> Result<Lake, Shape> {
    let Some(mut basin) = main_hall(&shape)
        .and_then(|h| Basin::new(h, low, high, sub(seed, 4)))
        .map(Basin::deeper)
    else {
        return Err(shape);
    };
    if unit(seed, 5) < ISLANDS {
        basin = basin.with_island();
    }
    let falls = roof_falls(&basin, seed);
    Ok(Lake::water(shape, basin, falls))
}

/// None, one or two falls from the roof into the lake of `basin`, where it is 2 or more deep.
fn roof_falls(basin: &Basin, seed: u64) -> Vec<Fall> {
    let u = unit(seed, 6);
    let want = if u < 0.4 {
        0
    } else if u < 0.85 {
        1
    } else {
        2
    };
    falls_into(basin, want, seed)
}

/// Up to `want` falls from the roof into the lake of `basin`, where it is 2 or more deep.
pub(in crate::caves) fn falls_into(basin: &Basin, want: usize, seed: u64) -> Vec<Fall> {
    let mut out = Vec::with_capacity(want);
    let tries = u64::try_from(want).map_or(12, |w| (4 * w).max(12));
    for k in 0..tries {
        if out.len() >= want {
            break;
        }
        let s = sub(seed, 0xfa0 + k);
        let (x, z) = basin.at(TAU * unit(s, 1), between(s, 2, 0.1, 0.65));
        if basin.pool(x, z).is_some_and(|(b, l)| l - b >= 2.0) {
            out.push(Fall {
                x: block(x),
                z: block(z),
            });
        }
    }
    out
}

/// An underground river with its approach, and in karst now and then a ponor and a
/// resurgence.
fn river(cavern: &Cavern, model: &dyn WorldModel) -> Option<RiverCave> {
    let seed = cavern.seed;
    let length = f64::from(cavern.size);
    let angle = f64::from(cavern.angle);
    let karst = cavern.character == Character::Karst;
    let (x, z) = (f64::from(cavern.x), f64::from(cavern.z));
    // A few headings, the one keeping the most rock above it first.
    let mut lines: Vec<(f64, Vec<[f64; 2]>)> = (0..HEADINGS)
        .map(|k| {
            let a = angle + TAU * f64::from(k) / f64::from(HEADINGS);
            let start = [x - a.cos() * length / 2.0, z - a.sin() * length / 2.0];
            let line = river::line(start, a, length, sub(seed, 11));
            let limit = line
                .iter()
                .step_by(2)
                .map(|p| ground(model, p[0], p[1]).2)
                .fold(f64::INFINITY, f64::min);
            (limit, line)
        })
        .collect();
    lines.sort_by(|a, b| b.0.total_cmp(&a.0));
    // A ponor: the first heading whose spring lies near a surface river starts under it.
    let mut ponor = None;
    if karst && unit(seed, 10) < PONORS {
        for (_, line) in &lines {
            if let Some(p) = ponor_near(line[0], model, seed) {
                let heading = (line[1][1] - line[0][1]).atan2(line[1][0] - line[0][0]);
                ponor = Some(p);
                lines = vec![(0.0, river::line(p, heading, length, sub(seed, 11)))];
                break;
            }
        }
    }
    // A resurgence: the first heading leading out to a valley side, else the first heading.
    let resurgence = karst && unit(seed, 13) < RESURGENCES;
    let settled = lines
        .iter()
        .filter(|_| resurgence)
        .find_map(|(_, line)| resurge(line, model, seed));
    let (level, line, wet, outlet) = if let Some((level, line, wet)) = settled {
        (level, line, wet, true)
    } else {
        let line = lines.into_iter().next()?.1;
        let limit = line
            .iter()
            .map(|p| ground(model, p[0], p[1]).2)
            .fold(f64::INFINITY, f64::min);
        let level = (limit - RIVER_ROOM).min(f64::from(cavern.y)).floor();
        let wet = line.len();
        (level, line, wet, false)
    };
    if level < f64::from(model.sea_level()) - RIVER_DEPTH {
        return None;
    }
    let river = River::new(&line, wet, level, sub(seed, 12))?;
    let mut parts = Vec::new();
    // An approach from the middle, else from the spring or the end.
    let approach = river
        .landings()
        .into_iter()
        .find_map(|(at, level)| approach_on(at, 6.0, level + 1.0, model, sub(seed, 14)));
    match approach {
        Some(p) => parts.push(Part::Passage(p)),
        None if !outlet => return None,
        None => {}
    }
    let mut falls = Vec::new();
    let spring = river.spring();
    if let Some([px, pz]) = ponor {
        let top = ground(model, px, pz).0;
        parts.push(Part::Shaft(Shaft::new(
            [px, pz],
            [level - 2.0, top + 8.0],
            between(seed, 15, 2.5, 4.0),
            0.0,
            sub(seed, 16),
        )));
    } else if unit(seed, 17) < SPRING_FALLS {
        falls.push(Fall {
            x: block(spring[0]),
            z: block(spring[1]),
        });
    }
    let shape = (!parts.is_empty()).then(|| shape(parts, model));
    Some(RiverCave {
        bounds: shape
            .as_ref()
            .map_or(river.bounds(), |s| s.bounds().union(&river.bounds())),
        shape,
        river,
        falls,
    })
}

/// `line` led on to a valley side its last reach runs out to, standing a few blocks below the
/// ground there: the first reach's level, the longer line and its points with water. `None`
/// where no valley lies ahead or the rock above the river would not hold.
fn resurge(
    line: &[[f64; 2]],
    model: &dyn WorldModel,
    seed: u64,
) -> Option<(f64, Vec<[f64; 2]>, usize)> {
    let (out, end) = river::outlet(line, &mut |x, z| {
        let (height, dry, _) = ground(model, x, z);
        (height, dry)
    })?;
    let mut longer = line.to_vec();
    longer.extend(out);
    let wet = longer.len() - 1;
    let drop = -River::new(&longer, wet, 0.0, sub(seed, 12))?.end_level();
    let level = (end + drop).floor();
    // The rock thins out only over the last stretch before the valley.
    let holds = line
        .iter()
        .take(line.len().saturating_sub(OUTLET_POINTS))
        .all(|p| level + RIVER_ROOM <= ground(model, p[0], p[1]).2);
    holds.then_some((level, longer, wet))
}

/// A dry column beside a surface river within about 90 blocks of `start`, where a ponor opens.
fn ponor_near(start: [f64; 2], model: &dyn WorldModel, seed: u64) -> Option<[f64; 2]> {
    let first = TAU * unit(seed, 18);
    for r in [12.0, 24.0, 36.0, 48.0, 60.0, 72.0, 84.0, 96.0] {
        for k in 0..8 {
            let a = first + TAU * f64::from(k) / 8.0;
            let (c, s) = (a.cos(), a.sin());
            if !river_at(model, start[0] + r * c, start[1] + r * s) {
                continue;
            }
            let p = [start[0] + (r - 9.0) * c, start[1] + (r - 9.0) * s];
            return ground(model, p[0], p[1]).1.then_some(p);
        }
    }
    None
}

/// An underground river's cavern: the river, its approach and its ponor's shaft.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RiverCave {
    shape: Option<Shape>,
    river: River,
    falls: Vec<Fall>,
    bounds: Box3,
}

impl RiverCave {
    /// The air at `pos`, the river's channel with it, and the rock its other parts keep there.
    fn air_and_kept(&self, pos: [f64; 3]) -> (f64, f64) {
        let river = if self.river.bounds().contains(pos) {
            self.river.depth(pos)
        } else {
            ROCK
        };
        self.shape
            .as_ref()
            .map_or((river, ROCK), |s| s.air_and_kept(pos, river))
    }
}

impl CavernShape for RiverCave {
    fn bounds(&self) -> [i32; 6] {
        blocks(&self.bounds)
    }

    fn boxes(&self, out: &mut Vec<[i32; 6]>) {
        if let Some(shape) = &self.shape {
            out.extend(shape.boxes().map(|b| blocks(&b)));
        }
        out.extend(self.river.pieces().map(|b| blocks(&b)));
    }

    fn carve(&self, x: f64, y: f64, z: f64) -> f32 {
        let (air, kept) = self.air_and_kept([x, y, z]);
        crate::to_f32(-air.min(-kept))
    }

    fn fill(&self, x: f64, y: f64, z: f64) -> f32 {
        crate::to_f32(self.air_and_kept([x, y, z]).1)
    }

    fn openings(&self, out: &mut Vec<Opening>) {
        if let Some(shape) = &self.shape {
            out.extend_from_slice(shape.openings());
        }
        out.extend(self.river.outlet());
    }

    fn pool(&self, x: f64, z: f64) -> Option<(f32, f32)> {
        let b = self.river.bounds();
        if x < b.min[0] || x > b.max[0] || z < b.min[2] || z > b.max[2] {
            return None;
        }
        self.river
            .pool(x, z)
            .map(|(b, l)| (crate::to_f32(b), crate::to_f32(l)))
    }

    fn falls(&self, out: &mut Vec<Fall>) {
        out.extend_from_slice(&self.falls);
    }
}

/// The whole block of `v`, rounded down.
#[expect(
    clippy::cast_possible_truncation,
    reason = "block coordinates lie far inside i32"
)]
fn block(v: f64) -> i32 {
    v.floor() as i32
}

/// The blocks of `b`: `[x0, y0, z0, x1, y1, z1]`, inclusive.
fn blocks(b: &Box3) -> [i32; 6] {
    let lo = b.min.map(|v| block(v.floor()));
    let hi = b.max.map(|v| block(v.ceil()));
    [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
}
