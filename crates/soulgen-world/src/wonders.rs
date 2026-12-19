//! Wonders: the sited highlights of the landscape (`docs/design/fantasy-nature.md`, sections 2
//! and 5).
//!
//! Where a wonder may stand comes from a [`WonderGrid`] per tier: highlights (floating islands,
//! volcanoes, giant arches) about once per square kilometre, legendary wonders (a floating
//! archipelago, a world tree) about once per 64 km². Each tier's grid is configured in
//! `[wonders.<tier>]`: its mean spacing, how many cells hold one, how much richer and quieter
//! regions differ and how often wonders come in clusters. Which wonder stands at a candidate
//! and how big is the business of the wonder kinds.

use soulgen_config::{Problems, Section};
use soulgen_core::seed::WorldSeed;
use soulgen_core::wonder_grid::{Tier, WonderGrid};

soulgen_config::options! {
    /// One tier of wonders: how far apart and how evenly they stand.
    pub struct TierOptions {
        /// Whether wonders of this tier stand at all.
        pub enabled: bool = true;
        /// Blocks per cell side of the tier's grid: the mean spacing of its wonders. Each cell
        /// holds at most one, anywhere in it, so neighbours may stand from a few dozen blocks to
        /// almost two cells apart.
        pub cell_blocks: i32 = 1024, 64..=65536;
        /// Share of cells holding a wonder in a region of average richness.
        pub fill: f64 = 0.8, 0.0..=1.0;
        /// How much richer and quieter regions differ: 0 the same everywhere, 1 from long empty
        /// stretches to regions with a wonder in every cell.
        pub variation: f64 = 1.0, 0.0..=1.0;
        /// Size of the richer and quieter regions, in cells.
        pub region_cells: f64 = 5.0, 1.0..=64.0;
        /// Share of wonders that bring one or two more close by (a cluster of 2 or 3).
        pub cluster: f64 = 0.12, 0.0..=1.0;
        /// The farthest a wonder of a cluster stands from the first one, in blocks; below
        /// `cell_blocks`.
        pub cluster_reach_blocks: i32 = 300, 16..=16384;
    }
}

impl TierOptions {
    /// The grid of the tier, drawn from `seed`; `None` if switched off.
    pub fn grid(&self, seed: u64) -> Option<WonderGrid> {
        self.enabled.then(|| {
            WonderGrid::new(
                seed,
                Tier {
                    cell: self.cell_blocks,
                    fill: self.fill,
                    variation: self.variation,
                    region: self.region_cells,
                    cluster: self.cluster,
                    cluster_reach: self.cluster_reach_blocks,
                },
            )
        })
    }
}

soulgen_config::options! {
    /// Wonders: the sited highlights of the landscape, by tier.
    pub struct WondersConfig {
        /// Highlights: floating islands, volcanoes, giant arches, crystal fields; about one per
        /// square kilometre.
        pub highlight: TierOptions = TierOptions::default();
        /// Legendary wonders: a floating archipelago, a world tree, a caldera lake; about one
        /// per 64 km².
        pub legendary: TierOptions = TierOptions {
            enabled: true,
            cell_blocks: 8192,
            fill: 0.9,
            variation: 0.5,
            region_cells: 3.0,
            cluster: 0.0,
            cluster_reach_blocks: 1024,
        };
    }
}

impl WondersConfig {
    /// Every tier's options with its name.
    pub fn tiers(&self) -> [(&'static str, &TierOptions); 2] {
        [
            ("highlight", &self.highlight),
            ("legendary", &self.legendary),
        ]
    }
}

impl Section for WondersConfig {
    const NAME: &'static str = "wonders";

    fn rules(&self, problems: &mut Problems) {
        for (name, tier) in self.tiers() {
            if tier.cluster_reach_blocks >= tier.cell_blocks {
                problems.push(
                    &format!("{}.{name}.cluster_reach_blocks", Self::NAME),
                    "must be below cell_blocks",
                );
            }
        }
    }
}

/// The wonder grids of a world, one per tier.
#[derive(Debug, Clone)]
pub struct WonderGrids {
    /// Where highlights may stand.
    pub highlight: Option<WonderGrid>,
    /// Where legendary wonders may stand.
    pub legendary: Option<WonderGrid>,
}

impl WonderGrids {
    /// The grids of `config` for the world of `seed`, each tier from its own part of the seed.
    pub fn new(config: &WondersConfig, seed: WorldSeed) -> Self {
        Self {
            highlight: config.highlight.grid(seed.derive("wonders.highlight")),
            legendary: config.legendary.grid(seed.derive("wonders.legendary")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_plan() {
        let config = WondersConfig::default();
        let grids = WonderGrids::new(&config, WorldSeed::new(1));
        assert_eq!(grids.highlight.unwrap().tier().cell, 1024);
        assert_eq!(grids.legendary.unwrap().tier().cell, 8192);
        let mut problems = Problems::new();
        config.rules(&mut problems);
        assert!(problems.into_result().is_ok());
    }

    #[test]
    fn options_are_validated_with_their_paths() {
        let mut config = WondersConfig::default();
        config.highlight.cluster_reach_blocks = 1024;
        let mut problems = Problems::new();
        config.rules(&mut problems);
        assert_eq!(
            problems.into_result().unwrap_err().0,
            ["wonders.highlight.cluster_reach_blocks: must be below cell_blocks"]
        );
        config.legendary.enabled = false;
        assert!(
            WonderGrids::new(&config, WorldSeed::new(1))
                .legendary
                .is_none()
        );
    }

    #[test]
    fn tiers_draw_apart_and_stay_the_same() {
        let seed = WorldSeed::new(5);
        let config = WondersConfig {
            legendary: TierOptions::default(),
            ..WondersConfig::default()
        };
        let grids = WonderGrids::new(&config, seed);
        let area = [-8192, -8192, 8191, 8191];
        let found = |grid: &WonderGrid| {
            let mut out = Vec::new();
            grid.query(area, 0, &mut out);
            out
        };
        let (highlight, legendary) = (grids.highlight.unwrap(), grids.legendary.unwrap());
        assert_ne!(found(&highlight), found(&legendary));
        let again = WonderGrids::new(&config, seed);
        assert_eq!(found(&highlight), found(&again.highlight.unwrap()));
    }
}
