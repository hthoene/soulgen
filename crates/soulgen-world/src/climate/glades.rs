//! Sub-biome glades (`docs/design/fantasy-nature.md`, B13): rare rounded patches of a
//! neighbouring biome inside large biomes, such as a flower forest in a forest, a meadow or
//! plains in a taiga, or a cherry grove in wooded hills.
//!
//! A glade only sets the humidity input to another level of Vanilla's table ([`TARGETS`]); the
//! host's table still chooses the biome, so every biome, its structures and `/locate` follow
//! Vanilla's rules. Temperature, erosion and ridges stay, so the ground and the biome's
//! context (plateau, slope, shore) do too.
//!
//! Each cell of a square grid holds at most one glade: a convex blob (a circle bent by two low
//! harmonics) whose host biome, in every input level of the table, reaches beyond its rim,
//! checked on a ring around it. A glade so never touches a biome border, a shore or the sea,
//! never splits a region into fragments and is one biome throughout. A cell tries a few spots
//! and keeps the first that fits. The model applies glades to its columns ([`crate::model`]):
//! the check needs the continents as well as the climate. Each cell's choice is cached.

use soulgen_core::cache::Cache;
use soulgen_core::role::ColumnContext;
use soulgen_core::seed::WorldSeed;
use soulgen_noise::gradient2;
use soulgen_noise::hash::{PRIME_X, PRIME_Z, lattice, mix64, unit};

use super::{ClimateConfig, SHORE};

/// Side of a glade cell in blocks: each holds at most one glade.
const CELL_BLOCKS: f64 = 640.0;
/// Spots a cell tries, in order, until a glade fits.
const TRIES: u64 = 8;
/// A glade's mean radius in blocks, smallest and largest: at least 128 blocks across, so
/// no glade is a thin part of the biome census.
const RADIUS: [f64; 2] = [72.0, 136.0];
/// Largest amplitudes of the rim's second and third harmonic, as shares of the mean radius:
/// the rim winds, yet stays convex (`a₂·3 + a₃·8 < 1`).
const LOBES: [f64; 2] = [0.18, 0.05];
/// How far the rim frays in and out, blocks, and the size of its bays and spurs: an edge as
/// ragged as the borders between biomes, not a smooth curve. Well inside [`MARGIN`].
const FRAY: (f64, f64) = (14.0, 40.0);
/// Salt of the fray's noise.
const FRAY_SALT: u64 = 0x6672_6179;
/// Blocks beyond the rim that the host biome must still cover.
const MARGIN: f64 = 32.0;
/// Directions of the first quarter of the ring on which the host biome is checked, every
/// 22.5°; the other quarters are these turned.
const RING: [(f64, f64); 4] = [
    (1.0, 0.0),
    (0.923_879_532_511_286_7, 0.382_683_432_365_089_8),
    (
        std::f64::consts::FRAC_1_SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    ),
    (0.382_683_432_365_089_8, 0.923_879_532_511_286_7),
];
/// Cells whose choice is kept: every column of a cell asks for it.
const CACHE_CAPACITY: usize = 512;

/// Borders between Vanilla's temperature levels T0 (frozen) to T4 (hot).
pub(super) const TEMPERATURE_LEVELS: [f32; 4] = [-0.45, -0.15, 0.2, 0.55];
/// Borders between Vanilla's humidity levels H0 (driest) to H4 (wettest).
pub(super) const HUMIDITY_LEVELS: [f32; 4] = [-0.35, -0.1, 0.1, 0.3];
/// Borders of Vanilla's continentalness zones: the sea and the shore, near, mid and far inland.
pub(super) const CONTINENTALNESS_LEVELS: [f32; 3] = [SHORE[0], SHORE[1], 0.3];
/// Borders between Vanilla's erosion levels E0 to E6.
pub(super) const EROSION_LEVELS: [f32; 6] = [-0.78, -0.375, -0.2225, 0.05, 0.45, 0.55];
/// Borders between the levels of the ridges input's magnitude: low, mid, high and peaks.
const RIDGES_LEVELS: [f32; 3] = [0.2666, 0.4, 0.5666];
/// The humidity a glade sets for each level: its middle, and below lush caves (`0.7`) for H4.
const HUMIDITY_AT: [f32; 5] = [-0.6, -0.22, 0.0, 0.2, 0.5];

/// The humidity level of a glade, by temperature level (rows) and humidity level (columns) of
/// the biome around it; `None`: no glades there. Comments name Vanilla's middle biomes first,
/// then its plateau biomes (higher, more rugged land); the ridges input's sign picks a variant.
const TARGETS: [[Option<u8>; 5]; 5] = [
    // Snowy taiga and taiga → snowy plains or ice spikes.
    [None, None, None, Some(0), Some(0)],
    // Forest → plains or sunflower plains, meadow or cherry grove; (old-growth) taiga →
    // plains or meadow.
    [None, None, Some(0), Some(1), Some(1)],
    // Plains, forest and birch forest → flower forest or sunflower plains, meadow or cherry
    // grove; dark forest and pale garden → forest or meadow.
    [None, Some(0), Some(0), Some(0), Some(2)],
    // Forest → savanna or savanna plateau; jungle → forest or plains.
    [None, None, Some(0), Some(2), Some(2)],
    // Wooded badlands → badlands or eroded badlands; the desert stays.
    [None, None, None, Some(0), Some(0)],
];

/// What decides a column's biome in Vanilla's table, as levels: temperature, humidity,
/// continentalness (inland zones; 0 for shores and the sea), erosion and the ridges input's
/// magnitude, and its sign (the variant). Equal in every column of one biome region; a glade
/// changes only the humidity, so the table chooses one biome throughout it.
type Host = [usize; 6];

/// The host biome of a column.
fn host(at: &ColumnContext) -> Host {
    let c = &at.climate;
    [
        level(c.temperature, &TEMPERATURE_LEVELS),
        level(c.humidity, &HUMIDITY_LEVELS),
        level(c.continentalness, &CONTINENTALNESS_LEVELS),
        level(c.erosion, &EROSION_LEVELS),
        level(c.ridges.abs(), &RIDGES_LEVELS),
        usize::from(c.ridges >= 0.0),
    ]
}

/// The level of `v` between `borders` (rising): how many of them it lies above.
pub(super) fn level(v: f32, borders: &[f32]) -> usize {
    borders.iter().filter(|b| v > **b).count()
}

/// The glades of a world.
#[derive(Debug)]
pub(crate) struct Glades {
    seed: u64,
    /// Share of cells that try to hold a glade.
    chance: f64,
    /// Each cell's glade: the outline of the try that fits and its humidity, or `None`.
    chosen: Cache<(i32, i32), Option<(Shape, f32)>>,
}

/// A glade's outline, before its host biome is checked.
#[derive(Debug, Clone, Copy)]
struct Shape {
    x: f64,
    z: f64,
    radius: f64,
    /// Second and third harmonic of the rim: amplitude times the unit vector of its phase.
    lobes: [(f64, f64); 2],
}

impl Glades {
    /// The glades of `config` (checked by the schema) for `seed`; `None` if it has none.
    pub(crate) fn new(config: &ClimateConfig, seed: WorldSeed) -> Option<Self> {
        (config.glades > 0.0).then(|| Self {
            seed: seed.derive("climate.glades"),
            chance: config.glades,
            chosen: Cache::new(CACHE_CAPACITY),
        })
    }

    /// The humidity input of the glade at block `(x, z)`, if one lies there; `context` gives
    /// any column as continents and climate make it, without glades.
    pub(crate) fn humidity(
        &self,
        x: f64,
        z: f64,
        context: impl Fn(f64, f64) -> ColumnContext,
    ) -> Option<f32> {
        let cell = (floor(x / CELL_BLOCKS), floor(z / CELL_BLOCKS));
        let h = self.hash(cell)?;
        let chosen = *self.chosen.get_or_compute(cell, || {
            (0..TRIES).find_map(|t| {
                let shape = Self::shape(cell, h, t);
                shape
                    .check(|x, z| host(&context(x, z)))
                    .map(|humidity| (shape, humidity))
            })
        });
        let (shape, humidity) = chosen?;
        let fray = || gradient2(self.seed ^ FRAY_SALT, x / FRAY.1, z / FRAY.1);
        shape
            .contains(x - shape.x, z - shape.z, fray)
            .then_some(humidity)
    }

    /// The random value of `cell`, if it tries to hold a glade.
    fn hash(&self, (cx, cz): (i32, i32)) -> Option<u64> {
        let h = mix64(self.seed ^ lattice(cx, PRIME_X) ^ lattice(cz, PRIME_Z));
        (unit(h) < self.chance).then_some(h)
    }

    /// The outline of try `t` in `cell` with the random value `h`.
    fn shape((cx, cz): (i32, i32), h: u64, t: u64) -> Shape {
        let h = mix64(h ^ t.wrapping_mul(PRIME_X));
        let draws: [f64; 9] =
            std::array::from_fn(|i| unit(mix64(h ^ u64::try_from(i + 1).unwrap_or(0))));
        let radius = RADIUS[0] + (RADIUS[1] - RADIUS[0]) * draws[0];
        // The whole glade and its ring stay inside the cell.
        let reach = radius * (1.0 + LOBES[0] + LOBES[1]) + MARGIN;
        let inside = |u: f64, corner: i32| {
            f64::from(corner) * CELL_BLOCKS + reach + (CELL_BLOCKS - 2.0 * reach) * u
        };
        let lobe = |k: usize| {
            let (c, s) = unit_vector(draws[3 + 2 * k], draws[4 + 2 * k]);
            let a = LOBES[k] * radius * (0.5 + 0.5 * draws[7 + k]);
            (a * c, a * s)
        };
        Shape {
            x: inside(draws[1], cx),
            z: inside(draws[2], cz),
            radius,
            lobes: [lobe(0), lobe(1)],
        }
    }
}

impl Shape {
    /// The rim's distance from the centre in the direction `(c, s)` (a unit vector).
    fn rim(&self, c: f64, s: f64) -> f64 {
        // cos and sin of twice and three times the direction's angle.
        let (c2, s2) = (c * c - s * s, 2.0 * c * s);
        let (c3, s3) = (c * c2 - s * s2, s * c2 + c * s2);
        let [(a2, b2), (a3, b3)] = self.lobes;
        self.radius + a2 * c2 + b2 * s2 + a3 * c3 + b3 * s3
    }

    /// Whether the offset `(dx, dz)` from the centre lies inside the rim, frayed by `fray`
    /// (`-1..=1`, noise at the column).
    fn contains(&self, dx: f64, dz: f64, fray: impl Fn() -> f64) -> bool {
        let d2 = dx * dx + dz * dz;
        let most = self.radius * (1.0 + LOBES[0] + LOBES[1]) + FRAY.0;
        if d2 >= most * most {
            return false;
        }
        let d = d2.sqrt();
        d < f64::EPSILON || d < self.rim(dx / d, dz / d) + FRAY.0 * fray()
    }

    /// The glade's humidity, if the biome at its centre lies inland, has glades ([`TARGETS`])
    /// and covers a ring [`MARGIN`] blocks beyond the rim.
    fn check(&self, host: impl Fn(f64, f64) -> Host) -> Option<f32> {
        let biome = host(self.x, self.z);
        if biome[2] == 0 {
            return None;
        }
        let target = TARGETS
            .get(biome[0])
            .and_then(|row| row.get(biome[1]))
            .copied()
            .flatten()?;
        let fits = RING.iter().all(|&(c, s)| {
            [(c, s), (-s, c), (-c, -s), (s, -c)]
                .into_iter()
                .all(|(c, s)| {
                    let r = self.rim(c, s) + MARGIN;
                    host(self.x + r * c, self.z + r * s) == biome
                })
        });
        fits.then(|| HUMIDITY_AT[usize::from(target)])
    }
}

/// A unit vector from two uniform values in `[0, 1)`: the direction of a random point in the
/// square around the origin, which is enough for the phase of a rim's lobe.
fn unit_vector(u: f64, v: f64) -> (f64, f64) {
    let (x, z) = (2.0 * u - 1.0, 2.0 * v - 1.0);
    let length = (x * x + z * z).sqrt();
    if length < 1e-9 {
        (1.0, 0.0)
    } else {
        (x / length, z / length)
    }
}

/// The largest integer at most `v`, saturating.
#[expect(
    clippy::cast_possible_truncation,
    reason = "saturating on purpose: block coordinates over the cell size"
)]
fn floor(v: f64) -> i32 {
    v.floor() as i32
}

#[cfg(test)]
mod tests {
    use soulgen_core::field::ClimateSample;
    use soulgen_core::role::ContinentSample;

    use super::*;

    /// A column of temperature level T2 with `humidity`, at `continentalness`.
    fn column(humidity: f32, continentalness: f32) -> ColumnContext {
        ColumnContext {
            continent: ContinentSample {
                continentalness,
                ..ContinentSample::default()
            },
            climate: ClimateSample {
                temperature: 0.0,
                humidity,
                continentalness,
                erosion: 0.0,
                ridges: 0.3,
            },
            ..ColumnContext::default()
        }
    }

    /// Glades of every column in a square of `side` blocks around 0,0, every 8 blocks.
    fn scan(context: impl Fn(f64, f64) -> ColumnContext) -> Vec<(f64, f64, f32)> {
        let glades = Glades::new(&ClimateConfig::default(), WorldSeed::new(5)).unwrap();
        let mut out = Vec::new();
        for z in (-12_000..12_000).step_by(8) {
            for x in (-12_000..12_000).step_by(8) {
                let (x, z) = (f64::from(x), f64::from(z));
                if let Some(h) = glades.humidity(x, z, &context) {
                    out.push((x, z, h));
                }
            }
        }
        out
    }

    /// In a forest (T2, H2) glades are flower forests (H0), cover about a tenth of it and
    /// keep away from a border with a birch forest (H3), whose glades are flower forests too;
    /// the sea and the beaches get none.
    #[test]
    fn glades_lie_inside_inland_biomes() {
        let forest = scan(|_, _| column(0.0, 0.5));
        assert!(forest.iter().all(|g| g.2 == HUMIDITY_AT[0]));
        // 6 to 12% of the 3000 × 3000 columns.
        assert!(
            (540_000..1_080_000).contains(&forest.len()),
            "{}",
            forest.len()
        );

        let border = scan(|x, _| column(if x < 0.0 { 0.0 } else { 0.2 }, 0.5));
        assert_ne!(border.len(), 0);
        assert!(border.iter().all(|g| g.0.abs() > MARGIN), "{border:?}");

        assert_eq!(scan(|_, _| column(0.0, -0.15)).len(), 0);
    }
}
