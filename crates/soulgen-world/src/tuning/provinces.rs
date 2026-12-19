//! Ore provinces: regions whose geology makes them richer in some ores, as per-chunk factors of
//! the ores' feature rules (`docs/design/ore-provinces.md`).
//!
//! Four provinces follow the climate inputs the landforms and biomes grow from, so they cover
//! whole landscapes: mountain belts (low erosion), arid lands (hot), shields (old, flat ground
//! far inland) and lowland basins (flat, not dry, towards the coasts). Each ore has a boost per
//! province; in a chunk the boosts of the provinces it lies in multiply, weighted by how much it
//! lies in each. Every ore's factors are then divided by their average over the land of a large
//! sample of the world (emeralds: over the mountain belts, the only place they grow), so the
//! boosts are paid for by scarcity elsewhere: the ore's average stays its scale.

use std::sync::Arc;

use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::pipeline::FeatureFactors;
use soulgen_core::pos::ChunkPos;

use super::{Ore, OresConfig};
use crate::model::Model;

soulgen_config::options! {
    /// Mountain belts: young ranges where erosion is low. Rich in copper and gold (porphyry
    /// deposits), lapis lazuli (marble of high mountains), emeralds (pegmatites) and redstone
    /// (cinnabar of volcanic arcs). Each value is how much richer in that ore the province is
    /// than the land outside every province, before the balancing.
    pub struct MountainBeltOptions {
        /// Coal.
        pub coal: f64 = 1.0, 0.1..=10.0;
        /// Copper.
        pub copper: f64 = 2.0, 0.1..=10.0;
        /// Iron.
        pub iron: f64 = 1.0, 0.1..=10.0;
        /// Gold.
        pub gold: f64 = 2.0, 0.1..=10.0;
        /// Redstone.
        pub redstone: f64 = 1.5, 0.1..=10.0;
        /// Lapis lazuli.
        pub lapis: f64 = 2.5, 0.1..=10.0;
        /// Diamond.
        pub diamond: f64 = 1.0, 0.1..=10.0;
        /// Emerald: richest in the cores of the ranges.
        pub emerald: f64 = 2.5, 0.1..=10.0;
    }
}

soulgen_config::options! {
    /// Arid lands: hot deserts and badlands. Rich in copper (desert porphyry copper), gold
    /// (placers and epithermal veins) and redstone (red beds). Each value is how much richer in
    /// that ore the province is than the land outside every province, before the balancing.
    pub struct AridOptions {
        /// Coal.
        pub coal: f64 = 1.0, 0.1..=10.0;
        /// Copper.
        pub copper: f64 = 2.5, 0.1..=10.0;
        /// Iron.
        pub iron: f64 = 1.0, 0.1..=10.0;
        /// Gold.
        pub gold: f64 = 2.0, 0.1..=10.0;
        /// Redstone.
        pub redstone: f64 = 2.0, 0.1..=10.0;
        /// Lapis lazuli.
        pub lapis: f64 = 1.0, 0.1..=10.0;
        /// Diamond.
        pub diamond: f64 = 1.0, 0.1..=10.0;
        /// Emerald.
        pub emerald: f64 = 1.0, 0.1..=10.0;
    }
}

soulgen_config::options! {
    /// Shields: old, worn-flat ground far inland (cratons). Rich in iron (banded iron
    /// formations) and diamonds (kimberlite pipes). Each value is how much richer in that ore
    /// the province is than the land outside every province, before the balancing.
    pub struct ShieldOptions {
        /// Coal.
        pub coal: f64 = 1.0, 0.1..=10.0;
        /// Copper.
        pub copper: f64 = 1.0, 0.1..=10.0;
        /// Iron.
        pub iron: f64 = 3.0, 0.1..=10.0;
        /// Gold.
        pub gold: f64 = 1.0, 0.1..=10.0;
        /// Redstone.
        pub redstone: f64 = 1.0, 0.1..=10.0;
        /// Lapis lazuli.
        pub lapis: f64 = 1.0, 0.1..=10.0;
        /// Diamond.
        pub diamond: f64 = 2.5, 0.1..=10.0;
        /// Emerald.
        pub emerald: f64 = 1.0, 0.1..=10.0;
    }
}

soulgen_config::options! {
    /// Lowland basins: flat, not dry lowland towards the coasts (sedimentary basins). Rich in
    /// coal (the swamp forests of coal measures) and some iron (bog iron, ironstone). Each value
    /// is how much richer in that ore the province is than the land outside every province,
    /// before the balancing.
    pub struct BasinOptions {
        /// Coal.
        pub coal: f64 = 3.0, 0.1..=10.0;
        /// Copper.
        pub copper: f64 = 1.0, 0.1..=10.0;
        /// Iron.
        pub iron: f64 = 1.3, 0.1..=10.0;
        /// Gold.
        pub gold: f64 = 1.0, 0.1..=10.0;
        /// Redstone.
        pub redstone: f64 = 1.0, 0.1..=10.0;
        /// Lapis lazuli.
        pub lapis: f64 = 1.0, 0.1..=10.0;
        /// Diamond.
        pub diamond: f64 = 1.0, 0.1..=10.0;
        /// Emerald.
        pub emerald: f64 = 1.0, 0.1..=10.0;
    }
}

/// The provinces, in the order of [`Weights`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Province {
    /// Young ranges where erosion is low.
    MountainBelt,
    /// Hot deserts and badlands.
    Arid,
    /// Old, flat ground far inland.
    Shield,
    /// Flat, not dry lowland towards the coasts.
    Basin,
}

impl Province {
    /// Every province.
    pub const ALL: [Self; 4] = [Self::MountainBelt, Self::Arid, Self::Shield, Self::Basin];

    /// Its name in the configuration and on maps (`mountain_belt`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::MountainBelt => "mountain_belt",
            Self::Arid => "arid",
            Self::Shield => "shield",
            Self::Basin => "basin",
        }
    }
}

/// How much a column lies in each province, `0..=1`, in [`Province::ALL`] order, and how much
/// it is land.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Weights {
    /// Per province.
    pub provinces: [f32; 4],
    /// Land rather than coast or sea, `0..=1`.
    pub land: f32,
}

/// The fields the provinces follow: climate only, no landforms (cheap).
const FIELDS: FieldSet = FieldSet::of(&[
    Field::Continentalness,
    Field::Temperature,
    Field::Humidity,
    Field::Erosion,
]);

/// Vanilla's erosion level borders that matter here: E1 and above (mountains) below
/// `EROSION_MOUNTAINS`, E4 and above (flat) above `EROSION_FLAT`.
const EROSION_MOUNTAINS: f32 = -0.375;
const EROSION_FLAT: f32 = 0.05;
/// Vanilla's lowest temperature of the hot level (deserts, badlands).
const HOT: f32 = 0.55;
/// Vanilla's lowest continentalness of far inland.
const FAR_INLAND: f32 = 0.3;
/// Vanilla's humidity border between the two driest levels and the rest.
const NOT_DRY: f32 = -0.1;

impl Weights {
    /// The weights of a column.
    pub fn of(column: &ColumnSample) -> Self {
        let c = column.climate;
        let inland = ((c.continentalness + 0.11) / 0.4).clamp(0.0, 1.0);
        let land = smoothstep(0.0, 0.25, inland);
        let flat = above(c.erosion, EROSION_FLAT, 0.15);
        let far = above(c.continentalness, FAR_INLAND, 0.1);
        Self {
            provinces: [
                below(c.erosion, EROSION_MOUNTAINS, 0.15) * land,
                above(c.temperature, HOT, 0.1) * land,
                far * flat * land,
                (1.0 - far) * flat * above(c.humidity, NOT_DRY, 0.15) * land,
            ],
            land,
        }
    }
}

/// Each ore's boost per province.
type Boosts = [[f32; 4]; 8];

/// The ore provinces of a world: per-chunk factors of the Overworld ores, in [`Ore::ALL`]
/// order. Immutable, shared by every thread.
#[derive(Debug)]
pub struct Provinces {
    model: Arc<Model>,
    boosts: Boosts,
    /// Per ore: 1 over the average of its unbalanced factor where it grows.
    balance: [f32; 8],
}

/// The sample the balance is taken from: `SAMPLE × SAMPLE` columns `SAMPLE_STEP` blocks apart
/// around the origin (40 960 blocks wide: several continents).
const SAMPLE: i32 = 128;
const SAMPLE_STEP: i32 = 320;

impl Provinces {
    /// The provinces of `config` on `model`, balanced on a sample of the world.
    pub fn new(config: &OresConfig, model: Arc<Model>) -> Self {
        let boosts = boosts(config);
        let mut sums = [(0.0_f64, 0.0_f64); 8];
        let mut row = vec![[0, 0]; usize::try_from(SAMPLE).unwrap_or(0)];
        let mut columns = vec![ColumnSample::default(); row.len()];
        for j in 0..SAMPLE {
            for (i, at) in (0..SAMPLE).zip(row.iter_mut()) {
                *at = [
                    (i - SAMPLE / 2) * SAMPLE_STEP,
                    (j - SAMPLE / 2) * SAMPLE_STEP,
                ];
            }
            model.sample(&row, FIELDS, &mut columns);
            for column in &columns {
                let weights = Weights::of(column);
                for (k, ore) in Ore::ALL.into_iter().enumerate() {
                    let habitat = f64::from(habitat(ore, &weights));
                    sums[k].0 += habitat * f64::from(raw(&boosts[k], &weights));
                    sums[k].1 += habitat;
                }
            }
        }
        let balance = sums.map(|(factors, habitat)| {
            if habitat > 0.0 && factors > 0.0 {
                crate::to_f32(habitat / factors)
            } else {
                1.0
            }
        });
        Self {
            model,
            boosts,
            balance,
        }
    }

    /// Whether the provinces make `ore` richer in some places than in others.
    pub fn varies(&self, ore: Ore) -> bool {
        let k = ore_index(ore);
        self.boosts[k]
            .iter()
            .any(|&b| (b - 1.0).abs() > f32::EPSILON)
    }

    /// Each ore's factor (in [`Ore::ALL`] order) in a column with `weights`.
    pub fn factors_at(&self, weights: &Weights) -> [f32; 8] {
        std::array::from_fn(|k| raw(&self.boosts[k], weights) * self.balance[k])
    }
}

impl FeatureFactors for Provinces {
    fn count(&self) -> usize {
        Ore::ALL.len()
    }

    fn factors(&self, chunk: ChunkPos, out: &mut [f32]) {
        let mut column = [ColumnSample::default()];
        let at = [chunk.min_block_x() + 8, chunk.min_block_z() + 8];
        self.model.sample(&[at], FIELDS, &mut column);
        let factors = self.factors_at(&Weights::of(&column[0]));
        for (o, f) in out.iter_mut().zip(factors) {
            *o = f;
        }
    }
}

/// The boosts of `config`, per ore in [`Ore::ALL`] order, per province.
fn boosts(config: &OresConfig) -> Boosts {
    let (m, a, s, b) = (
        &config.mountain_belt,
        &config.arid,
        &config.shield,
        &config.basin,
    );
    let per_ore = [
        [m.coal, a.coal, s.coal, b.coal],
        [m.copper, a.copper, s.copper, b.copper],
        [m.iron, a.iron, s.iron, b.iron],
        [m.gold, a.gold, s.gold, b.gold],
        [m.redstone, a.redstone, s.redstone, b.redstone],
        [m.lapis, a.lapis, s.lapis, b.lapis],
        [m.diamond, a.diamond, s.diamond, b.diamond],
        [m.emerald, a.emerald, s.emerald, b.emerald],
    ];
    per_ore.map(|row| row.map(crate::to_f32))
}

fn ore_index(ore: Ore) -> usize {
    Ore::ALL.iter().position(|&o| o == ore).unwrap_or(0)
}

/// Where `ore` grows, `0..=1`: emeralds only in mountain biomes (the mountain belts), the
/// others everywhere; only land counts for the balance (players mine there).
fn habitat(ore: Ore, weights: &Weights) -> f32 {
    match ore {
        Ore::Emerald => weights.provinces[0],
        _ => weights.land,
    }
}

/// An ore's unbalanced factor: the boosts of the provinces, each weighted by how much the
/// column lies in it, multiplied.
fn raw(boosts: &[f32; 4], weights: &Weights) -> f32 {
    boosts
        .iter()
        .zip(weights.provinces)
        .map(|(&b, w)| 1.0 + (b - 1.0) * w)
        .product()
}

/// 0 below `edge0`, 1 above `edge1`, smooth between.
fn smoothstep(edge0: f32, edge1: f32, v: f32) -> f32 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 1 above `edge`, 0 below, smooth within `soft` of it.
fn above(v: f32, edge: f32, soft: f32) -> f32 {
    smoothstep(edge - soft, edge + soft, v)
}

/// 1 below `edge`, 0 above, smooth within `soft` of it.
fn below(v: f32, edge: f32, soft: f32) -> f32 {
    1.0 - above(v, edge, soft)
}
