//! The ground a wonder stands on: dry land, a shallow coast or a lake, at its centre and
//! around it.

use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::{Bounds, WaterBodies, WonderGround};

/// How far a lake wonder looks for its lake, in blocks.
pub(super) const LAKE_REACH: i32 = 256;
/// Blocks between the columns a lake wonder searches for a filled basin at.
const BASIN_STEP: i32 = 16;
/// How far a filled basin's water reaches from the first column of it found, in blocks.
const BASIN_SPREAD: i32 = 64;
/// Fewest columns of water a basin needs: no pond, a lake of about 40 blocks and more.
const BASIN_COLUMNS: usize = 5;
/// Of the 16 points around a land wonder, how many must be dry.
const DRY_AROUND: usize = 12;
/// Deepest water at the centre of a coast wonder: shallow seas only, so ocean monuments in
/// deep ocean are never touched.
const COAST_DEPTH: f32 = 20.0;
/// Deepest water anywhere around a coast wonder.
const COAST_DEEPEST: f32 = 30.0;

/// Whether the ground at `(x, z)` and around it within `radius` is what `ground` asks for.
pub(super) fn ground_fits(
    model: &dyn WorldModel,
    ground: WonderGround,
    x: i32,
    z: i32,
    radius: i32,
) -> bool {
    let sea = crate::as_f32(model.sea_level());
    let mut positions = [[x, z]; 17];
    let half = radius / 2;
    for (i, p) in positions.iter_mut().skip(1).enumerate() {
        let (r, k) = if i < 8 { (radius, i) } else { (half, i - 8) };
        let (dx, dz) = RING[k];
        *p = [x + dx * r / 10, z + dz * r / 10];
    }
    let mut out = [ColumnSample::default(); 17];
    let fields = FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River]);
    model.sample(&positions, fields, &mut out);
    let [centre, around @ ..] = out;
    let dry = |s: &ColumnSample| s.water_level <= s.height - 1.0;
    match ground {
        WonderGround::Land => {
            dry(&centre)
                && centre.river <= 0.0
                && around.iter().filter(|s| dry(s)).count() >= DRY_AROUND
        }
        WonderGround::Coast => {
            let depth = sea - centre.height;
            (centre.water_level - sea).abs() < 0.5
                && (1.0..=COAST_DEPTH).contains(&depth)
                && around.iter().any(dry)
                && around
                    .iter()
                    .all(|s| dry(s) || s.water_level - s.height <= COAST_DEEPEST)
        }
        WonderGround::Lake => centre.water_level > centre.height && centre.water_level > sea + 0.5,
    }
}

/// The centre of the lake above sea level nearest to `(x, z)` within [`LAKE_REACH`]: a lake of
/// the drainage, else a basin the model fills with water.
pub(super) fn lake_near(model: &dyn WorldModel, x: i32, z: i32) -> Option<(i32, i32)> {
    listed_lake_near(model, x, z).or_else(|| basin_near(model, x, z))
}

/// The centre of the lake of the drainage above sea level nearest to `(x, z)`.
fn listed_lake_near(model: &dyn WorldModel, x: i32, z: i32) -> Option<(i32, i32)> {
    let reach = f64::from(LAKE_REACH);
    let (fx, fz) = (f64::from(x), f64::from(z));
    let area = Bounds {
        x0: fx - reach,
        z0: fz - reach,
        x1: fx + reach,
        z1: fz + reach,
    };
    let mut bodies = WaterBodies::default();
    model.water_bodies(area, &mut bodies);
    let sea = f64::from(model.sea_level());
    let centre = |b: &Bounds| (f64::midpoint(b.x0, b.x1), f64::midpoint(b.z0, b.z1));
    let (cx, cz) = bodies
        .lakes
        .iter()
        .filter(|l| f64::from(l.level) > sea + 0.5)
        .map(|l| centre(&l.bounds))
        .filter(|&(cx, cz)| (cx - fx).hypot(cz - fz) <= reach)
        .min_by(|a, b| {
            (a.0 - fx)
                .hypot(a.1 - fz)
                .total_cmp(&(b.0 - fx).hypot(b.1 - fz))
        })?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "within the lake reach of a block coordinate"
    )]
    Some((cx.round() as i32, cz.round() as i32))
}

/// The middle of the still water above sea level nearest to `(x, z)` within [`LAKE_REACH`],
/// searched every [`BASIN_STEP`] blocks: the water column nearest to the middle of the water
/// within [`BASIN_SPREAD`] blocks of the nearest one, if that holds [`BASIN_COLUMNS`].
fn basin_near(model: &dyn WorldModel, x: i32, z: i32) -> Option<(i32, i32)> {
    let steps = LAKE_REACH / BASIN_STEP;
    let mut positions = Vec::new();
    for j in -steps..=steps {
        for i in -steps..=steps {
            if i * i + j * j <= steps * steps {
                positions.push([x + i * BASIN_STEP, z + j * BASIN_STEP]);
            }
        }
    }
    let mut out = vec![ColumnSample::default(); positions.len()];
    let fields = FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River]);
    model.sample(&positions, fields, &mut out);
    let sea = crate::as_f32(model.sea_level());
    let water: Vec<[i32; 2]> = positions
        .iter()
        .zip(&out)
        .filter(|(_, s)| s.water_level > s.height + 1.0 && s.water_level > sea + 0.5)
        .filter(|(_, s)| s.river <= 0.0)
        .map(|(p, _)| *p)
        .collect();
    let distance =
        |p: &[i32; 2], (cx, cz): (f64, f64)| (f64::from(p[0]) - cx).hypot(f64::from(p[1]) - cz);
    let nearest = |to: (f64, f64)| {
        water
            .iter()
            .min_by(|a, b| distance(a, to).total_cmp(&distance(b, to)))
            .copied()
    };
    let first = nearest((f64::from(x), f64::from(z)))?;
    let first_at = (f64::from(first[0]), f64::from(first[1]));
    let basin: Vec<&[i32; 2]> = water
        .iter()
        .filter(|p| distance(p, first_at) <= f64::from(BASIN_SPREAD))
        .collect();
    if basin.len() < BASIN_COLUMNS {
        return None;
    }
    #[expect(clippy::cast_precision_loss, reason = "a few hundred columns")]
    let n = basin.len() as f64;
    let middle = (
        basin.iter().map(|p| f64::from(p[0])).sum::<f64>() / n,
        basin.iter().map(|p| f64::from(p[1])).sum::<f64>() / n,
    );
    nearest(middle).map(|[x, z]| (x, z))
}

/// Eight directions, in tenths of a radius.
pub(super) const RING: [(i32, i32); 8] = [
    (10, 0),
    (7, 7),
    (0, 10),
    (-7, 7),
    (-10, 0),
    (-7, -7),
    (0, -10),
    (7, -7),
];

/// The ground a column offers a wonder's centre: dry land out of rivers, a shallow sea, or
/// neither.
pub(super) fn ground_at(column: &ColumnSample, sea: f32) -> Option<WonderGround> {
    let depth = sea - column.height;
    if column.water_level <= column.height - 1.0 && column.river <= 0.0 {
        Some(WonderGround::Land)
    } else if (column.water_level - sea).abs() < 0.5 && (1.0..=COAST_DEPTH).contains(&depth) {
        Some(WonderGround::Coast)
    } else {
        None
    }
}
