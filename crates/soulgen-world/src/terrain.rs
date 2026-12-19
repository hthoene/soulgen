//! Terrain: the density functions that combine continents, landforms and river valleys, and
//! the hook that fills rivers and lakes with water.
//!
//! Every density function reads the world model's columns ([`Model`]) through the per-thread
//! column cache: a chunk's columns are computed once and shared by all density functions and
//! batches of that chunk. The terrain is a height field: solid below the model's height, air
//! above.

use std::sync::Arc;

use soulgen_core::density::{Density, Grid, Role};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::pos::ChunkPos;
use soulgen_core::scratch::{COLUMNS, ColumnOwner, with_scratch};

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
        if cx * cz < DIRECT_COLUMNS {
            for (z, x) in (0..grid.count[2]).flat_map(|z| (0..grid.count[0]).map(move |x| (z, x))) {
                let (bx, bz) = (grid.coordinate(0, x), grid.coordinate(2, z));
                let mut sample = [ColumnSample::default()];
                self.model
                    .sample(&[[bx, bz]], FieldSet::of(&[FIELDS[field]]), &mut sample);
                if let Some(out) = columns.next() {
                    self.column(grid, sample[0].get(FIELDS[field]), out);
                }
            }
            return;
        }
        with_scratch(|scratch| {
            let cache = scratch.columns();
            for (z, x) in (0..grid.count[2]).flat_map(|z| (0..grid.count[0]).map(move |x| (z, x))) {
                let (bx, bz) = (grid.coordinate(0, x), grid.coordinate(2, z));
                let pos = ChunkPos {
                    x: bx >> 4,
                    z: bz >> 4,
                };
                let chunk = cache.get_or_fill(self.owner, pos, FIELDS.len(), |columns| {
                    fill(&self.model, pos, columns);
                });
                #[expect(clippy::cast_sign_loss, reason = "masked to 0..16")]
                let v = chunk.get(field, (bx & 15) as usize, (bz & 15) as usize);
                if let Some(out) = columns.next() {
                    self.column(grid, v, out);
                }
            }
        });
    }
}

/// Computes the [`FIELDS`] of chunk `pos`'s columns.
fn fill(model: &Model, pos: ChunkPos, columns: &mut soulgen_core::scratch::ColumnsMut<'_>) {
    let mut positions = [[0; 2]; COLUMNS];
    for (i, p) in (0..).zip(positions.iter_mut()) {
        *p = [pos.x * 16 + (i & 15), pos.z * 16 + (i >> 4)];
    }
    let mut samples = [ColumnSample::default(); COLUMNS];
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
            min: [-40, -64, 1000],
            step: [4, 8, 4],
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
