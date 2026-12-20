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
    /// A function of the host that SoulGen changes instead of replacing ([`Wrapped`]).
    Wrap(Wrapped),
}

impl Role {
    /// Whether it wraps a host function: its [`Density::sample`] finds the host's values in
    /// `out` and writes its own in their place.
    pub const fn wraps(self) -> bool {
        matches!(self, Role::Wrap(_))
    }
}

/// A function of the host's noise settings that SoulGen wraps: the host computes it as
/// Vanilla does and SoulGen changes the values. A [`Density`] of such a role finds the host's
/// value of each point in `out` and writes its own in its place (returning it unchanged keeps
/// the host's world block for block); its [`Density::bounds`] bound only the values it writes
/// in place of its input (the host widens them by the input's bounds) and
/// [`Density::depends_on_y`] says only its own dependence (the host adds the input's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Wrapped {
    /// The cave entrances, which every depth of the cave formula reads (negative: air):
    /// carving writes `min(input, carve)`; scaling changes how many entrance caves there are.
    CaveEntrances,
    /// The cave pillars (rock where at least 0.03): filling writes `max(input, fill)`.
    CavePillars,
    /// The noodle caves, applied per block after the interpolation (negative: air): raising
    /// the value closes them, lowering it widens them.
    CaveNoodle,
    /// The spaghetti caves' 2D part (negative: air): raising the value closes them.
    CaveSpaghetti2d,
    /// The aquifers' barrier noise: higher values keep more rock between fluids of different
    /// levels.
    AquiferBarrier,
    /// The aquifers' floodedness per aquifer cell: high values flood a cell up to the
    /// surface, low values keep it dry or at a deep level.
    AquiferFloodedness,
    /// The aquifers' spread of fluid levels between neighbouring cells.
    AquiferSpread,
    /// The aquifers' lava noise: deep cells whose value is high hold lava instead of water.
    AquiferLava,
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
/// from many threads at once on whole grids, never per block (but the host may ask single
/// points of a [`Wrapped`] aquifer role).
pub trait Density: Send + Sync + fmt::Debug {
    /// What its values mean.
    fn role(&self) -> Role;
    /// The smallest and largest value it can return; the host skips sampling where these
    /// bounds already decide the result. For a [`Wrapped`] role: of the values it writes in
    /// place of its input.
    fn bounds(&self) -> (f32, f32);
    /// Whether its value depends on Y; without, the host samples it once per column.
    fn depends_on_y(&self) -> bool;
    /// Writes the value at each point of `grid` to `out` (`grid.len()` entries, grid order).
    /// For a [`Wrapped`] role `out` holds the host's values on entry.
    fn sample(&self, grid: &Grid, out: &mut [f32]);
}
