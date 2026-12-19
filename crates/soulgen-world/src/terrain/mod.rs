//! Terrain: the density functions that combine continents, landforms and river valleys, and
//! the hook that fills rivers and lakes with water.
//!
//! Every density function reads the world model's columns ([`Model`]) on a 4-block lattice,
//! interpolated between, through the per-thread lattice cache: each lattice point is computed
//! once and shared by all density functions and batches that reach it, whichever chunk they
//! generate, and by the water hook ([`water`]). The terrain is a height field: solid below the
//! model's height, air above.

use std::sync::Arc;

use soulgen_core::density::{Density, Grid, Role};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::scratch::{ColumnOwner, LATTICE_FIELDS, with_scratch};

use crate::model::Model;

mod water;

pub(crate) use water::WaterHook;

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
const _: () = assert!(FIELDS.len() <= LATTICE_FIELDS);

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
        }
    }

    /// Writes the values of one grid column whose field value is `v` to `out` (Y in order).
    #[inline(always)]
    fn column(&self, grid: &Grid, v: f32, out: &mut [f32]) {
        let (min, max) = self.bounds();
        if self.role != Role::Terrain {
            out.fill(v.clamp(min, max));
            return;
        }
        let height = v.clamp(SURFACE_BOUNDS.0, SURFACE_BOUNDS.1);
        for (i, o) in (0..).zip(out.iter_mut()) {
            let depth = height - crate::as_f32(grid.coordinate(1, i));
            let slope = if depth < 0.0 { AIR_SLOPE } else { SOLID_SLOPE };
            *o = (depth * slope).clamp(min, max);
        }
    }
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
        }
    }

    fn depends_on_y(&self) -> bool {
        self.role == Role::Terrain
    }

    fn sample(&self, grid: &Grid, out: &mut [f32]) {
        let cy = grid.count[1] as usize;
        if out.len() != grid.len() || cy == 0 {
            return;
        }
        let field = self.field();
        let mut columns = out.chunks_exact_mut(cy);
        with_scratch(|scratch| {
            let cache = scratch.lattice();
            for z in 0..grid.count[2] {
                let bz = grid.coordinate(2, z);
                for x in 0..grid.count[0] {
                    let bx = grid.coordinate(0, x);
                    let (i, j) = (bx >> LATTICE_SHIFT, bz >> LATTICE_SHIFT);
                    let mut point = |di: i32, dj: i32| {
                        let at = [i + di, j + dj];
                        cache.get_or_fill(self.owner, at, |values| fill(&self.model, at, values))
                            [field]
                    };
                    let v = [point(0, 0), point(1, 0), point(0, 1), point(1, 1)];
                    if let Some(out) = columns.next() {
                        let (dx, dz) = (bx - (i << LATTICE_SHIFT), bz - (j << LATTICE_SHIFT));
                        self.column(grid, bilinear(v, dx, dz), out);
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

/// Computes the [`FIELDS`] of lattice point `at` (in lattice units).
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
}
