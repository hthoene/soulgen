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
//! The ridges input (Vanilla's weirdness) is split in two: its magnitude (low, mid, high and
//! peaks levels) rises with its own noise and falls where erosion rises, so mountains carry the
//! peaks and flat land lies low; its sign, which picks a biome's variant, has a noise of its
//! own. Neither forms rings or strips along the other's lines, as folding one noise would.
//! On the shore the magnitude falls to the low level ([`coastal_ridges`]): beaches and stony
//! shores.
//!
//! [`ClimateConfig::biome_scale`] stretches every input's wavelengths: biomes grow by that
//! factor in each direction. Rivers are not this module's: off rivers the ridges input stays
//! out of the table's valley level, and [`along_river`] lowers it into that level where the
//! hydrology runs a river, so the table chooses `river` and `frozen_river` exactly there.
//!
//! Rare [`Glades`] set the humidity input inside small rounded patches, so the table chooses a
//! neighbouring biome there (a flower forest in a forest, a meadow in a taiga).

mod glades;
mod lowland;

use soulgen_config::{Problems, Section};
use soulgen_core::field::ClimateSample;
use soulgen_core::role::{Climate, ContinentSample};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::mix64;
use soulgen_noise::{Fractal, FractalParams, Warp};

use crate::continents::interpolate;
pub(crate) use glades::Glades;
pub(crate) use lowland::{LOWLANDS, OPEN, lowland};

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
/// The ridges input's magnitude (Vanilla's peaks and valleys) from lowest to highest: low,
/// mid, high and peaks levels. Each level is one wide zone, never a ring or a strip: the
/// magnitude rises monotonically with its noise, and the sign comes from its own noise
/// ([`ZonedClimate::variant`]), so no zone follows the line where the sign changes. It starts
/// above [`VALLEY`], the valley level that only rivers get.
const RIDGES: [(f64, f64); 5] = [
    (0.0, 0.06),
    (0.3, 0.2666),
    (0.55, 0.4),
    (0.8, 0.5666),
    (1.0, 0.7),
];
/// The table's valley level: rivers where the ridges input's magnitude is below this.
pub const VALLEY: f32 = 0.05;
/// Where the table's mid, high and peaks levels of the ridges input start.
const MID: f32 = 0.2666;
const HIGH: f32 = 0.4;
const PEAKS: f32 = 0.5666;
/// Where the table's outer high and peaks slices start, counted from `1` inwards.
const OUTER_HIGH: f32 = 0.9333;
const OUTER_PEAKS: f32 = 0.7666;

/// Continentalness from the coast to where [`coastal_erosion`] stops raising erosion.
const COAST: [f32; 2] = [-0.19, 0.3];
/// How much erosion rises at the coast, as a share of its distance to 1.
const COAST_EROSION: f32 = 0.3;
/// Continentalness from the shore to where [`coastal_ridges`] stops lowering the ridges.
const SHORE: [f32; 2] = [-0.11, 0.03];
/// The ridges input's highest magnitude on the shore: the low level, where the table chooses
/// beaches and stony shores.
const SHORE_RIDGES: f32 = 0.2;

/// Wavelength of each input's largest octave at a biome scale of 1, in blocks: temperature,
/// humidity, erosion, ridges, and the ridges input's sign (which picks a biome's variant,
/// such as sunflower plains or old-growth birch forest). [`ClimateConfig::biome_scale`]
/// multiplies them.
const WAVELENGTH_BLOCKS: [f64; 5] = [4096.0, 1536.0, 2048.0, 1024.0, 1536.0];
/// Octaves of each input: few, so levels lie in wide smooth zones.
const OCTAVES: [u8; 5] = [3, 3, 4, 3, 3];
/// How much the ridges input follows erosion: rugged land (low erosion) lies high, flat land
/// low. Peaks then crown the mountains, and flat land, where erosion's highest levels border
/// each other, lies in the low ridges level, where the table mostly keeps its biome.
const RIDGES_FOLLOW_EROSION: f64 = 0.6;
/// How far the warp moves positions, as a share of an input's wavelength.
const WARP_SHARE: f64 = 0.25;
/// Wavelength of the largest octave of the warp that bends every border between levels, at a
/// biome scale of 1, in blocks: without it, the borders of such wide zones run straight for
/// thousands of blocks.
const EDGE_BLOCKS: f64 = 512.0;
/// How far that warp moves positions, as a share of its wavelength: borders wind and fray, but
/// hardly any fragment breaks off (the census's thin parts barely grow).
const EDGE_SHARE: f64 = 0.3;
/// Octaves of that warp: borders wind at every size down to a few dozen blocks, as natural
/// ones do.
const EDGE_OCTAVES: u8 = 6;
/// Points per side of the grid on which an input's quantiles are measured.
const QUANTILE_GRID: u32 = 64;
/// Spacing of that grid in wavelengths: far enough apart that the points are nearly independent.
const QUANTILE_SPACING: f64 = 1.37;

soulgen_config::options! {
    /// Climate: temperature, humidity and the other inputs from which Vanilla's biome table
    /// chooses each biome, and how large biomes are.
    pub struct ClimateConfig {
        /// How much larger biomes are than Vanilla's, as a factor of their width: 1 gives
        /// Vanilla's sizes, 2 biomes twice as wide (four times the area). The nearest
        /// biome of each kind is about this factor farther away than in Vanilla.
        pub biome_scale: f64 = 2.0, 0.5..=12.0;
        /// Share of 640-block cells that hold a sub-biome glade: a rounded patch, about 150 to
        /// 300 blocks across, of a neighbouring biome inside a large one (a flower forest in a
        /// forest, plains or a meadow in a taiga, a cherry grove in wooded hills). A cell holds
        /// none where no glade fits inside one biome, away from its borders, or where its biome
        /// has no glades. 0 turns them off.
        pub glades: f64 = 1.0, 0.0..=1.0;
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

/// The ridges input moved from the negative mid and high levels to the table's outer slices
/// (`-1` to `-0.7666`): Vanilla builds both from the same slice functions, so they choose the
/// same surface biomes, but only the outer ones hold the sulfur caves (ridges below `-0.85`).
/// Mid maps onto `-1..-0.9333`, high onto `-0.9333..-0.7666`, continuous between the two.
pub fn outer_slices(ridges: f32) -> f32 {
    let magnitude = -ridges;
    if (MID..HIGH).contains(&magnitude) {
        -(1.0 - (magnitude - MID) * (1.0 - OUTER_HIGH) / (HIGH - MID))
    } else if (HIGH..PEAKS).contains(&magnitude) {
        -(OUTER_HIGH - (magnitude - HIGH) * (OUTER_HIGH - OUTER_PEAKS) / (PEAKS - HIGH))
    } else {
        ridges
    }
}

/// Erosion raised towards the coast, by up to [`COAST_EROSION`] of its distance to 1: coasts
/// are mostly lowland and the most rugged land (peaks) lies inland, where the continents and
/// landforms raise the ground; rugged coasts (stony shores) stay.
fn coastal_erosion(erosion: f32, continentalness: f32) -> f32 {
    let t = ((continentalness - COAST[0]) / (COAST[1] - COAST[0])).clamp(0.0, 1.0);
    let coast = 1.0 - t * t * (3.0 - 2.0 * t);
    erosion + (1.0 - erosion) * COAST_EROSION * coast
}

/// The ridges input's magnitude lowered on the shore into the low level ([`SHORE_RIDGES`]):
/// shores are low land, with beaches or, where erosion is low, stony shores.
fn coastal_ridges(magnitude: f32, continentalness: f32) -> f32 {
    let t = ((continentalness - SHORE[0]) / (SHORE[1] - SHORE[0])).clamp(0.0, 1.0);
    let inland = t * t * (3.0 - 2.0 * t);
    let shore = magnitude.min(SHORE_RIDGES);
    shore + (magnitude - shore) * inland
}

/// The climate: one quantile-mapped fractal per input.
#[derive(Debug)]
pub(crate) struct ZonedClimate {
    temperature: Input,
    humidity: Input,
    erosion: Input,
    /// The ridges input's own noise, before it follows erosion.
    ridges: Smooth,
    ridges_levels: Levels,
    /// The ridges input's sign: which of a biome's variants the table chooses.
    variant: Smooth,
    /// The warp of every input that bends the borders between levels.
    edges: Warp,
}

impl ZonedClimate {
    /// The climate of `config` (checked by the schema) for `seed`.
    pub(crate) fn new(config: &ClimateConfig, seed: WorldSeed) -> Self {
        let seed = seed.derive("climate");
        let scale = config.biome_scale;
        let wavelength = |part: usize| WAVELENGTH_BLOCKS[part] * scale;
        let smooth = |part: usize| {
            let part_seed = u64::try_from(part).unwrap_or(0) + 1;
            Smooth::new(mix64(seed ^ part_seed), wavelength(part), OCTAVES[part])
        };
        let input = |part: usize, levels: &[(f64, f64)]| {
            let noise = smooth(part);
            let levels = Levels::measure(|x, z| noise.sample(x, z), wavelength(part), levels);
            Input { noise, levels }
        };
        let erosion = input(2, &EROSION);
        let ridges = smooth(3);
        let ridges_levels = Levels::measure(
            |x, z| ridges_noise(&ridges, &erosion.noise, x, z),
            wavelength(2),
            &RIDGES,
        );
        Self {
            temperature: input(0, &TEMPERATURE),
            humidity: input(1, &HUMIDITY),
            erosion,
            ridges,
            ridges_levels,
            variant: smooth(4),
            edges: Warp::new(
                mix64(seed ^ 0xed6e),
                FractalParams {
                    octaves: EDGE_OCTAVES,
                    frequency: 1.0 / (EDGE_BLOCKS * scale),
                    ..FractalParams::default()
                },
                EDGE_BLOCKS * scale * EDGE_SHARE,
            ),
        }
    }
}

impl Climate for ZonedClimate {
    fn sample(&self, x: f64, z: f64, continent: &ContinentSample) -> ClimateSample {
        let (x, z) = self.edges.warp2(x, z);
        let ridges = coastal_ridges(
            self.ridges_levels
                .map(ridges_noise(&self.ridges, &self.erosion.noise, x, z)),
            continent.continentalness,
        );
        ClimateSample {
            temperature: self.temperature.sample(x, z),
            humidity: self.humidity.sample(x, z),
            continentalness: continent.continentalness,
            erosion: coastal_erosion(self.erosion.sample(x, z), continent.continentalness),
            ridges: ridges.copysign(crate::to_f32(self.variant.sample(x, z))),
        }
    }
}

/// The noise of the ridges input's magnitude: its own, falling where erosion's rises.
fn ridges_noise(ridges: &Smooth, erosion: &Smooth, x: f64, z: f64) -> f64 {
    (1.0 - RIDGES_FOLLOW_EROSION) * ridges.sample(x, z)
        - RIDGES_FOLLOW_EROSION * erosion.sample(x, z)
}

/// One biome input: warped fractal noise mapped onto its levels.
#[derive(Debug)]
struct Input {
    noise: Smooth,
    levels: Levels,
}

impl Input {
    fn sample(&self, x: f64, z: f64) -> f32 {
        self.levels.map(self.noise.sample(x, z))
    }
}

/// Fractal noise bent by a domain warp.
#[derive(Debug)]
struct Smooth {
    noise: Fractal,
    warp: Warp,
}

impl Smooth {
    /// Noise of `wavelength` blocks and `octaves`.
    fn new(seed: u64, wavelength: f64, octaves: u8) -> Self {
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
        Self {
            noise: Fractal::new(mix64(seed), params),
            warp: Warp::new(mix64(seed ^ 0x5eed), warp_params, wavelength * WARP_SHARE),
        }
    }

    fn sample(&self, x: f64, z: f64) -> f64 {
        let (wx, wz) = self.warp.warp2(x, z);
        self.noise.sample2(wx, wz)
    }
}

/// A noise mapped through its quantiles onto levels.
#[derive(Debug)]
struct Levels {
    /// `(noise, input)`, both rising.
    knots: Vec<(f64, f64)>,
}

impl Levels {
    /// Gives each level of `levels` (cumulative share → input) its share of `noise`, whose
    /// largest wavelength is `wavelength` blocks.
    fn measure(noise: impl Fn(f64, f64) -> f64, wavelength: f64, levels: &[(f64, f64)]) -> Self {
        let spacing = wavelength * QUANTILE_SPACING;
        let mut values: Vec<f64> = (0..QUANTILE_GRID * QUANTILE_GRID)
            .map(|k| {
                let (i, j) = (f64::from(k % QUANTILE_GRID), f64::from(k / QUANTILE_GRID));
                noise(
                    i * spacing + 0.31 * wavelength,
                    j * spacing - 0.17 * wavelength,
                )
            })
            .collect();
        values.sort_by(f64::total_cmp);
        let last = values.len() - 1;
        let mut previous = f64::NEG_INFINITY;
        let mut knots = Vec::with_capacity(levels.len());
        for &(share, level) in levels {
            let rank = (share * as_f64(last)).round();
            let at = values.get(as_index(rank)).copied().unwrap_or(0.0);
            // Strictly rising, so no level has zero width.
            let at = at.max(previous + 1e-9);
            knots.push((at, level));
            previous = at;
        }
        Self { knots }
    }

    fn map(&self, v: f64) -> f32 {
        crate::to_f32(interpolate(&self.knots, v))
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
        let config = ClimateConfig {
            biome_scale: scale,
            ..ClimateConfig::default()
        };
        ZonedClimate::new(&config, SEED)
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
        assert_eq!(problems, ["climate.biome_scale: 20 is above 12"]);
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

    /// The ridges input's levels form wide zones: almost no column lies in a strip of one
    /// level narrower than 128 blocks between others (folding one noise made such rings and
    /// ribbons along its zero lines).
    #[test]
    fn ridges_levels_form_zones_not_strips() {
        let climate = climate(3.0);
        let level = |r: f32| {
            [0.2666, 0.4, 0.5666]
                .iter()
                .filter(|l| r.abs() > **l)
                .count()
        };
        let (mut thin, mut total) = (0, 0);
        for z in (-60_000..60_000).step_by(4000) {
            let mut run = (level(at(&climate, -60_000, z).ridges), 0);
            let mut bounded = false;
            for x in (-60_000..60_000).step_by(16) {
                let here = level(at(&climate, x, z).ridges);
                total += 1;
                if here == run.0 {
                    run.1 += 16;
                    continue;
                }
                if bounded && run.1 < 128 {
                    thin += run.1 / 16;
                }
                (run, bounded) = ((here, 16), true);
            }
        }
        assert!(thin * 200 < total, "{thin} of {total}");
    }

    /// Rugged land carries the high ridges levels, flat land the low ones.
    #[test]
    fn ridges_fall_where_erosion_rises() {
        let climate = climate(3.0);
        let (mut rugged, mut flat) = ((0.0, 0), (0.0, 0));
        for i in 0..4000 {
            let c = at(&climate, i * 211 - 400_000, i * -97 + 50_000);
            let sum = if c.erosion < -0.375 {
                &mut rugged
            } else if c.erosion > 0.45 {
                &mut flat
            } else {
                continue;
            };
            sum.0 += f64::from(c.ridges.abs());
            sum.1 += 1;
        }
        let mean = |(s, n): (f64, i32)| s / f64::from(n);
        assert!(
            mean(rugged) > mean(flat) + 0.15,
            "{} {}",
            mean(rugged),
            mean(flat)
        );
    }

    /// Negative mid and high ridges move to the outer slices, where sulfur caves lie; the
    /// rest stays.
    #[test]
    fn negative_mid_and_high_ridges_move_to_the_sulfur_slices() {
        assert!(outer_slices(-0.27) < -0.85 && outer_slices(-0.27) >= -1.0);
        assert!((outer_slices(-0.3999) - outer_slices(-0.4)).abs() < 1e-3);
        assert!((outer_slices(-0.5665) + OUTER_PEAKS).abs() < 1e-3);
        for kept in [0.3, 0.5, -0.1, -0.6, 0.0] {
            assert_eq!(outer_slices(kept), kept);
        }
    }

    #[test]
    fn shores_lie_in_the_low_ridges_level() {
        assert_eq!(coastal_ridges(0.6, 0.5), 0.6);
        assert_eq!(coastal_ridges(0.6, -0.15), SHORE_RIDGES);
        assert_eq!(coastal_ridges(0.1, -0.15), 0.1);
        let between = coastal_ridges(0.6, -0.04);
        assert!(SHORE_RIDGES < between && between < 0.6, "{between}");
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
