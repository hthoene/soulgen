//! The world model's 2D fields: per column the ground height, the water level, rivers, the
//! climate (the inputs of Vanilla's biome table) and the landform.
//!
//! [`WorldModel`] is what tools and tests sample without a server (`docs/ARCHITECTURE.md`,
//! "Headless generation and tools"); the terrain's density functions and hooks read the same
//! values per chunk. [`FieldMaps::sample`] samples whole areas in batches on several threads,
//! storing only the fields asked for.
//!
//! The modules behind the model (continents, climate, hydrology, landforms; [`crate::role`])
//! change what the fields contain, never this interface.

use std::fmt;
use std::sync::{Mutex, PoisonError};

use crate::role::{Bounds, WaterBodies};

/// One 2D field of the world model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    /// Y of the ground surface, in blocks (fractional: the surface lies between blocks).
    Height,
    /// Y of the surface of the water the column belongs to: sea level in and near oceans, a
    /// river's or lake's level along them. The column is under water where it is above
    /// [`Field::Height`].
    WaterLevel,
    /// How much the column lies in a river: 1 in the channel, falling to 0 across its banks
    /// and floodplain, 0 elsewhere.
    River,
    /// Vanilla's `temperature` biome input, `-1..=1`.
    Temperature,
    /// Vanilla's `vegetation` (humidity) biome input, `-1..=1`.
    Humidity,
    /// Vanilla's `continentalness` biome input, `-1.2..=1`: below `-1.05` mushroom fields,
    /// below `-0.455` deep ocean, below `-0.19` ocean, above `-0.11` inland.
    Continentalness,
    /// Vanilla's `erosion` biome input, `-1..=1`: low values are rugged, high values flat.
    Erosion,
    /// Vanilla's `weirdness` biome input (ridges), `-1..=1`.
    Ridges,
    /// The dominant landform, as its index ([`WorldModel::landform_name`]).
    Landform,
    /// How much the column belongs to the building ground of a structure: 1 where a site
    /// levels the ground fully, falling to 0 across its blend ring, 0 elsewhere. Natural
    /// features keep off where it is above 0.
    Site,
    /// Y of the ground as landforms, structure sites and rivers make it, before the wonders
    /// shaped into it (volcano cones, cenotes, sea karst): what those are sited from. A sample
    /// without [`Field::Height`] leaves their water out too.
    Ground,
}

impl Field {
    /// Every field.
    pub const ALL: [Self; 11] = [
        Self::Height,
        Self::WaterLevel,
        Self::River,
        Self::Temperature,
        Self::Humidity,
        Self::Continentalness,
        Self::Erosion,
        Self::Ridges,
        Self::Landform,
        Self::Site,
        Self::Ground,
    ];

    /// The field's name in tools and on the command line (`water_level`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Height => "height",
            Self::WaterLevel => "water_level",
            Self::River => "river",
            Self::Temperature => "temperature",
            Self::Humidity => "humidity",
            Self::Continentalness => "continentalness",
            Self::Erosion => "erosion",
            Self::Ridges => "ridges",
            Self::Landform => "landform",
            Self::Site => "site",
            Self::Ground => "ground",
        }
    }

    /// The field of a [`Field::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }

    const fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// A set of fields: which ones a sample has to compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FieldSet(u16);

impl FieldSet {
    /// No field.
    pub const EMPTY: Self = Self(0);
    /// Every field.
    pub const ALL: Self = Self::of(&Field::ALL);

    /// The set of `fields`.
    pub const fn of(fields: &[Field]) -> Self {
        let mut bits = 0;
        let mut i = 0;
        while i < fields.len() {
            bits |= fields[i].bit();
            i += 1;
        }
        Self(bits)
    }

    /// The set with `field` added.
    #[must_use]
    pub const fn with(self, field: Field) -> Self {
        Self(self.0 | field.bit())
    }

    /// The fields of both sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether `field` is in the set.
    pub const fn contains(self, field: Field) -> bool {
        self.0 & field.bit() != 0
    }

    /// Whether any of `fields` is in the set.
    pub const fn contains_any(self, fields: Self) -> bool {
        self.0 & fields.0 != 0
    }

    /// The fields of the set, in the order of [`Field::ALL`].
    pub fn iter(self) -> impl Iterator<Item = Field> {
        Field::ALL.into_iter().filter(move |f| self.contains(*f))
    }
}

/// The climate of a column: the inputs of Vanilla's biome table, each `-1..=1` (continentalness
/// down to `-1.2`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ClimateSample {
    /// See [`Field::Temperature`].
    pub temperature: f32,
    /// See [`Field::Humidity`].
    pub humidity: f32,
    /// See [`Field::Continentalness`].
    pub continentalness: f32,
    /// See [`Field::Erosion`].
    pub erosion: f32,
    /// See [`Field::Ridges`].
    pub ridges: f32,
}

/// Every field of one column. Fields a sample was not asked for hold unspecified values.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ColumnSample {
    /// See [`Field::Height`].
    pub height: f32,
    /// See [`Field::WaterLevel`].
    pub water_level: f32,
    /// See [`Field::River`].
    pub river: f32,
    /// The climate fields.
    pub climate: ClimateSample,
    /// See [`Field::Landform`].
    pub landform: u16,
    /// See [`Field::Site`].
    pub site: f32,
    /// See [`Field::Ground`].
    pub ground: f32,
}

impl ColumnSample {
    /// The value of `field`.
    pub fn get(&self, field: Field) -> f32 {
        match field {
            Field::Height => self.height,
            Field::WaterLevel => self.water_level,
            Field::River => self.river,
            Field::Temperature => self.climate.temperature,
            Field::Humidity => self.climate.humidity,
            Field::Continentalness => self.climate.continentalness,
            Field::Erosion => self.climate.erosion,
            Field::Ridges => self.climate.ridges,
            Field::Landform => f32::from(self.landform),
            Field::Site => self.site,
            Field::Ground => self.ground,
        }
    }
}

/// A world's model of its terrain as 2D fields: a pure function of (seed, configuration,
/// column), immutable and shared by every thread.
pub trait WorldModel: Send + Sync + fmt::Debug {
    /// The world's sea level (Y of the ocean surface).
    fn sea_level(&self) -> i32;

    /// The name of landform `index` (`None` past the last).
    fn landform_name(&self, index: u16) -> Option<&str>;

    /// Writes the fields `fields` of the columns at `positions` (block `[x, z]`) to `out` (same
    /// length; extra entries on either side are left alone). Computing a batch at once lets the
    /// model share work between neighbouring columns.
    fn sample(&self, positions: &[[i32; 2]], fields: FieldSet, out: &mut [ColumnSample]);

    /// Adds the rivers and lakes reaching into `area` to `out` (none without hydrology).
    fn water_bodies(&self, area: Bounds, out: &mut WaterBodies) {
        let _ = (area, out);
    }

    /// Every field of the column at `(x, z)`.
    fn column(&self, x: i32, z: i32) -> ColumnSample {
        let mut out = [ColumnSample::default()];
        self.sample(&[[x, z]], FieldSet::ALL, &mut out);
        out[0]
    }
}

/// Columns on a regular grid: `width × depth` columns from `(x0, z0)`, `step` blocks apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    /// X of the first column.
    pub x0: i32,
    /// Z of the first column.
    pub z0: i32,
    /// Columns along X.
    pub width: usize,
    /// Columns along Z.
    pub depth: usize,
    /// Blocks between neighbouring columns (at least 1).
    pub step: i32,
}

impl Grid {
    /// X of column `i` (saturating at the ends of `i32`).
    pub fn x(&self, i: usize) -> i32 {
        offset(self.x0, i, self.step)
    }

    /// Z of row `j` (saturating at the ends of `i32`).
    pub fn z(&self, j: usize) -> i32 {
        offset(self.z0, j, self.step)
    }
}

fn offset(start: i32, index: usize, step: i32) -> i32 {
    let index = i32::try_from(index).unwrap_or(i32::MAX);
    start.saturating_add(index.saturating_mul(step.max(1)))
}

/// Rows a thread samples per job: small enough to share the work evenly.
const ROWS_PER_JOB: usize = 4;

/// Some fields of a grid of columns, sampled from a [`WorldModel`].
///
/// Memory: one `f32` per column and field asked for; while sampling, each thread holds one row
/// of positions and samples besides.
#[derive(Debug, Clone)]
pub struct FieldMaps {
    grid: Grid,
    fields: FieldSet,
    /// The fields of the set in order: the slot of a field in a row.
    slots: Vec<Field>,
    /// Row by row; in a row, field by field (slot order); in a field, column by column.
    values: Vec<f32>,
}

impl FieldMaps {
    /// Samples `fields` of every column of `grid` from `model` on `threads` threads (the
    /// calling one among them). The result does not depend on the number of threads.
    pub fn sample(model: &dyn WorldModel, grid: Grid, fields: FieldSet, threads: usize) -> Self {
        let slots: Vec<Field> = fields.iter().collect();
        let row_len = grid.width * slots.len();
        let mut values = vec![0.0; row_len * grid.depth];
        if row_len > 0 {
            let jobs = Mutex::new(values.chunks_mut(row_len * ROWS_PER_JOB).enumerate());
            let work = || sample_jobs(model, grid, fields, &slots, &jobs);
            let threads = threads.clamp(1, grid.depth.div_ceil(ROWS_PER_JOB).max(1));
            std::thread::scope(|scope| {
                for _ in 1..threads {
                    scope.spawn(work);
                }
                work();
            });
        }
        Self {
            grid,
            fields,
            slots,
            values,
        }
    }

    /// The grid sampled.
    pub fn grid(&self) -> Grid {
        self.grid
    }

    /// The fields sampled.
    pub fn fields(&self) -> FieldSet {
        self.fields
    }

    /// Row `j` of `field` (empty if it was not sampled or `j` is past the last row).
    pub fn row(&self, field: Field, j: usize) -> &[f32] {
        let Some(slot) = self.slots.iter().position(|f| *f == field) else {
            return &[];
        };
        let width = self.grid.width;
        let start = (j * self.slots.len() + slot) * width;
        self.values.get(start..start + width).unwrap_or(&[])
    }

    /// The value of `field` at column `(i, j)` of the grid (0 if not sampled or outside).
    pub fn get(&self, field: Field, i: usize, j: usize) -> f32 {
        self.row(field, j).get(i).copied().unwrap_or(0.0)
    }
}

/// One thread's share of [`FieldMaps::sample`]: takes jobs (bands of rows) until none is left.
fn sample_jobs<'a>(
    model: &dyn WorldModel,
    grid: Grid,
    fields: FieldSet,
    slots: &[Field],
    jobs: &Mutex<impl Iterator<Item = (usize, &'a mut [f32])>>,
) {
    let width = grid.width;
    let mut positions = Vec::with_capacity(width);
    let mut samples = vec![ColumnSample::default(); width];
    loop {
        let next = jobs.lock().unwrap_or_else(PoisonError::into_inner).next();
        let Some((job, band)) = next else {
            return;
        };
        for (r, row) in band.chunks_mut(width * slots.len()).enumerate() {
            let z = grid.z(job * ROWS_PER_JOB + r);
            positions.clear();
            positions.extend((0..width).map(|i| [grid.x(i), z]));
            model.sample(&positions, fields, &mut samples);
            for (field, out) in slots.iter().zip(row.chunks_mut(width)) {
                for (value, sample) in out.iter_mut().zip(&samples) {
                    *value = sample.get(*field);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Height `x + 2z`, landform `z`: easy to check.
    #[derive(Debug)]
    struct Plane;

    impl WorldModel for Plane {
        fn sea_level(&self) -> i32 {
            63
        }

        fn landform_name(&self, _: u16) -> Option<&str> {
            None
        }

        fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
            for ([x, z], o) in positions.iter().zip(out) {
                o.height = f32::from(i16::try_from(x + 2 * z).unwrap());
                o.landform = u16::try_from(*z).unwrap();
            }
        }
    }

    #[test]
    fn maps_hold_the_fields_asked_for_independent_of_threads() {
        let grid = Grid {
            x0: -10,
            z0: 4,
            width: 7,
            depth: 23,
            step: 3,
        };
        let fields = FieldSet::of(&[Field::Landform, Field::Height]);
        let one = FieldMaps::sample(&Plane, grid, fields, 1);
        let many = FieldMaps::sample(&Plane, grid, fields, 8);
        assert_eq!(one.values, many.values);
        assert_eq!(one.get(Field::Height, 2, 1), 10.0);
        assert_eq!(one.get(Field::Landform, 6, 22), 70.0);
        assert_eq!(one.row(Field::River, 0), &[] as &[f32]);
        assert_eq!(one.row(Field::Height, 23), &[] as &[f32]);
        assert_eq!(Plane.column(1, 1).height, 3.0);
    }

    #[test]
    fn names_round_trip() {
        for field in Field::ALL {
            assert_eq!(Field::from_name(field.name()), Some(field));
        }
        assert_eq!(FieldSet::ALL.iter().count(), Field::ALL.len());
    }
}
