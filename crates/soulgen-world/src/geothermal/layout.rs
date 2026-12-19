//! Where the pools and cones of a geothermal wonder lie, how big and at which level: a pure
//! function of the wonder and the model, levels at the terrain's top block at their centres
//! ([`top_block`]). Pools and cones of hot springs and terraces lie within the wonder's
//! footprint, so every chunk they reach finds the wonder; vents lie on a volcano's flanks
//! beyond its footprint, so chunks look for volcanoes [`vent_margin`] blocks around.

use std::f64::consts::{PI, TAU};

use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::object::Object;
use soulgen_noise::hash::{self, mix64};

use super::{Feature, Form, Look, round};
use crate::terrain::top_block;
use crate::wonders::Wonder;

/// The fields a feature's centre needs: its ground and water.
const GROUND_FIELDS: FieldSet = FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River]);
/// Places a feature tries before it gives up.
const TRIES: usize = 6;
/// Blocks between the waters of two features at least, beyond their reach: room for one rim.
const GAP: f64 = 2.5;
/// Most rows of sinter terraces.
const MAX_ROWS: usize = 12;
/// Blocks between two rows of terraces beyond their pools, at least: rims of one or two blocks
/// even after rounding the lobes' centres to whole blocks.
const ROW_GAP: f64 = 3.0;
/// Blocks the ground is probed at beside a terrace's centre for the way down.
const PROBE: i32 = 6;
/// Deepest a terrace digs in below the ground at its row's centre.
const MAX_DIG: i32 = 2;
/// Most blocks a row of terraces lies below the one above.
const MAX_STEP: i32 = 3;
/// Blocks inward from a volcano vent the ground must rise over: the crater stays beyond.
const FLANK: i32 = 8;
/// Where vents lie on a volcano, as shares of its base radius (half its size): on the flanks,
/// well away from the crater (about a fifth of the base radius) and the foot.
const VENT_SPREAD: (f64, f64) = (0.35, 0.8);
/// Blocks a vent reaches at most from its centre.
const VENT_REACH: i32 = 3 + 1 + super::APRON;

/// Blocks beyond a volcano's footprint its vents may reach, for a volcano of at most
/// `max_size` blocks: the area searched for volcanoes grows by them.
pub(super) fn vent_margin(max_size: i32) -> i32 {
    round(VENT_SPREAD.1 * f64::from(max_size) / 2.0) + VENT_REACH
}

/// The random draws of one wonder, in a fixed order.
#[derive(Debug)]
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix64(self.0)
    }

    fn unit(&mut self) -> f64 {
        hash::unit(self.next())
    }

    fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// A whole number in `low..=high`.
    fn int(&mut self, low: i32, high: i32) -> i32 {
        low + round((self.unit() * f64::from(high - low + 1)).floor())
    }
}

/// A feature placed in a wonder, its level still to come from the ground.
#[derive(Debug, Clone, Copy)]
struct Placed {
    x: i32,
    z: i32,
    feature: Feature,
}

impl Placed {
    /// Whether it keeps `GAP` blocks beyond both reaches from a feature of `reach` at `(x, z)`.
    fn apart(&self, (x, z): (i32, i32), reach: f64) -> bool {
        let d = f64::from(self.x - x).hypot(f64::from(self.z - z));
        d >= f64::from(self.feature.reach()) + reach + GAP
    }
}

/// The ground of every column of `at`.
fn sample(model: &dyn WorldModel, at: &[[i32; 2]]) -> Vec<ColumnSample> {
    let mut out = vec![ColumnSample::default(); at.len()];
    model.sample(at, GROUND_FIELDS, &mut out);
    out
}

/// Whether a sampled column is dry land out of rivers.
fn dry(column: &ColumnSample) -> bool {
    column.water_level <= column.height - 1.0 && column.river <= 0.0
}

/// A point in the disc of `radius` blocks around `(x, z)`.
fn in_disc(d: &mut Draws, (x, z): (i32, i32), radius: f64) -> (i32, i32) {
    let angle = d.range(0.0, TAU);
    let r = radius.max(0.0) * d.unit().sqrt();
    (x + round(r * angle.cos()), z + round(r * angle.sin()))
}

/// Places `feature` within `radius` of `centre`, apart from every feature in `placed`.
fn place(
    d: &mut Draws,
    placed: &mut Vec<Placed>,
    centre: (i32, i32),
    radius: f64,
    feature: Feature,
) {
    let reach = f64::from(feature.reach());
    for _ in 0..TRIES {
        let (x, z) = in_disc(d, centre, radius - reach);
        if placed.iter().all(|p| p.apart((x, z), reach)) {
            placed.push(Placed { x, z, feature });
            return;
        }
    }
}

/// Finds every placed feature standing on dry ground, at the level of the ground at its centre.
fn settle(placed: &[Placed], seed: u64, model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
    let at: Vec<[i32; 2]> = placed.iter().map(|p| [p.x, p.z]).collect();
    for ((p, column), i) in placed.iter().zip(sample(model, &at)).zip(0_u64..) {
        if dry(&column) {
            let feature = Feature {
                level: top_block(model, p.x, p.z),
                ..p.feature
            };
            found(feature.object((p.x, p.z), mix64(seed ^ i)));
        }
    }
}

/// The pools, geyser cones and flush vents of hot springs `w`.
pub(super) fn springs(w: &Wonder, model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
    let mut d = Draws(w.seed);
    let size = f64::from(w.size);
    let pools = 2 + w.size / 15;
    let cones = 1 + w.size / 20;
    let holes = d.int(1, 3);
    let mut placed = Vec::new();
    for i in 0..pools + cones + holes {
        let form = if i < pools {
            let a = d.range(2.0, 2.0 + size / 12.0);
            Form::Pool {
                a,
                b: a * d.range(0.6, 1.0),
                angle: d.range(0.0, PI),
                depth: d.int(1, 3),
            }
        } else if i < pools + cones {
            let height = d.int(1, 2 + w.size / 20);
            Form::Cone {
                radius: 1.5 + 0.6 * f64::from(height) + d.unit(),
                height,
            }
        } else {
            Form::Cone {
                radius: 1.5,
                height: 0,
            }
        };
        let feature = Feature {
            form,
            look: Look::Spring,
            hot: matches!(form, Form::Cone { .. }) || d.unit() < 0.7,
            level: 0,
        };
        place(
            &mut d,
            &mut placed,
            (w.x, w.z),
            f64::from(w.radius),
            feature,
        );
    }
    settle(&placed, w.seed, model, found);
}

/// One row of sinter terraces: up to three lobes side by side at one level.
#[derive(Debug, Clone, Copy, Default)]
struct Row {
    /// Blocks down the cascade.
    along: f64,
    /// Blocks across the slope.
    across: f64,
    /// The lobes: offset across from the row's centre, semi-axes across and along.
    lobes: [(f64, f64, f64); 3],
    count: usize,
    depth: i32,
}

impl Row {
    /// The largest semi-axis along the cascade.
    fn half(&self) -> f64 {
        self.lobes[..self.count]
            .iter()
            .map(|l| l.2)
            .fold(0.0, f64::max)
    }
}

/// The rows of a cascade of `length` blocks, from the top.
fn rows(d: &mut Draws, length: f64) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::with_capacity(MAX_ROWS);
    let biggest = (2.5 + length / 20.0).min(7.0);
    let mut across = 0.0;
    for i in 0..MAX_ROWS {
        let mut row = Row {
            count: if i == 0 {
                1
            } else {
                usize::try_from(d.int(1, 3)).unwrap_or(1)
            },
            depth: if i == 0 { d.int(2, 3) } else { d.int(1, 2) },
            ..Row::default()
        };
        let mut offset = 0.0;
        for lobe in 0..row.count {
            let a = if i == 0 {
                d.range(2.5, 3.5)
            } else {
                d.range(2.5, biggest)
            };
            let b = if i == 0 { a } else { a * d.range(0.5, 0.75) };
            row.lobes[lobe] = (offset, a, b);
            offset += a * 1.3 + d.range(-1.0, 1.0);
        }
        let mean = row.lobes[..row.count].iter().map(|l| l.0).sum::<f64>() / count(row.count);
        for lobe in &mut row.lobes[..row.count] {
            lobe.0 -= mean;
        }
        across += d.range(-2.0, 2.0);
        row.across = across;
        if let Some(above) = rows.last() {
            row.along = above.along + above.half() + row.half() + ROW_GAP + d.unit();
        }
        if row.along > length {
            break;
        }
        rows.push(row);
    }
    rows
}

/// The pools of sinter terraces `w`: a hot spring and rows of terraces below it down the slope.
pub(super) fn terraces(w: &Wonder, model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
    let mut d = Draws(w.seed);
    let probes = sample(
        model,
        &[
            [w.x + PROBE, w.z],
            [w.x - PROBE, w.z],
            [w.x, w.z + PROBE],
            [w.x, w.z - PROBE],
        ],
    );
    let (gx, gz) = (
        f64::from(probes[0].height - probes[1].height),
        f64::from(probes[2].height - probes[3].height),
    );
    let way = if gx.hypot(gz) > 0.5 {
        (-gz).atan2(-gx)
    } else {
        d.range(0.0, TAU)
    };
    let (dir, side) = ((way.cos(), way.sin()), (-way.sin(), way.cos()));
    let length = f64::from(w.size);
    let rows = rows(&mut d, length);
    let start = (
        f64::from(w.x) - dir.0 * length / 2.0,
        f64::from(w.z) - dir.1 * length / 2.0,
    );
    let point = |along: f64, across: f64| {
        (
            round(start.0 + dir.0 * along + side.0 * across),
            round(start.1 + dir.1 * along + side.1 * across),
        )
    };
    let centres: Vec<[i32; 2]> = rows
        .iter()
        .map(|r| {
            let (x, z) = point(r.along, r.across);
            [x, z]
        })
        .collect();
    let ground = sample(model, &centres);
    let mut level = None;
    for (((row, column), at), i) in rows.iter().zip(&ground).zip(&centres).zip(0_u64..) {
        let g = top_block(model, at[0], at[1]);
        let next = level.map_or(g, |above: i32| g.clamp(above - MAX_STEP, above - 1));
        if !dry(column) || g - next > MAX_DIG {
            break;
        }
        level = Some(next);
        for (lobe, j) in row.lobes[..row.count].iter().zip(0_u64..) {
            let (x, z) = point(row.along, row.across + lobe.0);
            let feature = Feature {
                form: Form::Pool {
                    a: lobe.1,
                    b: lobe.2,
                    angle: way + PI / 2.0,
                    depth: row.depth,
                },
                look: if i == 0 { Look::Source } else { Look::Terrace },
                hot: i == 0,
                level: next,
            };
            let reach = f64::from(x - w.x).hypot(f64::from(z - w.z)) + f64::from(feature.reach());
            if reach <= f64::from(w.radius) {
                found(feature.object((x, z), mix64(w.seed ^ (i << 8) ^ j)));
            }
        }
    }
}

/// The vents on the flanks of volcano `w`, `per_100` per 100 blocks of its width.
pub(super) fn vents(
    w: &Wonder,
    per_100: f64,
    model: &dyn WorldModel,
    found: &mut dyn FnMut(Object),
) {
    let mut d = Draws(w.seed ^ 0x7e47);
    let count = round(per_100 * f64::from(w.size) / 100.0 * d.range(0.6, 1.4)).max(0);
    // A volcano's footprint is its upper cone; its base reaches half its size out.
    let base = f64::from(w.size) / 2.0;
    let mut placed = Vec::new();
    for _ in 0..count {
        let form = if d.unit() < 0.7 {
            let a = d.range(1.0, 1.8);
            Form::Pool {
                a,
                b: a,
                angle: 0.0,
                depth: 1,
            }
        } else {
            Form::Cone {
                radius: d.range(1.5, 2.5),
                height: d.int(1, 2),
            }
        };
        let feature = Feature {
            form,
            look: Look::Vent,
            hot: true,
            level: 0,
        };
        let reach = f64::from(feature.reach());
        let angle = d.range(0.0, TAU);
        let r = d.range(VENT_SPREAD.0, VENT_SPREAD.1) * base;
        let (x, z) = (w.x + round(r * angle.cos()), w.z + round(r * angle.sin()));
        if placed.iter().all(|p: &Placed| p.apart((x, z), reach)) {
            placed.push(Placed { x, z, feature });
        }
    }
    let mut at = Vec::with_capacity(placed.len() * 3);
    for p in &placed {
        let (dx, dz) = (w.x - p.x, w.z - p.z);
        let inward = f64::from(dx).hypot(f64::from(dz)).max(1.0);
        let step = |n: i32| {
            let k = f64::from(n) / inward;
            [
                p.x + round(f64::from(dx) * k),
                p.z + round(f64::from(dz) * k),
            ]
        };
        at.extend([[p.x, p.z], step(FLANK / 2), step(FLANK)]);
    }
    let ground = sample(model, &at);
    for ((p, g), i) in placed.iter().zip(ground.as_chunks::<3>().0).zip(0_u64..) {
        // On the outer flank: the ground rises towards the crater for FLANK blocks at least.
        let rising = g[2].height >= g[1].height + 0.5 && g[1].height >= g[0].height + 0.5;
        if rising && dry(&g[0]) {
            let feature = Feature {
                level: top_block(model, p.x, p.z),
                ..p.feature
            };
            found(feature.object((p.x, p.z), mix64(w.seed ^ 0x7e47 ^ i)));
        }
    }
}

/// A count of lobes as a value.
fn count(n: usize) -> f64 {
    f64::from(u8::try_from(n).unwrap_or(1))
}
