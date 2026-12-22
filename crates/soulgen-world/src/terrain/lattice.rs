//! The world's lattice points, shared by all generation threads: computed a tile at a time,
//! once per world while cached. The per-thread lattice cache
//! ([`soulgen_core::scratch::LatticeCache`]) asks here on a miss; without this, every thread
//! that generated a chunk next to another's computed the same points again.

use soulgen_core::cache::Cache;
use soulgen_core::field::{ColumnSample, FieldSet, WorldModel};
use soulgen_core::role::Bounds;
use soulgen_core::scratch::LATTICE_FIELDS;

use super::{
    CAVE_BIOME, CAVE_LEVEL, COVER, FIELDS, HEIGHT, LATTICE, LATTICE_SHIFT, MODULATION, RIVER,
    SCULPTED, WATER_LEVEL,
};
use crate::model::Model;

/// Lattice points per tile side, as a shift: 8 points, 2 chunks.
const TILE_SHIFT: i32 = 3;
/// Lattice points per tile side.
const TILE: i32 = 1 << TILE_SHIFT;
/// Lattice points per tile.
const POINTS: usize = (TILE * TILE) as usize;
/// Lattice points per chunk side.
const PER_CHUNK: i32 = 16 >> LATTICE_SHIFT;
/// Tiles kept: 2048 chunks of lattice points, about 2.4 MiB.
const TILES: usize = 512;

/// The fields of a tile's points, X fastest.
type Tile = [[f32; LATTICE_FIELDS]; POINTS];

/// The shared lattice tiles of one world model.
pub(crate) struct LatticeTiles(Cache<[i32; 2], Tile>);

impl LatticeTiles {
    pub(crate) fn new() -> Self {
        Self(Cache::new(TILES))
    }

    /// Writes the fields of lattice point `at` (in lattice units) to `values`.
    pub(crate) fn point(&self, model: &Model, at: [i32; 2], values: &mut [f32; LATTICE_FIELDS]) {
        let tile = at.map(|c| c >> TILE_SHIFT);
        let points = self.0.get_or_compute(tile, || fill_tile(model, tile));
        #[expect(clippy::cast_sign_loss, reason = "masked to 0..TILE")]
        let index = (((at[1] & (TILE - 1)) << TILE_SHIFT) | (at[0] & (TILE - 1))) as usize;
        if let Some(point) = points.get(index) {
            *values = *point;
        }
    }
}

impl std::fmt::Debug for LatticeTiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LatticeTiles").field(&self.0).finish()
    }
}

/// The points of tile `tile` (in tiles): the model's columns sampled in one batch, chunk by
/// chunk (each chunk's sites and wonders looked up once), then each point completed.
fn fill_tile(model: &Model, tile: [i32; 2]) -> Tile {
    let [i0, j0] = tile.map(|c| c << TILE_SHIFT);
    let mut order = [[0_i32; 2]; POINTS];
    let mut k = 0;
    for cj in (0..TILE).step_by(PER_CHUNK as usize) {
        for ci in (0..TILE).step_by(PER_CHUNK as usize) {
            for dj in 0..PER_CHUNK {
                for di in 0..PER_CHUNK {
                    if let Some(o) = order.get_mut(k) {
                        *o = [ci + di, cj + dj];
                    }
                    k += 1;
                }
            }
        }
    }
    let positions = order.map(|[i, j]| [(i0 + i) << LATTICE_SHIFT, (j0 + j) << LATTICE_SHIFT]);
    let mut samples = [ColumnSample::default(); POINTS];
    model.sample(&positions, FieldSet::of(&FIELDS), &mut samples);
    let mut tile = [[0.0; LATTICE_FIELDS]; POINTS];
    for (([i, j], sample), at) in order.iter().zip(&samples).zip(positions) {
        #[expect(clippy::cast_sign_loss, reason = "offsets within the tile")]
        if let Some(values) = tile.get_mut((j * TILE + i) as usize) {
            complete(model, at, sample, values);
        }
    }
    tile
}

/// The [`FIELDS`] of the lattice point at block `at` from its column `sample`, and the values
/// after them: [`SCULPTED`], the cave level and the cave character.
fn complete(
    model: &Model,
    at: [i32; 2],
    sample: &ColumnSample,
    values: &mut [f32; LATTICE_FIELDS],
) {
    for (o, field) in values.iter_mut().zip(FIELDS) {
        *o = sample.get(field);
    }
    let [x, z] = at.map(f64::from);
    values[CAVE_LEVEL] = model.cave_level(x, z, values[HEIGHT]);
    if let Some(character) = model.cave_character() {
        let (modulation, biome) = character.at(model, at[0], at[1]);
        values[CAVE_BIOME] = if character.has_biomes() {
            values[CAVE_LEVEL] = character.level(biome, at, values[HEIGHT], values[CAVE_LEVEL]);
            biome.index()
        } else {
            -1.0
        };
        values[MODULATION..MODULATION + 6].copy_from_slice(&modulation);
        let dry = values[RIVER] <= 0.0 && values[WATER_LEVEL] < values[HEIGHT];
        values[COVER] = character.ground().cover(at[0], at[1], dry);
    }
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
