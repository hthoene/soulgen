//! Density functions: SoulGen's terrain and climate as values at block positions, sampled by
//! Soulshale's built-in noise step in place of Vanilla's inputs of the same role.
//!
//! A density function says what it is ([`Role`]) in SoulGen's terms; the plugin maps each role
//! to the inputs of the host dimension's noise router.

use std::fmt;

/// What a density function's values mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    /// Y of the ground surface in blocks, per column (see [`crate::field::Field::Height`]).
    Surface,
    /// The terrain's 3D density: positive in solid ground, negative in air, zero at the surface.
    Terrain,
    /// See [`crate::field::Field::Temperature`].
    Temperature,
    /// See [`crate::field::Field::Humidity`].
    Humidity,
    /// See [`crate::field::Field::Continentalness`].
    Continentalness,
    /// See [`crate::field::Field::Erosion`].
    Erosion,
    /// See [`crate::field::Field::Ridges`].
    Ridges,
    /// Vanilla's `depth` biome input, per block: how deep a position lies in units of 128
    /// blocks below the level from which the biome table counts its cave biomes, negative
    /// above it.
    Depth,
}

/// Regular grid of block positions: `count` points per axis (X, Y, Z) from `min`, `step` blocks
/// apart. Values are in the order Y fastest, then X, then Z.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    /// The first point.
    pub min: [i32; 3],
    /// Blocks between points per axis (positive).
    pub step: [i32; 3],
    /// Points per axis.
    pub count: [u32; 3],
}

impl Grid {
    /// The number of points.
    pub fn len(&self) -> usize {
        self.count.iter().map(|&c| c as usize).product()
    }

    /// Whether it has no points.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The coordinate of point `i` along `axis` (0 X, 1 Y, 2 Z).
    #[inline(always)]
    pub fn coordinate(&self, axis: usize, i: u32) -> i32 {
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grids lie inside the world, whose coordinates fit an i32"
        )]
        self.min[axis].wrapping_add(self.step[axis].wrapping_mul(i as i32))
    }
}

/// A density function: a pure function of position (and the world it was built for). Called
/// from many threads at once on whole grids, never per block.
pub trait Density: Send + Sync + fmt::Debug {
    /// What its values mean.
    fn role(&self) -> Role;
    /// The smallest and largest value it can return; the host skips sampling where these
    /// bounds already decide the result.
    fn bounds(&self) -> (f32, f32);
    /// Whether its value depends on Y; without, the host samples it once per column.
    fn depends_on_y(&self) -> bool;
    /// Writes the value at each point of `grid` to `out` (`grid.len()` entries, grid order).
    fn sample(&self, grid: &Grid, out: &mut [f32]);
}
