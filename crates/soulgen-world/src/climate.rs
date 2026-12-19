//! Climate: temperature, humidity, erosion and ridges, the inputs from which Vanilla's biome
//! table (the built-in biome source) chooses every biome; continentalness comes from the
//! continents. It does not choose biomes itself: the host's table does, so every Vanilla biome,
//! its structures and `/locate` stay as they are.
//!
//! Each input is smooth fractal noise, bent by a domain warp, mapped through its own quantiles
//! (measured once per world) onto the levels of the table: each level gets a fixed share of the
//! world, whatever the seed and the scale, so every biome the table holds keeps its chance.
//! Smooth noise mapped monotonically never jumps between distant levels: frozen and hot land
//! are always apart by the cold, temperate and warm levels between them.
//!
//! Erosion rises towards the coast ([`coastal_erosion`]): coasts are mostly lowland, and the
//! table's peaks, where the landforms raise mountains, lie inland.
//!
//! [`ClimateConfig::biome_scale`] stretches every input's wavelengths: biomes grow by that
//! factor in each direction. Rivers are not this module's: off rivers the ridges input stays
//! out of the table's valley level, and [`along_river`] lowers it into that level where the
//! hydrology runs a river, so the table chooses `river` and `frozen_river` exactly there.

use soulgen_config::{Problems, Section};
use soulgen_core::field::ClimateSample;
use soulgen_core::role::{Climate, ContinentSample};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::mix64;
use soulgen_noise::{Fractal, FractalParams, Warp};

use crate::continents::interpolate;

/// Temperature levels by share of the world (cumulative share → input): below `-0.8` (ice
/// caves under frozen seas), frozen, cold, temperate, warm and hot.
const TEMPERATURE: [(f64, f64); 7] = [
    (0.0, -1.0),
    (0.03, -0.8),
    (0.14, -0.45),
    (0.34, -0.15),
    (0.62, 0.2),
    (0.82, 0.55),
    (1.0, 1.0),
];
/// Humidity levels, driest to wettest; above `0.7` lush caves grow.
const HUMIDITY: [(f64, f64); 7] = [
    (0.0, -1.0),
    (0.18, -0.35),
    (0.38, -0.1),
    (0.6, 0.1),
    (0.8, 0.3),
    (0.94, 0.7),
    (1.0, 1.0),
];
/// Erosion levels E0 (rugged: peaks) to E6 (flat: swamps).
const EROSION: [(f64, f64); 8] = [
    (0.0, -1.0),
    (0.08, -0.78),
    (0.25, -0.375),
    (0.38, -0.2225),
    (0.58, 0.05),
    (0.82, 0.45),
    (0.88, 0.55),
    (1.0, 1.0),
];
/// The ridges input's magnitude: low, mid, high, peaks, high, mid levels. It starts above
/// [`VALLEY`], the valley level that only rivers get.
const RIDGES: [(f64, f64); 7] = [
    (0.0, 0.06),
    (0.22, 0.2666),
    (0.42, 0.4),
    (0.6, 0.5666),
    (0.8, 0.7666),
    (0.93, 0.9333),
    (1.0, 1.0),
];
/// The table's valley level: rivers where the ridges input's magnitude is below this.
pub const VALLEY: f32 = 0.05;

/// Continentalness from the coast to where [`coastal_erosion`] stops raising erosion.
const COAST: [f32; 2] = [-0.19, 0.3];
/// How much erosion rises at the coast, as a share of its distance to 1.
const COAST_EROSION: f32 = 0.3;

/// Vanilla's wavelength of each input's largest octave, in blocks: temperature, humidity,
/// erosion, ridges. [`ClimateConfig::biome_scale`] multiplies them.
const WAVELENGTH_BLOCKS: [f64; 4] = [4096.0, 1536.0, 2048.0, 640.0];
/// Octaves of each input: few, so levels lie in wide smooth zones.
const OCTAVES: [u8; 4] = [3, 3, 4, 4];
/// How far the warp moves positions, as a share of an input's wavelength.
const WARP_SHARE: f64 = 0.25;
/// Points per side of the grid on which an input's quantiles are measured.
const QUANTILE_GRID: u32 = 64;
/// Spacing of that grid in wavelengths: far enough apart that the points are nearly independent.
const QUANTILE_SPACING: f64 = 1.37;

soulgen_config::options! {
    /// Climate: temperature, humidity and the other inputs from which Vanilla's biome table
    /// chooses each biome, and how large biomes are.
    pub struct ClimateConfig {
        /// How much larger biomes are than Vanilla's, as a factor of their width: 1 gives
        /// Vanilla's sizes, 3 biomes three times as wide (nine times the area). The nearest
        /// biome of each kind is about this factor farther away than in Vanilla.
        pub biome_scale: f64 = 3.0, 0.5..=8.0;
    }
}

impl Section for ClimateConfig {
    const NAME: &'static str = "climate";

    fn rules(&self, _: &mut Problems) {}
}

/// The ridges input along a river: lowered into the table's valley level ([`VALLEY`]) where
/// `river` (see [`soulgen_core::field::Field::River`]) is high, keeping its sign, so the table
/// chooses `river`, `frozen_river` or, at rugged coasts, `stony_shore` there.
pub fn along_river(ridges: f32, river: f32) -> f32 {
    let t = ((river - 0.2) / 0.4).clamp(0.0, 1.0);
    let lowered = 1.0 - t * t * (3.0 - 2.0 * t);
    ridges * lowered
}

/// Erosion raised towards the coast, by up to [`COAST_EROSION`] of its distance to 1: coasts
/// are mostly lowland and the most rugged land (peaks) lies inland, where the continents and
/// landforms raise the ground; rugged coasts (stony shores) stay.
fn coastal_erosion(erosion: f32, continentalness: f32) -> f32 {
    let t = ((continentalness - COAST[0]) / (COAST[1] - COAST[0])).clamp(0.0, 1.0);
    let coast = 1.0 - t * t * (3.0 - 2.0 * t);
    erosion + (1.0 - erosion) * COAST_EROSION * coast
}

/// The climate: one quantile-mapped fractal per input.
#[derive(Debug)]
pub(crate) struct ZonedClimate {
    temperature: Input,
    humidity: Input,
    erosion: Input,
    ridges: Input,
}

impl ZonedClimate {
    /// The climate of `config` (checked by the schema) for `seed`.
    pub(crate) fn new(config: &ClimateConfig, seed: WorldSeed) -> Self {
        let seed = seed.derive("climate");
        let scale = config.biome_scale;
        let input = |part: u8, levels: &[(f64, f64)], magnitude: bool| {
            let index = usize::from(part);
            Input::new(
                mix64(seed ^ (u64::from(part) + 1)),
                WAVELENGTH_BLOCKS[index] * scale,
                OCTAVES[index],
                levels,
                magnitude,
            )
        };
        Self {
            temperature: input(0, &TEMPERATURE, false),
            humidity: input(1, &HUMIDITY, false),
            erosion: input(2, &EROSION, false),
            ridges: input(3, &RIDGES, true),
        }
    }
}

impl Climate for ZonedClimate {
    fn sample(&self, x: f64, z: f64, continent: &ContinentSample) -> ClimateSample {
        ClimateSample {
            temperature: self.temperature.sample(x, z),
            humidity: self.humidity.sample(x, z),
            continentalness: continent.continentalness,
            erosion: coastal_erosion(self.erosion.sample(x, z), continent.continentalness),
            ridges: self.ridges.sample(x, z),
        }
    }
}

/// One biome input: warped fractal noise mapped through its measured quantiles onto levels.
#[derive(Debug)]
struct Input {
    noise: Fractal,
    warp: Warp,
    /// Maps the noise's magnitude, not its value, and keeps its sign (the ridges input).
    magnitude: bool,
    /// `(noise, input)`, both rising.
    knots: Vec<(f64, f64)>,
}

impl Input {
    /// Noise of `wavelength` blocks and `octaves`, giving each level of `levels` (cumulative
    /// share → input) its share.
    fn new(
        seed: u64,
        wavelength: f64,
        octaves: u8,
        levels: &[(f64, f64)],
        magnitude: bool,
    ) -> Self {
        let params = FractalParams {
            octaves,
            frequency: 1.0 / wavelength,
            ..FractalParams::default()
        };
        let warp_params = FractalParams {
            octaves: 2,
            frequency: 2.0 / wavelength,
            ..FractalParams::default()
        };
        let mut input = Self {
            noise: Fractal::new(mix64(seed), params),
            warp: Warp::new(mix64(seed ^ 0x5eed), warp_params, wavelength * WARP_SHARE),
            magnitude,
            knots: Vec::new(),
        };
        let spacing = wavelength * QUANTILE_SPACING;
        let mut values: Vec<f64> = (0..QUANTILE_GRID * QUANTILE_GRID)
            .map(|k| {
                let (i, j) = (f64::from(k % QUANTILE_GRID), f64::from(k / QUANTILE_GRID));
                input.raw(
                    i * spacing + 0.31 * wavelength,
                    j * spacing - 0.17 * wavelength,
                )
            })
            .collect();
        values.sort_by(f64::total_cmp);
        let last = values.len() - 1;
        let mut previous = f64::NEG_INFINITY;
        for &(share, level) in levels {
            let rank = (share * as_f64(last)).round();
            let at = values.get(as_index(rank)).copied().unwrap_or(0.0);
            // Strictly rising, so no level has zero width.
            let at = at.max(previous + 1e-9);
            input.knots.push((at, level));
            previous = at;
        }
        input
    }

    /// The noise at `(x, z)` (its magnitude for a magnitude input).
    fn raw(&self, x: f64, z: f64) -> f64 {
        let (wx, wz) = self.warp.warp2(x, z);
        let v = self.noise.sample2(wx, wz);
        if self.magnitude { v.abs() } else { v }
    }

    fn sample(&self, x: f64, z: f64) -> f32 {
        let (wx, wz) = self.warp.warp2(x, z);
        let v = self.noise.sample2(wx, wz);
        let level = if self.magnitude {
            interpolate(&self.knots, v.abs()).copysign(v)
        } else {
            interpolate(&self.knots, v)
        };
        crate::to_f32(level)
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "sample counts are a few thousand"
)]
fn as_f64(n: usize) -> f64 {
    n as f64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a rounded rank between 0 and the sample count"
)]
fn as_index(rank: f64) -> usize {
    rank.max(0.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: WorldSeed = WorldSeed::new(-4_172_144_997_902_289_642);

    fn climate(scale: f64) -> ZonedClimate {
        ZonedClimate::new(&ClimateConfig { biome_scale: scale }, SEED)
    }

    /// The climate far inland, where the coast does not change it.
    fn at(climate: &ZonedClimate, x: i32, z: i32) -> ClimateSample {
        let inland = ContinentSample {
            continentalness: 1.0,
            ..ContinentSample::default()
        };
        climate.sample(f64::from(x), f64::from(z), &inland)
    }

    #[test]
    fn defaults_are_valid_and_bad_values_are_reported() {
        let schema = crate::config::schema();
        let config = schema.resolve("default", None).unwrap();
        assert_eq!(
            config.section::<ClimateConfig>().unwrap(),
            ClimateConfig::default()
        );
        let problems = schema
            .resolve("default", Some(("t.toml", "[climate]\nbiome_scale = 20\n")))
            .unwrap_err()
            .0;
        assert_eq!(problems, ["climate.biome_scale: 20 is above 8"]);
    }

    #[test]
    fn columns_are_deterministic_and_depend_on_the_seed() {
        let (a, b) = (climate(3.0), climate(3.0));
        let other = ZonedClimate::new(&ClimateConfig::default(), WorldSeed::new(7));
        let mut differs = 0;
        for i in 0..1000 {
            let (x, z) = (i * 397 - 90_000, i * -261 + 30_000);
            assert_eq!(at(&a, x, z), at(&b, x, z));
            differs += usize::from(at(&a, x, z) != at(&other, x, z));
        }
        assert!(differs > 990, "{differs}");
    }

    /// Each level gets about its share, at any scale; ridges stay out of the valley level.
    #[test]
    fn levels_get_their_shares_and_valleys_are_left_to_rivers() {
        for scale in [1.0, 3.0] {
            let climate = climate(scale);
            let (mut frozen, mut hot, mut humid, mut flat, mut total) = (0, 0, 0, 0, 0);
            let step = if scale > 2.0 { 768 } else { 256 };
            for z in (-131_072..131_072).step_by(step) {
                for x in (-131_072..131_072).step_by(step) {
                    let c = at(&climate, x, z);
                    frozen += u32::from(c.temperature < -0.45);
                    hot += u32::from(c.temperature > 0.55);
                    humid += u32::from(c.humidity > 0.7);
                    flat += u32::from(c.erosion > 0.55);
                    assert!(c.ridges.abs() > VALLEY, "{x} {z} {c:?}");
                    total += 1;
                }
            }
            let share = |n: u32| f64::from(n) / f64::from(total);
            for (name, n, want) in [
                ("frozen", frozen, 0.14),
                ("hot", hot, 0.18),
                ("humid", humid, 0.06),
                ("flat", flat, 0.12),
            ] {
                assert!(
                    (share(n) - want).abs() < want * 0.35,
                    "scale {scale} {name}: {}",
                    share(n)
                );
            }
        }
    }

    /// Frozen and warm land never touch: a temperature step of 64 blocks never crosses the
    /// cold and temperate levels at once.
    #[test]
    fn frozen_and_warm_are_never_neighbours() {
        let climate = climate(1.0);
        let level = |t: f32| [-0.45, -0.15, 0.2, 0.55].iter().filter(|l| t > **l).count();
        for z in (-40_000..40_000).step_by(1024) {
            let mut previous = level(at(&climate, -40_000, z).temperature);
            for x in (-40_000..40_000).step_by(64) {
                let here = level(at(&climate, x, z).temperature);
                assert!(here.abs_diff(previous) <= 1, "{x} {z}");
                previous = here;
            }
        }
    }

    #[test]
    fn larger_scales_make_larger_zones() {
        // Level changes along a line: fewer at a larger scale.
        let changes = |climate: &ZonedClimate| {
            let mut previous = at(climate, -60_000, 0).humidity > 0.1;
            let mut n = 0;
            for x in (-60_000..60_000).step_by(32) {
                let here = at(climate, x, 0).humidity > 0.1;
                n += u32::from(here != previous);
                previous = here;
            }
            n
        };
        let (small, large) = (changes(&climate(1.0)), changes(&climate(3.0)));
        assert!(large * 2 < small, "{small} {large}");
    }

    #[test]
    fn coasts_are_less_rugged_but_keep_stony_shores() {
        assert_eq!(coastal_erosion(-1.0, 0.5), -1.0);
        let coast = coastal_erosion(-1.0, -0.15);
        assert!((-0.78..-0.375).contains(&coast), "{coast}");
        assert!(coastal_erosion(0.2, -0.15) > 0.2);
        assert_eq!(coastal_erosion(1.0, -0.15), 1.0);
    }

    #[test]
    fn rivers_lower_ridges_into_the_valley_level() {
        assert_eq!(along_river(0.6, 0.0), 0.6);
        assert!(along_river(-0.6, 0.7).abs() < VALLEY);
        assert!(along_river(-0.6, 0.4) < 0.0);
    }
}
