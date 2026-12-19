//! Terrain: the density functions that combine continents, landforms and river valleys, and
//! the hook that fills rivers and lakes with water.
//!
//! Every density function reads the world model's columns ([`Model`]) through the per-thread
//! column cache: a chunk's columns are computed once, on a 4-block lattice interpolated
//! between, and shared by all density functions and batches of that chunk. The terrain is a height field: solid below the model's height, air
//! above.

use std::sync::Arc;

use soulgen_core::density::{Density, Grid, Role};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::pos::ChunkPos;
use soulgen_core::scratch::{ColumnOwner, with_scratch};

use crate::model::Model;

/// The column fields the density functions read, in cache order.
const FIELDS: [Field; 6] = [
    Field::Height,
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Ridges,
];

/// Grids with fewer columns are sampled directly: filling a chunk's columns for a few single
/// lookups (biome checks of structures, `/locate`) would cost more than it saves.
const DIRECT_COLUMNS: usize = 16;

/// The lowest and highest surface the density functions report; the model stays well inside.
const SURFACE_BOUNDS: (f32, f32) = (-128.0, 448.0);

/// Terrain density per block below the surface: Vanilla's slope at a `factor` of 4, so noise
/// caves start about 12 blocks below the surface as they do in Vanilla.
const SOLID_SLOPE: f32 = 0.125;

/// Above the surface the density falls four times slower, as Vanilla's `quarter_negative`.
const AIR_SLOPE: f32 = SOLID_SLOPE / 4.0;

/// The density functions of a world: its surface, terrain and the biome inputs.
pub fn densities(model: &Arc<Model>) -> Vec<Box<dyn Density>> {
    let owner = ColumnOwner::unique();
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
        let [cx, cy, cz] = grid.count.map(|c| c as usize);
        if out.len() != grid.len() || cy == 0 {
            return;
        }
        let field = self.field();
        let mut columns = out.chunks_exact_mut(cy);
        let points = (0..grid.count[2]).flat_map(|z| (0..grid.count[0]).map(move |x| (z, x)));
        if cx * cz < DIRECT_COLUMNS {
            for (z, x) in points {
                let (bx, bz) = (grid.coordinate(0, x), grid.coordinate(2, z));
                let (x0, z0) = (bx & !(LATTICE - 1), bz & !(LATTICE - 1));
                let (x1, z1) = (x0 + LATTICE, z0 + LATTICE);
                let corners = [[x0, z0], [x1, z0], [x0, z1], [x1, z1]];
                let mut samples = [ColumnSample::default(); 4];
                self.model
                    .sample(&corners, FieldSet::of(&[FIELDS[field]]), &mut samples);
                let v = samples.map(|s| s.get(FIELDS[field]));
                if let Some(out) = columns.next() {
                    self.column(grid, bilinear(v, bx - x0, bz - z0), out);
                }
            }
            return;
        }
        with_scratch(|scratch| {
            let cache = scratch.columns();
            for (z, x) in points {
                let (bx, bz) = (grid.coordinate(0, x), grid.coordinate(2, z));
                let pos = ChunkPos {
                    x: bx >> 4,
                    z: bz >> 4,
                };
                let chunk = cache.get_or_fill(self.owner, pos, FIELDS.len(), |columns| {
                    fill(&self.model, pos, columns);
                });
                let lattice = chunk.field(field);
                let (lx, lz) = (bx & 15, bz & 15);
                #[expect(clippy::cast_sign_loss, reason = "lattice indices are 0..=4")]
                let at =
                    |i: i32, j: i32| lattice.get((j * SIDE + i) as usize).copied().unwrap_or(0.0);
                let (i, j) = (lx / LATTICE, lz / LATTICE);
                let v = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
                if let Some(out) = columns.next() {
                    self.column(grid, bilinear(v, lx % LATTICE, lz % LATTICE), out);
                }
            }
        });
    }
}

/// Blocks between the columns the model is sampled at: the width of the host's interpolation
/// cells, so cell corners get exact values and the model runs 25 times per chunk, not 256.
const LATTICE: i32 = 4;

/// Lattice points per chunk side, including the far edge (which belongs to the next chunk).
const SIDE: i32 = 16 / LATTICE + 1;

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

/// Computes the [`FIELDS`] of chunk `pos` on its lattice (`SIDE × SIDE` points, X fastest).
fn fill(model: &Model, pos: ChunkPos, columns: &mut soulgen_core::scratch::ColumnsMut<'_>) {
    const POINTS: usize = (SIDE * SIDE) as usize;
    let mut positions = [[0; 2]; POINTS];
    for (i, p) in (0..).zip(positions.iter_mut()) {
        *p = [
            pos.x * 16 + i % SIDE * LATTICE,
            pos.z * 16 + i / SIDE * LATTICE,
        ];
    }
    let mut samples = [ColumnSample::default(); POINTS];
    model.sample(&positions, FieldSet::of(&FIELDS), &mut samples);
    for (index, field) in FIELDS.into_iter().enumerate() {
        for (o, s) in columns.field_mut(index).iter_mut().zip(&samples) {
            *o = s.get(field);
        }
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
        let densities = densities(&model);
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
