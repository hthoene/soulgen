//! The roles of the world model's modules (`docs/ARCHITECTURE.md`, "Modules and extension"):
//! continents, climate and hydrology have one implementation per world, landforms any number,
//! blended by weight. A world model composes them into the fields of [`crate::field`].
//!
//! A role sees the outputs of the roles before it (continents, then climate, then landforms,
//! then hydrology) through [`ColumnContext`] and the ground height, never their internals.
//! Roles are called per column, from many threads at once, and allocate nothing.

use std::fmt;

use crate::field::ClimateSample;

/// What the continents module says about a column.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ContinentSample {
    /// Vanilla's `continentalness` biome input, `-1.2..=1`: below `-1.05` mushroom fields,
    /// below `-0.455` deep ocean, below `-0.19` ocean, above `-0.11` inland.
    pub continentalness: f32,
    /// The large-scale ground height, in blocks: ocean floors, shelves, the rise inland.
    pub base_height: f32,
    /// About how far the nearest coast is, in blocks: positive inland, negative at sea. Far
    /// from every coast it stays at a module-defined limit.
    pub coast_distance: f32,
}

/// Where land and ocean are and how high land rises at large scale.
pub trait Continents: Send + Sync + fmt::Debug {
    /// The column at block `(x, z)`.
    fn sample(&self, x: f64, z: f64) -> ContinentSample;
}

/// The climate: the inputs of Vanilla's biome table.
pub trait Climate: Send + Sync + fmt::Debug {
    /// The column at block `(x, z)` on `continent`.
    fn sample(&self, x: f64, z: f64, continent: &ContinentSample) -> ClimateSample;
}

/// A column as the roles after continents and climate see it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ColumnContext {
    /// Block X.
    pub x: f64,
    /// Block Z.
    pub z: f64,
    /// The continents module's output.
    pub continent: ContinentSample,
    /// The climate module's output.
    pub climate: ClimateSample,
}

/// One shape of land (plains, hills, mountains, ...). The model blends all landforms of a world
/// by their weights.
pub trait Landform: Send + Sync + fmt::Debug {
    /// The landform's name in maps and the configuration (`mountains`).
    fn name(&self) -> &str;
    /// How much this landform shapes the column, `>= 0`; weights are normalised over all
    /// landforms.
    fn weight(&self, at: &ColumnContext) -> f32;
    /// Blocks this landform adds to the continents' base height (negative: lowers it).
    fn height(&self, at: &ColumnContext) -> f32;
}

/// What the hydrology module says about a column.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaterSample {
    /// See [`crate::field::Field::WaterLevel`].
    pub level: f32,
    /// See [`crate::field::Field::River`].
    pub river: f32,
    /// Blocks the river valley lowers the ground by, `>= 0`.
    pub carve: f32,
}

/// Rivers and lakes: water levels and the valleys they carve.
pub trait Hydrology: Send + Sync + fmt::Debug {
    /// The column at `at` whose ground (continents and landforms) is at `ground`.
    fn sample(&self, at: &ColumnContext, ground: f32) -> WaterSample;
}
