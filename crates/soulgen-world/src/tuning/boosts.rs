//! Regional boosts of Vanilla's decorative features, as per-chunk factors of their feature
//! rules: where the landscape suits a feature, the features step places it more often.
//!
//! Each boost has a region that follows the climate inputs (or, for flowers, scattered
//! valleys): coral in warm seas near the coast (lagoons), geodes in the mountain belts of the
//! ore provinces, glow lichen under humid land, dripstone under humid land far inland (karst),
//! flowers in flower valleys. A feature grows only in the biomes that list it, so a boost only
//! acts there. Geodes hold budding amethyst, so they are balanced like the ores: the mountain
//! belts' extra geodes are paid for by fewer elsewhere and the land's average stays Vanilla's.

use soulgen_core::cave::{Character, ProvinceMix};
use soulgen_core::field::ColumnSample;
use soulgen_core::seed::WorldSeed;
use soulgen_noise::Cells;
use soulgen_noise::cell::EXACT_JITTER;
use soulgen_noise::hash::{mix64, unit};

use super::provinces::{
    FAR_INLAND, HOT, NOT_DRY, Weights, above, balance, sample_world, smoothstep,
};
use crate::model::Model;
use crate::to_f32;

soulgen_config::options! {
    /// Feature boosts: Vanilla's decorative features placed more often where the landscape
    /// suits them, each only in the biomes that have it. A boost is the factor in the heart of
    /// its region (1: as in Vanilla); outside the regions nothing changes, except geodes,
    /// which are balanced so the land has as many as in Vanilla.
    pub struct BoostsConfig {
        /// Whether the boosts apply.
        pub enabled: bool = true;
        /// Coral reefs and sea pickles in warm seas near the coast (lagoons).
        pub coral: f64 = 3.0, 1.0..=16.0;
        /// Amethyst geodes in the mountain belts (volcanic rock); balanced, so there are fewer
        /// elsewhere and the land keeps Vanilla's number of geodes and budding amethyst.
        pub geodes: f64 = 2.5, 1.0..=10.0;
        /// Glow lichen in the caves under humid land and in drowned and cavern provinces.
        pub glow_lichen: f64 = 2.5, 1.0..=16.0;
        /// Dripstone (clusters, large and pointed dripstone) in the dripstone caves under humid
        /// land far inland and in karst cave provinces.
        pub dripstone: f64 = 2.0, 1.0..=16.0;
        /// Lush caves' vegetation (moss, azaleas, dripleaf, cave vines, spore blossoms, clay
        /// pools) in the lush caves of drowned and karst cave provinces.
        pub lush: f64 = 2.0, 1.0..=16.0;
        /// Flowers, wildflowers and sunflowers in flower valleys.
        pub flowers: f64 = 4.0, 1.0..=16.0;
        /// Average distance between flower valleys, in blocks.
        pub flower_valley_spacing_blocks: f64 = 320.0, 64.0..=4096.0;
        /// Share of the possible flower valleys that bloom: below 1 leaves random gaps.
        pub flower_valley_density: f64 = 0.7, 0.0..=1.0;
        /// Radius of the largest flower valleys, in blocks; each is between half and all of
        /// it. At most half the spacing.
        pub flower_valley_radius_blocks: f64 = 96.0, 16.0..=1024.0;
    }
}

impl soulgen_config::Section for BoostsConfig {
    const NAME: &'static str = "feature_boosts";

    fn rules(&self, _: &mut soulgen_config::Problems) {}
}

/// The boosted feature groups, in the order of their per-chunk factors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boost {
    /// Warm-ocean coral and sea pickles.
    Coral,
    /// Amethyst geodes.
    Geodes,
    /// Glow lichen.
    GlowLichen,
    /// Dripstone.
    Dripstone,
    /// Flowers.
    Flowers,
    /// Lush caves' vegetation.
    Lush,
}

impl Boost {
    /// Every group, in factor order.
    pub const ALL: [Self; 6] = [
        Self::Coral,
        Self::Geodes,
        Self::GlowLichen,
        Self::Dripstone,
        Self::Flowers,
        Self::Lush,
    ];

    /// Its Vanilla placed features.
    pub const fn features(self) -> &'static [&'static str] {
        match self {
            Self::Coral => &["warm_ocean_vegetation", "sea_pickle"],
            Self::Geodes => &["amethyst_geode"],
            Self::GlowLichen => &["glow_lichen"],
            Self::Dripstone => &["dripstone_cluster", "large_dripstone", "pointed_dripstone"],
            Self::Flowers => &[
                "flower_default",
                "flower_plains",
                "flower_meadow",
                "flower_warm",
                "flower_swamp",
                "flower_cherry",
                "flower_flower_forest",
                "flower_forest_flowers",
                "forest_flowers",
                "flower_pale_garden",
                "pale_garden_flowers",
                "wildflowers_meadow",
                "wildflowers_birch_forest",
                "patch_sunflower",
            ],
            Self::Lush => &[
                "lush_caves_ceiling_vegetation",
                "lush_caves_vegetation",
                "lush_caves_clay",
                "cave_vines",
                "spore_blossom",
                "rooted_azalea_tree",
                "classic_vines_cave_feature",
            ],
        }
    }
}

/// The feature boosts of a world: per-chunk factors in [`Boost::ALL`] order. Immutable,
/// shared by every thread.
#[derive(Debug)]
pub struct Boosts {
    /// Per group: the factor in the heart of its region.
    peaks: [f32; 6],
    /// 1 over the land's average of the unbalanced geode factor.
    geode_balance: f32,
    valleys: Cells,
    /// Flower valleys: spacing in blocks, share that blooms, largest radius in cells.
    spacing: f64,
    density: f64,
    radius: f64,
}

impl Boosts {
    /// The boosts of `config` on `model`, geodes balanced on a sample of the world.
    pub fn new(config: &BoostsConfig, seed: WorldSeed, model: &Model) -> Self {
        let boosts = [
            config.coral,
            config.geodes,
            config.glow_lichen,
            config.dripstone,
            config.flowers,
            config.lush,
        ]
        .map(to_f32);
        let (mut factors, mut land) = (0.0_f64, 0.0_f64);
        sample_world(model, |column| {
            let weights = Weights::of(column);
            factors += f64::from(weights.land * geodes(boosts[1], &weights));
            land += f64::from(weights.land);
        });
        let spacing = config.flower_valley_spacing_blocks;
        Self {
            peaks: boosts,
            geode_balance: balance(factors, land),
            valleys: Cells::new(seed.derive("tuning.flower_valleys"), EXACT_JITTER),
            spacing,
            density: config.flower_valley_density,
            radius: (config.flower_valley_radius_blocks / spacing).min(0.5),
        }
    }

    /// Each group's factor (in [`Boost::ALL`] order) in a column at `(x, z)` with `weights`
    /// above the cave provinces `caves`, if caves are planned.
    pub fn factors_at(
        &self,
        column: &ColumnSample,
        weights: &Weights,
        (x, z): (i32, i32),
        caves: Option<&ProvinceMix>,
    ) -> [f32; 6] {
        let c = column.climate;
        let humid = above(c.humidity, 0.1, 0.15);
        let share = |list: &[(Character, f32)]| {
            caves.map_or(0.0, |mix| {
                let sum: f32 = list.iter().map(|&(ch, w)| mix.weight(ch) * w).sum();
                (sum * mix.strength).clamp(0.0, 1.0)
            })
        };
        let regions = [
            above(c.temperature, HOT, 0.1) * above(c.continentalness, -0.3, 0.08),
            0.0,
            humid.max(share(&[
                (Character::Drowned, 1.0),
                (Character::Caverns, 0.5),
            ])),
            (above(c.continentalness, FAR_INLAND, 0.1) * above(c.humidity, NOT_DRY, 0.15))
                .max(share(&[(Character::Karst, 1.0)])),
            self.valley(x, z),
            share(&[(Character::Drowned, 1.0), (Character::Karst, 0.5)]),
        ];
        let mut factors: [f32; 6] =
            std::array::from_fn(|k| 1.0 + (self.peaks[k] - 1.0) * regions[k]);
        factors[1] = geodes(self.peaks[1], weights) * self.geode_balance;
        factors
    }

    /// How much `(x, z)` lies in a flower valley, `0..=1`.
    fn valley(&self, x: i32, z: i32) -> f32 {
        let cell = self
            .valleys
            .sample2(f64::from(x) / self.spacing, f64::from(z) / self.spacing);
        if unit(cell.id) >= self.density {
            return 0.0;
        }
        let radius = self.radius * (0.5 + 0.5 * unit(mix64(cell.id)));
        1.0 - smoothstep(to_f32(radius * 0.6), to_f32(radius), to_f32(cell.f1))
    }
}

/// The unbalanced geode factor: `boost` in the mountain belts (the first province).
fn geodes(boost: f32, weights: &Weights) -> f32 {
    1.0 + (boost - 1.0) * weights.provinces[0]
}
