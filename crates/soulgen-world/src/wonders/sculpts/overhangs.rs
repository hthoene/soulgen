//! Overhangs (T3): rock [`Shelf`]s sticking out of the edges of high cliffs in mountains,
//! canyons, plateaus and coasts. Not wonders of the grid but notables of their own grid: at most
//! one per cell, where the model's ground falls steeply through it (a cheap slope test first).
//! A shelf's top lies flush with the cliff's edge, its inner half in the rock above the cliff,
//! its outer half over the drop.

use soulgen_core::cache::Cache;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::sculpt::Sculpture;
use soulgen_noise::hash::{self, mix64};

use super::shapes::Shelf;
use super::{Shapes, between, unit};

soulgen_config::options! {
    /// Overhangs: rock shelves sticking out of the edges of high cliffs.
    pub struct OverhangOptions {
        /// Whether shelves stick out of cliffs.
        pub enabled: bool = true;
        /// Blocks per cell side of their grid: at most one shelf per cell, where a cliff runs
        /// through it.
        pub cell_blocks: i32 = 64, 32..=4096;
        /// Share of the cells a cliff runs through that get a shelf.
        pub chance: f64 = 0.6, 0.0..=1.0;
        /// Least drop below a cliff's edge for a shelf, in blocks.
        pub min_drop_blocks: i32 = 14, 12..=128;
        /// Least reach of a shelf out over its cliff, in blocks.
        pub min_reach_blocks: i32 = 5, 3..=24;
        /// Most reach of a shelf out over its cliff, in blocks.
        pub max_reach_blocks: i32 = 11, 3..=24;
    }
}

/// Highest Y of a shelf's top.
const MAX_TOP: f32 = 228.0;
/// Least slope (blocks of height per block) at a candidate to look for a cliff.
const STEEP: f32 = 0.8;
/// Blocks between the samples along the slope.
const STEP: f32 = 4.0;
/// Samples along the slope, centred on the candidate.
const ALONG: usize = 9;
/// Least drop between two samples along the slope at the cliff's edge.
const EDGE_DROP: f32 = 4.0;
/// Cells kept.
const CELLS: usize = 256;
/// Salts.
const ACCEPT: u64 = 0xacce;
const JITTER: u64 = 0x7177;

/// The overhangs of a world.
#[derive(Debug)]
pub(super) struct Overhangs {
    seed: u64,
    cell: i32,
    chance: f32,
    min_drop: f32,
    reach: (f32, f32),
    cells: Cache<(i32, i32), Option<Sculpture>>,
}

impl Overhangs {
    /// The overhangs of `options` drawn from `seed`; `None` if switched off.
    pub(super) fn new(options: &OverhangOptions, seed: u64) -> Option<Self> {
        (options.enabled && options.chance > 0.0).then(|| Self {
            seed,
            cell: options.cell_blocks,
            chance: crate::to_f32(options.chance),
            min_drop: crate::as_f32(options.min_drop_blocks),
            reach: (
                crate::as_f32(options.min_reach_blocks),
                crate::as_f32(options.max_reach_blocks.max(options.min_reach_blocks)),
            ),
            cells: Cache::new(CELLS),
        })
    }

    /// The farthest a shelf reaches from its cell's candidate.
    fn reach(&self) -> i32 {
        super::block(f64::from(
            STEP * super::small(ALONG / 2) + self.reach.1 * 2.0,
        )) + 4
    }

    /// The shelf of cell `(cx, cz)`, if a high cliff runs through its candidate.
    fn shelf(&self, cx: i32, cz: i32, model: &dyn WorldModel) -> Option<Sculpture> {
        let h = hash::at2(self.seed, cx, cz);
        if unit(h, ACCEPT) >= self.chance {
            return None;
        }
        let size = crate::as_f32(self.cell);
        let p = [
            crate::as_f32(cx) * size + unit(h, JITTER) * size,
            crate::as_f32(cz) * size + unit(h, JITTER + 1) * size,
        ];
        // The slope at the candidate.
        let at = |x: f32, z: f32| [super::block(f64::from(x)), super::block(f64::from(z))];
        let cross = [
            at(p[0] + 6.0, p[1]),
            at(p[0] - 6.0, p[1]),
            at(p[0], p[1] + 6.0),
            at(p[0], p[1] - 6.0),
        ];
        let mut s = [ColumnSample::default(); 4];
        model.sample(&cross, FieldSet::of(&[Field::Height]), &mut s);
        let (gx, gz) = (
            (s[0].height - s[1].height) / 12.0,
            (s[2].height - s[3].height) / 12.0,
        );
        let slope = gx.hypot(gz);
        if slope < STEEP {
            return None;
        }
        // Downhill along the slope: the edge is where the ground drops most between samples.
        let (dx, dz) = (-gx / slope, -gz / slope);
        let mut line = [[0, 0]; ALONG];
        for (k, l) in line.iter_mut().enumerate() {
            let d = (super::small(k) - super::small(ALONG / 2)) * STEP;
            *l = at(p[0] + d * dx, p[1] + d * dz);
        }
        let mut s = [ColumnSample::default(); ALONG];
        model.sample(&line, FieldSet::of(&[Field::Height]), &mut s);
        let (edge, drop) = (0..ALONG - 1)
            .map(|k| (k, s[k].height - s[k + 1].height))
            .fold((0, f32::MIN), |b, c| if c.1 > b.1 { c } else { b });
        if drop < EDGE_DROP {
            return None;
        }
        let d = (super::small(edge) - super::small(ALONG / 2)) * STEP;
        let e = [p[0] + d * dx, p[1] + d * dz];
        let top = s[edge].height;
        let reach = between(h, 1, self.reach.0, self.reach.1);
        // Below the edge and the shelf's far end; the ground and the structure sites around.
        let probe = [
            at(e[0] + 12.0 * dx, e[1] + 12.0 * dz),
            at(e[0] + (reach + 8.0) * dx, e[1] + (reach + 8.0) * dz),
            at(e[0], e[1]),
            at(e[0] - 8.0 * dx, e[1] - 8.0 * dz),
        ];
        let mut s = [ColumnSample::default(); 4];
        model.sample(
            &probe,
            FieldSet::of(&[Field::Height, Field::River, Field::Site]),
            &mut s,
        );
        let below = s[0].height.min(s[1].height);
        if top - below < self.min_drop || s.iter().any(|c| c.site > 0.0) || s[2].river > 0.0 {
            return None;
        }
        let thickness = ((top - below - 4.0) / 2.0).clamp(4.0, 6.0);
        if top + 1.0 > MAX_TOP {
            return None;
        }
        // Its outer end `reach` beyond the edge, its inner part as deep into the rock.
        let half = reach * 0.8;
        let middle = reach - half;
        let shelf = Shelf {
            centre: [
                e[0] + middle * dx,
                top + 1.0 - thickness,
                e[1] + middle * dz,
            ],
            half: [half, between(h, 2, 0.6, 1.0) * reach + 2.0, thickness],
            angle: dz.atan2(dx),
        };
        Some(shelf.sculpture(mix64(h)))
    }
}

impl Shapes for Overhangs {
    fn name(&self) -> &'static str {
        "overhangs"
    }

    fn tile(&self, [x0, z0, x1, z1]: [i32; 4], model: &dyn WorldModel, out: &mut Vec<Sculpture>) {
        let reach = self.reach();
        let cells =
            |a: i32, b: i32| (a - reach).div_euclid(self.cell)..=(b + reach).div_euclid(self.cell);
        let area = soulgen_core::role::Bounds {
            x0: f64::from(x0),
            z0: f64::from(z0),
            x1: f64::from(x1) + 1.0,
            z1: f64::from(z1) + 1.0,
        };
        for cz in cells(z0, z1) {
            for cx in cells(x0, x1) {
                let shelf = self
                    .cells
                    .get_or_compute((cx, cz), || self.shelf(cx, cz, model));
                if let Some(s) = *shelf
                    && s.bounds.columns().overlaps(&area)
                {
                    out.push(s);
                }
            }
        }
    }

    fn shape(&self, sculpture: &Sculpture, pos: [f32; 3]) -> f32 {
        Shelf::of(&sculpture.params).depth_at(pos, super::phase(sculpture.seed))
    }
}
