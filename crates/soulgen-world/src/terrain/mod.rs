//! Terrain: the density functions that combine continents, landforms and river valleys, and
//! the hook that fills rivers and lakes with water.
//!
//! Every density function reads the world model's columns ([`Model`]) on a 4-block lattice,
//! interpolated between, through the per-thread lattice cache: each lattice point is computed
//! once and shared by all density functions and batches that reach it, whichever chunk they
//! generate, and by the water hook ([`water`]). The terrain is a height field: solid below the
//! model's height, air above; the model's sculpts change its 3D density inside their bounds.
//! Each lattice point also caches whether a sculpture reaches its cell, so only those cells
//! look for sculptures and pay for their shapes.

use std::sync::Arc;

use soulgen_core::density::{Density, Grid, Role};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::Bounds;
use soulgen_core::scratch::{ColumnOwner, LATTICE_FIELDS, with_scratch};
use soulgen_core::sculpt::Placed;

use crate::depth::DEPTH_BLOCKS;
use crate::model::Model;

mod water;

pub(crate) use water::{WaterHook, WaterSeal};

/// The column fields the density functions and the water hook read, in cache order (at most
/// [`LATTICE_FIELDS`]).
pub(crate) const FIELDS: [Field; 8] = [
    Field::Height,
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Ridges,
    Field::WaterLevel,
    Field::River,
];
/// Indices of fields in [`FIELDS`].
pub(crate) const HEIGHT: usize = 0;
pub(crate) const WATER_LEVEL: usize = 6;
pub(crate) const RIVER: usize = 7;
/// The lattice value after [`FIELDS`]: 1 where a sculpture's bounds reach the lattice cell
/// (the columns from the point to the next one along X and Z), else 0.
const SCULPTED: usize = FIELDS.len();
/// The lattice value after that: the level the biome depth input counts from
/// ([`Model::cave_level`]).
const CAVE_LEVEL: usize = SCULPTED + 1;
const _: () = assert!(CAVE_LEVEL < LATTICE_FIELDS);

/// The lowest and highest surface the density functions report; the model stays well inside.
const SURFACE_BOUNDS: (f32, f32) = (-128.0, 448.0);

/// Terrain density per block below the surface: Vanilla's slope at a `factor` of 4, so noise
/// caves start about 12 blocks below the surface as they do in Vanilla.
const SOLID_SLOPE: f32 = 0.125;

/// Above the surface the density falls four times slower, as Vanilla's `quarter_negative`.
const AIR_SLOPE: f32 = SOLID_SLOPE / 4.0;

/// The density functions of a world: its surface, terrain and the biome inputs. They share
/// the per-thread lattice points of `owner` with the water hook.
pub fn densities(model: &Arc<Model>, owner: ColumnOwner) -> Vec<Box<dyn Density>> {
    [
        Role::Surface,
        Role::Terrain,
        Role::Temperature,
        Role::Humidity,
        Role::Continentalness,
        Role::Erosion,
        Role::Ridges,
        Role::Depth,
    ]
    .into_iter()
    .map(|role| {
        Box::new(ModelDensity {
            model: Arc::clone(model),
            owner,
            role,
        }) as Box<dyn Density>
    })
    .collect()
}

/// One role of the world model as a density function.
#[derive(Debug)]
struct ModelDensity {
    model: Arc<Model>,
    owner: ColumnOwner,
    role: Role,
}

impl ModelDensity {
    /// The index of the column field it reads in [`FIELDS`].
    fn field(&self) -> usize {
        match self.role {
            Role::Surface | Role::Terrain => 0,
            Role::Temperature => 1,
            Role::Humidity => 2,
            Role::Continentalness => 3,
            Role::Erosion => 4,
            Role::Ridges => 5,
            Role::Depth => CAVE_LEVEL,
        }
    }

    /// Writes the values of one grid column whose field value is `v` to `out` (Y in order).
    #[inline(always)]
    fn column(&self, grid: &Grid, v: f32, out: &mut [f32]) {
        let (min, max) = self.bounds();
        if self.role == Role::Depth {
            for (i, o) in (0..).zip(out.iter_mut()) {
                let y = crate::as_f32(grid.coordinate(1, i));
                *o = ((v - y) / DEPTH_BLOCKS).clamp(min, max);
            }
            return;
        }
        if self.role != Role::Terrain {
            out.fill(v.clamp(min, max));
            return;
        }
        let height = v.clamp(SURFACE_BOUNDS.0, SURFACE_BOUNDS.1);
        for (i, o) in (0..).zip(out.iter_mut()) {
            let depth = height - crate::as_f32(grid.coordinate(1, i));
            *o = terrain_density(depth).clamp(min, max);
        }
    }

    /// [`Self::column`] of the terrain at column `[x, z]`, changed by the sculptures `placed`.
    fn sculpted_column(
        &self,
        grid: &Grid,
        at: [i32; 2],
        v: f32,
        placed: &[Placed],
        out: &mut [f32],
    ) {
        let (min, max) = self.bounds();
        let height = v.clamp(SURFACE_BOUNDS.0, SURFACE_BOUNDS.1);
        let sculpts = self.model.sculpts();
        let (x, z) = (crate::as_f32(at[0]), crate::as_f32(at[1]));
        for (i, o) in (0..).zip(out.iter_mut()) {
            let y = crate::as_f32(grid.coordinate(1, i));
            let depth = sculpts.depth(placed, [x, y, z], height - y);
            *o = terrain_density(depth).clamp(min, max);
        }
    }
}

/// The terrain density `depth` blocks below the ground (negative: above it).
#[inline(always)]
fn terrain_density(depth: f32) -> f32 {
    depth * if depth < 0.0 { AIR_SLOPE } else { SOLID_SLOPE }
}

impl Density for ModelDensity {
    fn role(&self) -> Role {
        self.role
    }

    fn bounds(&self) -> (f32, f32) {
        let span = SURFACE_BOUNDS.1 - SURFACE_BOUNDS.0;
        match self.role {
            Role::Surface => SURFACE_BOUNDS,
            Role::Terrain => (-span * AIR_SLOPE, span * SOLID_SLOPE),
            Role::Continentalness => (-1.2, 1.0),
            Role::Temperature | Role::Humidity | Role::Erosion | Role::Ridges => (-1.0, 1.0),
            Role::Depth => (-span / DEPTH_BLOCKS, span / DEPTH_BLOCKS),
        }
    }

    fn depends_on_y(&self) -> bool {
        matches!(self.role, Role::Terrain | Role::Depth)
    }

    fn sample(&self, grid: &Grid, out: &mut [f32]) {
        let cy = grid.count[1] as usize;
        if out.len() != grid.len() || cy == 0 {
            return;
        }
        let field = self.field();
        let terrain = self.role == Role::Terrain;
        let mut columns = out.chunks_exact_mut(cy);
        with_scratch(|scratch| {
            let (cache, placed) = scratch.lattice_and_sculptures();
            let mut collected = false;
            for z in 0..grid.count[2] {
                let bz = grid.coordinate(2, z);
                for x in 0..grid.count[0] {
                    let bx = grid.coordinate(0, x);
                    let (i, j) = (bx >> LATTICE_SHIFT, bz >> LATTICE_SHIFT);
                    let mut point = |di: i32, dj: i32| {
                        let at = [i + di, j + dj];
                        let p = cache
                            .get_or_fill(self.owner, at, |values| fill(&self.model, at, values));
                        (p[field], p[SCULPTED] != 0.0)
                    };
                    let (v0, sculpted) = point(0, 0);
                    let v = [v0, point(1, 0).0, point(0, 1).0, point(1, 1).0];
                    let Some(out) = columns.next() else { continue };
                    let (dx, dz) = (bx - (i << LATTICE_SHIFT), bz - (j << LATTICE_SHIFT));
                    let v = bilinear(v, dx, dz);
                    if terrain && sculpted {
                        if !collected {
                            placed.clear();
                            let model = &*self.model;
                            model.sculpts().collect(columns_of(grid), model, placed);
                            collected = true;
                        }
                        self.sculpted_column(grid, [bx, bz], v, placed, out);
                    } else {
                        self.column(grid, v, out);
                    }
                }
            }
        });
    }
}

/// Blocks between the columns the model is sampled at: the width of the host's interpolation
/// cells, so cell corners get exact values and the model runs 16 times per chunk, not 256.
const LATTICE: i32 = 1 << LATTICE_SHIFT;

/// [`LATTICE`] as a shift.
pub(crate) const LATTICE_SHIFT: i32 = 2;

/// The value at `(dx, dz)` (blocks from the lattice point of `v[0]`, `0..LATTICE`) between the
/// lattice values `v` (`(0, 0)`, `(1, 0)`, `(0, 1)`, `(1, 1)`). Exact on lattice points.
#[inline(always)]
fn bilinear(v: [f32; 4], dx: i32, dz: i32) -> f32 {
    let (fx, fz) = (
        crate::as_f32(dx) / crate::as_f32(LATTICE),
        crate::as_f32(dz) / crate::as_f32(LATTICE),
    );
    let top = v[0] * (1.0 - fx) + v[1] * fx;
    let bottom = v[2] * (1.0 - fx) + v[3] * fx;
    top * (1.0 - fz) + bottom * fz
}

/// Blocks between the host's density samples along Y: Vanilla's noise cells are 8 blocks high.
const CELL_HEIGHT: i32 = 8;

/// The top block of the plain terrain (without sculptures) at column `(x, z)`, as the host
/// builds it. The host interpolates the density between its samples 4 blocks apart along X and
/// Z and [`CELL_HEIGHT`] along Y; the density falls slower above the ground than below, so the
/// top lies up to 3 blocks above the model's height between two samples along Y. Samples the
/// heights of the four lattice points around the column.
pub(crate) fn top_block(model: &dyn WorldModel, x: i32, z: i32) -> i32 {
    let (i, j) = (x >> LATTICE_SHIFT, z >> LATTICE_SHIFT);
    let at =
        [[i, j], [i + 1, j], [i, j + 1], [i + 1, j + 1]].map(|p| p.map(|v| v << LATTICE_SHIFT));
    let mut corners = [ColumnSample::default(); 4];
    model.sample(&at, FieldSet::of(&[Field::Height]), &mut corners);
    let heights = corners.map(|c| c.height.clamp(SURFACE_BOUNDS.0, SURFACE_BOUNDS.1));
    let (dx, dz) = (x - (i << LATTICE_SHIFT), z - (j << LATTICE_SHIFT));
    let density = |y: i32| {
        bilinear(
            heights.map(|h| terrain_density(h - crate::as_f32(y))),
            dx,
            dz,
        )
    };
    let (low, high) = heights
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    let (low, high) = (block(low) - CELL_HEIGHT, block(high) + CELL_HEIGHT);
    (low..=high)
        .rev()
        .find(|&y| {
            let y0 = y.div_euclid(CELL_HEIGHT) * CELL_HEIGHT;
            let t = crate::as_f32(y - y0) / crate::as_f32(CELL_HEIGHT);
            density(y0) * (1.0 - t) + density(y0 + CELL_HEIGHT) * t > 0.0
        })
        .unwrap_or(low)
}

/// The block a height lies in.
#[expect(
    clippy::cast_possible_truncation,
    reason = "heights within the surface bounds"
)]
fn block(height: f32) -> i32 {
    height.floor() as i32
}

/// The [`FIELDS`] of lattice point `at` (in lattice units, [`LATTICE_SHIFT`]) through the
/// calling thread's lattice cache of `owner`: hooks that share the densities' owner reuse what
/// they computed.
pub(crate) fn lattice_point(
    model: &Model,
    owner: ColumnOwner,
    at: [i32; 2],
) -> [f32; LATTICE_FIELDS] {
    with_scratch(|scratch| {
        *scratch
            .lattice()
            .get_or_fill(owner, at, |values| fill(model, at, values))
    })
}

/// The rectangle of columns `grid` covers.
fn columns_of(grid: &Grid) -> Bounds {
    let last = |axis: usize| f64::from(grid.coordinate(axis, grid.count[axis].saturating_sub(1)));
    Bounds {
        x0: f64::from(grid.min[0]),
        z0: f64::from(grid.min[2]),
        x1: last(0),
        z1: last(2),
    }
}

/// Computes the [`FIELDS`] of lattice point `at` (in lattice units) and [`SCULPTED`].
fn fill(model: &Model, at: [i32; 2], values: &mut [f32; LATTICE_FIELDS]) {
    let mut sample = [ColumnSample::default()];
    model.sample(
        &[at.map(|c| c << LATTICE_SHIFT)],
        FieldSet::of(&FIELDS),
        &mut sample,
    );
    for (o, field) in values.iter_mut().zip(FIELDS) {
        *o = sample[0].get(field);
    }
    let [x, z] = at.map(|c| f64::from(c << LATTICE_SHIFT));
    values[CAVE_LEVEL] = model.cave_level(x, z, values[HEIGHT]);
    let sculpts = model.sculpts();
    if !sculpts.is_empty() {
        let cell = Bounds {
            x0: x,
            z0: z,
            x1: x + f64::from(LATTICE),
            z1: z + f64::from(LATTICE),
        };
        values[SCULPTED] = f32::from(u8::from(sculpts.reach(cell, model)));
    }
}

#[cfg(test)]
mod tests {
    use soulgen_config::DEFAULT_PRESET;
    use soulgen_core::seed::WorldSeed;

    use super::*;

    fn densities_of(seed: i64) -> (Arc<Model>, Vec<Box<dyn Density>>) {
        let config = crate::config::schema()
            .resolve(DEFAULT_PRESET, None)
            .unwrap();
        let model = Arc::new(Model::new(&config, WorldSeed::new(seed)).unwrap());
        let densities = densities(&model, ColumnOwner::unique());
        (model, densities)
    }

    /// Cached chunk batches, direct lookups and the model agree, and values keep their bounds.
    #[test]
    #[expect(clippy::cast_possible_truncation, reason = "test heights are small")]
    fn batches_match_the_model() {
        let (model, densities) = densities_of(7);
        assert_eq!(densities[0].role(), Role::Surface);
        assert_eq!(densities[1].role(), Role::Terrain);
        let grid = Grid {
            min: [-39, -64, 1002],
            step: [3, 8, 5],
            count: [5, 49, 5],
        };
        let single = |x: i32, z: i32| Grid {
            min: [x, -64, z],
            step: [1, 8, 1],
            count: [1, 49, 1],
        };
        for density in &densities {
            let mut batch = vec![0.0; grid.len()];
            density.sample(&grid, &mut batch);
            let (min, max) = density.bounds();
            assert!(batch.iter().all(|v| (min..=max).contains(v)));
            for (z, x) in [(0, 0), (4, 3), (2, 4)] {
                let (bx, bz) = (grid.coordinate(0, x), grid.coordinate(2, z));
                let mut one = vec![0.0; 49];
                density.sample(&single(bx, bz), &mut one);
                let at = grid.count[1] as usize * (z as usize * 5 + x as usize);
                assert_eq!(&batch[at..at + 49], &one[..], "{:?}", density.role());
            }
        }
        let point = |y: i32| Grid {
            min: [-40, y, 1000],
            step: [1, 1, 1],
            count: [1, 1, 1],
        };
        let mut height = [0.0];
        densities[0].sample(&point(0), &mut height);
        assert_eq!(height[0], model.column(-40, 1000).height);
        let mut terrain = [0.0];
        densities[1].sample(&point(height[0].floor() as i32 - 1), &mut terrain);
        assert!(terrain[0] > 0.0);
        densities[1].sample(&point(height[0].ceil() as i32 + 1), &mut terrain);
        assert!(terrain[0] < 0.0);
    }

    /// A sculpture changes the terrain density inside its bounds only, never the surface, and
    /// batches agree with single positions.
    #[test]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::float_cmp,
        reason = "test heights and indices are small; values must stay exactly as they were"
    )]
    fn sculptures_change_the_terrain_inside_their_bounds() {
        use soulgen_core::sculpt::{Blend, Sculpts};
        use soulgen_core::testing::Ball;

        let (model, plain) = densities_of(7);
        let ground = model.column(-32, 1008).height;
        let y = -64 + 8 * ((ground as i32 + 60 + 64) / 8);
        let center = [-32.0, crate::as_f32(y), 1008.0];
        let ball = Ball::sculpture(center, 12.0, Blend::Add);
        let config = crate::config::schema()
            .resolve(DEFAULT_PRESET, None)
            .unwrap();
        let sculpted = Model::new(&config, WorldSeed::new(7))
            .unwrap()
            .with_sculpts(Sculpts::new(vec![Box::new(Ball(vec![ball]))]));
        let sculpted = densities(&Arc::new(sculpted), ColumnOwner::unique());
        let grid = Grid {
            min: [-48, -64, 992],
            step: [4, 8, 4],
            count: [9, 49, 9],
        };
        let sample = |density: &dyn Density| {
            let mut out = vec![0.0; grid.len()];
            density.sample(&grid, &mut out);
            out
        };
        assert_eq!(sample(&*plain[0]), sample(&*sculpted[0]), "surface");
        let (before, after) = (sample(&*plain[1]), sample(&*sculpted[1]));
        let mut changed = 0;
        for (k, (b, a)) in before.iter().zip(&after).enumerate() {
            let (yi, column) = (k % 49, k / 49);
            let pos = [
                grid.coordinate(0, (column % 9) as u32),
                grid.coordinate(1, yi as u32),
                grid.coordinate(2, (column / 9) as u32),
            ]
            .map(crate::as_f32);
            if ball.bounds.contains(pos) && a != b {
                assert!(a > b, "{pos:?}");
                changed += 1;
            } else {
                assert_eq!(a, b, "{pos:?}");
            }
        }
        assert!(changed > 20, "{changed}");
        let mut one = [0.0];
        let at = Grid {
            min: [-32, y, 1008],
            step: [1, 1, 1],
            count: [1, 1, 1],
        };
        sculpted[1].sample(&at, &mut one);
        assert_eq!(one[0], 12.0 * SOLID_SLOPE);
        assert_eq!(after[(4 * 9 + 4) * 49 + ((y + 64) / 8) as usize], one[0]);
    }
}
