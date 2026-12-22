//! The roles of the world model's modules (`docs/ARCHITECTURE.md`, "Modules and extension"):
//! continents, climate and hydrology have one implementation per world, landforms any number,
//! blended by weight. A world model composes them into the fields of [`crate::field`].
//!
//! A role sees the outputs of the roles before it (continents, then climate, then landforms,
//! then hydrology) through [`ColumnContext`] and the ground height, never their internals.
//! Wonder kinds ([`WonderKind`]) come after them all and see the finished column.
//! Roles are called per column, from many threads at once, and allocate nothing.

use std::fmt;

use crate::field::{ClimateSample, ColumnSample};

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
    /// The continent cell the column lies in: the land of one cell drains on its own
    /// ([`Continents::land_bounds`]).
    pub cell: [i32; 2],
}

/// A rectangle of columns, in blocks: `x0..x1` by `z0..z1`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bounds {
    /// Lowest X.
    pub x0: f64,
    /// Lowest Z.
    pub z0: f64,
    /// Highest X.
    pub x1: f64,
    /// Highest Z.
    pub z1: f64,
}

impl Bounds {
    /// Whether the two rectangles overlap.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.x0 <= other.x1 && other.x0 <= self.x1 && self.z0 <= other.z1 && other.z0 <= self.z1
    }

    /// The rectangle `margin` blocks larger on every side.
    #[must_use]
    pub fn grown(&self, margin: f64) -> Self {
        Self {
            x0: self.x0 - margin,
            z0: self.z0 - margin,
            x1: self.x1 + margin,
            z1: self.z1 + margin,
        }
    }

    /// Whether `(x, z)` lies inside.
    pub fn contains(&self, x: f64, z: f64) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.z0..=self.z1).contains(&z)
    }
}

/// Where land and ocean are and how high land rises at large scale.
pub trait Continents: Send + Sync + fmt::Debug {
    /// The column at block `(x, z)`.
    fn sample(&self, x: f64, z: f64) -> ContinentSample;

    /// A rectangle holding the land of continent cell `cell` that drains as one continent, or
    /// `None` if the cell has none (open ocean). Small islands far out at sea may lie outside.
    /// Computed on demand: callers cache what they derive from it.
    fn land_bounds(&self, cell: [i32; 2]) -> Option<Bounds>;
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

/// The land as continents, climate and landforms make it: what hydrology computes the
/// drainage of a continent on, far from the column in hand.
pub trait Land: Sync {
    /// The column at block `(x, z)` and its ground height (continents and landforms).
    fn column(&self, x: f64, z: f64) -> (ColumnContext, f32);
    /// The continent cell of block `(x, z)` ([`ContinentSample::cell`]), cheaply.
    fn cell(&self, x: f64, z: f64) -> [i32; 2];
    /// See [`Continents::land_bounds`].
    fn land_bounds(&self, cell: [i32; 2]) -> Option<Bounds>;
    /// How much a structure may start at block `(x, z)` ([`crate::field::Field::Site`]):
    /// what shapes the land there keeps clear of it.
    fn site(&self, x: f64, z: f64) -> f32;
}

/// What the hydrology module says about a column.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaterSample {
    /// See [`crate::field::Field::WaterLevel`].
    pub level: f32,
    /// See [`crate::field::Field::River`].
    pub river: f32,
    /// Blocks the river valley lowers the ground by; negative where banks are raised to hold
    /// the river's water.
    pub carve: f32,
}

/// A piece of a river between two nodes of its continent's drainage lattice; the water flows
/// from `from` to `to` along a curved course ([`crate::course`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reach {
    /// Upstream end, block `[x, z]`.
    pub from: [f64; 2],
    /// Downstream end, block `[x, z]`.
    pub to: [f64; 2],
    /// The course's direction at `from` and at `to` (Hermite tangents, blocks per whole
    /// reach). Reaches meeting at a node share its tangent, so a river bends smoothly.
    pub tangent: [[f64; 2]; 2],
    /// How far the course swings sideways from its smooth line, blocks: to the left of the flow
    /// where positive. The swing vanishes towards both ends.
    pub meander: f32,
    /// Whether the course swings to both sides in turn (an S) instead of once.
    pub s_bend: bool,
    /// Water level (Y of the surface) at `from` and at `to`; never rising downstream.
    pub level: [f32; 2],
    /// Width of the channel at `from` and at `to`, blocks: wider at a mouth (an estuary).
    pub width: [f32; 2],
    /// Depth of the channel's middle below the water level, blocks.
    pub depth: f32,
    /// Strahler order: 1 for streams without tributaries, rising where two of the same order
    /// meet.
    pub order: u8,
    /// Where along the course (`0..1`) the water falls from `level[0]` towards `level[1]` as a
    /// waterfall; `None` where it descends evenly (in one-block steps: small rapids).
    pub fall: Option<f32>,
    /// In how many even falls the water drops from `level[0]` to `level[1]`, from `fall` on,
    /// each into its own pool: 1 for one waterfall, more for a terraced cascade.
    pub steps: u8,
    /// How much deeper than the channel the plunge pool below a waterfall is, blocks.
    pub pool: f32,
    /// What else shapes the reach's channel or valley.
    pub form: Form,
}

/// A river reach's special shape ([`Reach::form`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Form {
    /// A single channel.
    #[default]
    Plain,
    /// The river widens around an island in the middle of the reach and splits into two arms.
    Island,
    /// A wide, shallow river braided by gravel bars into many channels.
    Braided,
    /// A lake beside the bend: a meander the river has cut off.
    Oxbow,
    /// The river fans out over low land into channels to the sea.
    Delta,
}

/// A lake: where the drainage fills a depression up to its outlet.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lake {
    /// A rectangle holding the lake's water.
    pub bounds: Bounds,
    /// Y of its surface: the height of its outlet.
    pub level: f32,
    /// About how much water surface it has, square blocks.
    pub area_blocks: f32,
}

/// Rivers and lakes of an area ([`Hydrology::water_bodies`]): for tools, and for placing
/// structures and paths where they fit the water.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WaterBodies {
    /// River reaches.
    pub reaches: Vec<Reach>,
    /// Lakes.
    pub lakes: Vec<Lake>,
}

impl WaterBodies {
    /// Removes every water body, keeping the memory.
    pub fn clear(&mut self) {
        self.reaches.clear();
        self.lakes.clear();
    }
}

/// Rivers and lakes: water levels and the valleys they carve.
pub trait Hydrology: Send + Sync + fmt::Debug {
    /// The column at `at` whose ground (continents and landforms) is at `ground`, on `land`.
    fn sample(&self, at: &ColumnContext, ground: f32, land: &dyn Land) -> WaterSample;

    /// Adds the rivers and lakes of `land` reaching into `area` to `out`, in a fixed order.
    fn water_bodies(&self, area: Bounds, land: &dyn Land, out: &mut WaterBodies);
}

/// The tier of a wonder: how rare and how big (`docs/design/fantasy-nature.md`, section 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WonderTier {
    /// About one per square kilometre: floating islands, volcanoes, giant arches.
    Highlight,
    /// About one per 36 km², worth an expedition: a world tree, a floating archipelago.
    Legendary,
}

/// The ground a wonder kind stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WonderGround {
    /// Dry land out of rivers, most of its footprint dry.
    Land,
    /// Shallow sea off a coast, with land within its footprint and no deep water.
    Coast,
    /// A lake above sea level: the wonder moves onto the nearest lake in reach.
    Lake,
}

/// One kind of wonder (floating islands, volcanoes, ...): where it fits and how much ground it
/// takes. The wonders module sites wonders of every kind of a world; the parts that shape them
/// (landforms, sculpts, surface materials, populate objects) ask it for the wonders of their kind.
pub trait WonderKind: Send + Sync + fmt::Debug {
    /// The kind's name in maps and the configuration (`floating_islands`).
    fn name(&self) -> &str;
    /// The tier whose cells it stands in.
    fn tier(&self) -> WonderTier;
    /// Whether it is a fantasy element, scaled by the fantasy intensity and switched off with
    /// it, or a natural one, which the calm preset keeps.
    fn fantasy(&self) -> bool;
    /// The ground it stands on.
    fn ground(&self) -> WonderGround;
    /// The smallest and largest size it may have, in blocks (what is measured depends on the
    /// kind).
    fn sizes(&self) -> (i32, i32);
    /// How well it fits at a candidate whose centre column is `column` on landform `landform`,
    /// `0..=1`: `0` never there, `1` where it fits best.
    fn weight(&self, column: &ColumnSample, landform: Option<&str>) -> f64;
    /// The radius of the ground a wonder of `size` blocks takes, its footprint: structure sites
    /// keep their clearance from it.
    fn radius(&self, size: i32) -> i32;
    /// The radius around its centre that structure sites keep their clearance from, for a
    /// wonder of `size` blocks: its footprint, unless parts of it stand off the ground and each
    /// keeps off structure sites itself.
    fn site_radius(&self, size: i32) -> i32 {
        self.radius(size)
    }
    /// Whether trees and natural features keep off its footprint.
    fn clears(&self) -> bool {
        true
    }
}
