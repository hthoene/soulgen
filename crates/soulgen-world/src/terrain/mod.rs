//! Terrain: the density functions that combine continents, landforms and river valleys, and
//! the hooks that break up cliff faces ([`faces`]) and fill rivers and lakes with water.
//!
//! Every density function reads the world model's columns ([`Model`]) on a 4-block lattice,
//! interpolated between, through the per-thread lattice cache: each lattice point is computed
//! once and shared by all density functions and batches that reach it, whichever chunk they
//! generate, and by the water hook ([`water`]). The terrain is a height field: solid below the
//! model's height, air above; the model's sculpts change its 3D density inside their bounds.
//! Each lattice point also caches whether a sculpture reaches its cell, so only those cells
//! look for sculptures and pay for their shapes.
//!
//! The host carves its noise caves where the terrain density says a block lies deep below the
//! ground. Counted straight down from the surface, the inside of a narrow tower, a cliff or a
//! mountain's spur would lie deep although open air is a few blocks away: caves would hollow
//! it out, cut it off at its foot and leave its top hanging free. So the depth counts from the
//! lowest ground around ([`COVER_REACH`]) and stays below the caves' depth up to there.

use std::sync::Arc;

use soulgen_core::density::{Density, Grid, Role};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::Bounds;
use soulgen_core::scratch::{ColumnOwner, LATTICE_FIELDS, LatticeCache, with_scratch};
use soulgen_core::sculpt::Placed;

use crate::caves::biomes::{self, CaveBiome};
use crate::depth::DEPTH_BLOCKS;
use crate::model::Model;

mod caves;
mod faces;
mod water;

pub use faces::CliffFacesOptions;
pub(crate) use faces::Faces;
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
/// The lattice value after that: the cave biome below the point's province
/// ([`crate::caves::character`], as [`CaveBiome::index`]), `-1` where cave biomes do not
/// follow the provinces.
const CAVE_BIOME: usize = CAVE_LEVEL + 1;
/// The lattice values after that: how the point's provinces change Vanilla's caves
/// ([`crate::caves::character::Modulation`]).
const MODULATION: usize = CAVE_BIOME + 1;
const _: () = assert!(MODULATION + 6 <= LATTICE_FIELDS);

/// The lowest and highest surface the density functions report; the model stays well inside.
const SURFACE_BOUNDS: (f32, f32) = (-128.0, 448.0);

/// Terrain density per block below the surface (Vanilla's slope at a `factor` of 4, so noise
/// caves start about 12 blocks below the surface as they do in Vanilla), and above it. The
/// same slope on both sides keeps the density linear across the surface, so the host's
/// interpolation between its samples puts the ground exactly at the model's height
/// ([`soulgen_core::object::ground_height`]).
const SLOPE: f32 = 0.125;

/// The most depth the terrain density reports above the lowest ground around a column, in
/// blocks: below the host's noise caves (which start at a density of 1.5625, 12.5 blocks) and
/// more than its interpolation cells are tall (8 blocks), so the surface stays exact.
const COVER_BLOCKS: f32 = 10.0;
/// How far around a lattice point the ground counts as around it, in lattice points: a disc
/// of about 9 blocks.
const COVER_REACH: i32 = 2;

/// The density functions of a world: its surface, terrain, the biome inputs and the wrapped
/// cave functions of its provinces ([`caves`]). They share the per-thread lattice points of
/// `owner` with the water hook.
pub fn densities(model: &Arc<Model>, owner: ColumnOwner) -> Vec<Box<dyn Density>> {
    let mut out: Vec<Box<dyn Density>> = [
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
    .collect();
    out.extend(caves::densities(model, owner));
    out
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
            // A model density never wraps.
            Role::Surface | Role::Terrain | Role::Wrap(_) => 0,
            Role::Temperature => 1,
            Role::Humidity => 2,
            Role::Continentalness => 3,
            Role::Erosion => 4,
            Role::Ridges => 5,
            Role::Depth => CAVE_LEVEL,
        }
    }

    /// The lowest ground of the lattice points within [`COVER_REACH`] of lattice point `at`.
    fn low(&self, cache: &mut LatticeCache, at: [i32; 2]) -> f32 {
        let mut low = f32::INFINITY;
        for dj in -COVER_REACH..=COVER_REACH {
            for di in -COVER_REACH..=COVER_REACH {
                if di * di + dj * dj <= COVER_REACH * COVER_REACH + 1 {
                    let p = [at[0] + di, at[1] + dj];
                    let v = cache.get_or_fill(self.owner, p, |values| fill(&self.model, p, values));
                    low = low.min(v[HEIGHT]);
                }
            }
        }
        low
    }

    /// Writes the values of one grid column whose field value is `v` to `out` (Y in order);
    /// `low` is the lowest ground around it, for the terrain. The biome inputs below the cave
    /// level take the cave biome `cave` of the column's province, given with the column's
    /// ground and cave level ([`biomes::input`]).
    #[inline(always)]
    fn column(
        &self,
        grid: &Grid,
        (v, low): (f32, f32),
        cave: Option<(CaveBiome, f32, f32)>,
        out: &mut [f32],
    ) {
        let (min, max) = self.bounds();
        if self.role != Role::Terrain {
            let Some((biome, height, level)) = cave else {
                if self.role == Role::Depth {
                    for (i, o) in (0..).zip(out.iter_mut()) {
                        let y = crate::as_f32(grid.coordinate(1, i));
                        *o = ((v - y) / DEPTH_BLOCKS).clamp(min, max);
                    }
                } else {
                    out.fill(v.clamp(min, max));
                }
                return;
            };
            for (i, o) in (0..).zip(out.iter_mut()) {
                let y = crate::as_f32(grid.coordinate(1, i));
                let depth = (level - y) / DEPTH_BLOCKS;
                let value = if self.role == Role::Depth { depth } else { v };
                *o = biomes::input(self.role, value, depth, height - y, biome).clamp(min, max);
            }
            return;
        }
        let height = v.clamp(SURFACE_BOUNDS.0, SURFACE_BOUNDS.1);
        for (i, o) in (0..).zip(out.iter_mut()) {
            let depth = covered(height, low, crate::as_f32(grid.coordinate(1, i)));
            *o = terrain_density(depth).clamp(min, max);
        }
    }

    /// [`Self::column`] of the terrain at column `[x, z]`, changed by the sculptures `placed`.
    fn sculpted_column(
        &self,
        grid: &Grid,
        at: [i32; 2],
        (v, low): (f32, f32),
        placed: &[Placed],
        out: &mut [f32],
    ) {
        let (min, max) = self.bounds();
        let height = v.clamp(SURFACE_BOUNDS.0, SURFACE_BOUNDS.1);
        let sculpts = self.model.sculpts();
        let (x, z) = (crate::as_f32(at[0]), crate::as_f32(at[1]));
        for (i, o) in (0..).zip(out.iter_mut()) {
            let y = crate::as_f32(grid.coordinate(1, i));
            let depth = sculpts.depth(placed, [x, y, z], covered(height, low, y));
            *o = terrain_density(depth).clamp(min, max);
        }
    }
}

/// How deep block `y` lies below the ground at `height` for the terrain density, with the
/// lowest ground around at `low`: as deep as it is below the ground, but at most
/// [`COVER_BLOCKS`] above `low` and no deeper than below `low` under it.
#[inline(always)]
fn covered(height: f32, low: f32, y: f32) -> f32 {
    (height - y).min((low - y).max(COVER_BLOCKS))
}

/// The terrain density `depth` blocks below the ground (negative: above it).
#[inline(always)]
fn terrain_density(depth: f32) -> f32 {
    depth * SLOPE
}

impl Density for ModelDensity {
    fn role(&self) -> Role {
        self.role
    }

    fn bounds(&self) -> (f32, f32) {
        let span = SURFACE_BOUNDS.1 - SURFACE_BOUNDS.0;
        match self.role {
            Role::Surface => SURFACE_BOUNDS,
            Role::Terrain => (-span * SLOPE, span * SLOPE),
            Role::Continentalness => (-1.2, 1.0),
            Role::Temperature | Role::Humidity | Role::Erosion | Role::Ridges => (-1.0, 1.0),
            Role::Depth => (-span / DEPTH_BLOCKS, span / DEPTH_BLOCKS),
            Role::Wrap(_) => (0.0, 0.0),
        }
    }

    fn depends_on_y(&self) -> bool {
        matches!(self.role, Role::Terrain | Role::Depth) || self.model.has_cave_biomes()
    }

    fn sample(&self, grid: &Grid, out: &mut [f32]) {
        let cy = grid.count[1] as usize;
        if out.len() != grid.len() || cy == 0 {
            return;
        }
        let field = self.field();
        let terrain = self.role == Role::Terrain;
        let underground =
            !matches!(self.role, Role::Surface | Role::Terrain) && self.model.has_cave_biomes();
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
                        *cache.get_or_fill(self.owner, at, |values| fill(&self.model, at, values))
                    };
                    let p = [point(0, 0), point(1, 0), point(0, 1), point(1, 1)];
                    let sculpted = p[0][SCULPTED] != 0.0;
                    let Some(out) = columns.next() else { continue };
                    let (dx, dz) = (bx - (i << LATTICE_SHIFT), bz - (j << LATTICE_SHIFT));
                    let at = |k: usize| bilinear(p.map(|p| p[k]), dx, dz);
                    let v = at(field);
                    let cave = underground.then(|| {
                        // The province of the nearest lattice point: borders step by 4 blocks,
                        // as the biomes do.
                        let near =
                            usize::from(2 * dx >= LATTICE) + 2 * usize::from(2 * dz >= LATTICE);
                        (
                            CaveBiome::from_index(p[near][CAVE_BIOME]),
                            at(HEIGHT),
                            at(CAVE_LEVEL),
                        )
                    });
                    let low = if !terrain {
                        v
                    } else if dx == 0 && dz == 0 {
                        self.low(cache, [i, j])
                    } else {
                        let mut low = |di: i32, dj: i32| self.low(cache, [i + di, j + dj]);
                        bilinear([low(0, 0), low(1, 0), low(0, 1), low(1, 1)], dx, dz)
                    };
                    if terrain && sculpted {
                        if !collected {
                            placed.clear();
                            let model = &*self.model;
                            model.sculpts().collect(columns_of(grid), model, placed);
                            collected = true;
                        }
                        self.sculpted_column(grid, [bx, bz], (v, low), placed, out);
                    } else {
                        self.column(grid, (v, low), cave, out);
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
    if let Some(character) = model.cave_character() {
        let (modulation, biome) =
            character.at(model, at[0] << LATTICE_SHIFT, at[1] << LATTICE_SHIFT);
        values[CAVE_BIOME] = if character.has_biomes() {
            values[CAVE_LEVEL] = character.level(
                biome,
                at.map(|c| c << LATTICE_SHIFT),
                values[HEIGHT],
                values[CAVE_LEVEL],
            );
            biome.index()
        } else {
            -1.0
        };
        values[MODULATION..MODULATION + 6].copy_from_slice(&modulation);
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

    /// The host's noise caves never reach into rock with open air beside it: in a bay of sea
    /// karst (seed `soulgen`), the terrain density of the towers stays below the caves' density
    /// above the sea floor around them, so no cave cuts a tower off at its foot.
    #[test]
    fn caves_stay_out_of_narrow_towers() {
        const CAVES: f32 = 1.5625;
        let (model, densities) = densities_of(-2_022_051_715);
        let grid = Grid {
            min: [3072, -64, -5728],
            step: [4, 8, 4],
            count: [33, 49, 33],
        };
        let mut terrain = vec![0.0; grid.len()];
        densities[1].sample(&grid, &mut terrain);
        let height = |x: i32, z: i32| model.column(x, z).height;
        let mut towers = 0;
        for (k, column) in terrain.as_chunks::<49>().0.iter().enumerate() {
            let (x, z) = (
                grid.coordinate(0, u32::try_from(k % 33).unwrap()),
                grid.coordinate(2, u32::try_from(k / 33).unwrap()),
            );
            let low = (-8..=8)
                .step_by(4)
                .flat_map(|dx| (-8..=8).step_by(4).map(move |dz| (dx, dz)))
                .filter(|&(dx, dz)| dx * dx + dz * dz <= 64)
                .map(|(dx, dz)| height(x + dx, z + dz))
                .fold(f32::INFINITY, f32::min);
            if height(x, z) > low + 20.0 {
                towers += 1;
            }
            for (i, &d) in (0..).zip(column) {
                let y = crate::as_f32(grid.coordinate(1, i));
                if y >= low - 2.0 {
                    assert!(d < CAVES, "caves may cut {x} {y} {z}: {d}");
                }
            }
        }
        assert!(towers > 10, "only {towers} tower columns");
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
        assert_eq!(one[0], 12.0 * SLOPE);
        assert_eq!(after[(4 * 9 + 4) * 49 + ((y + 64) / 8) as usize], one[0]);
    }
}
