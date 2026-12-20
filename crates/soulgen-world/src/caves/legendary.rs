//! The legendary caverns (`docs/design/caves.md`, section 3.5, L2–L6): their shapes. What
//! lines and fills them comes in the populate steps ([`crate::cave_wonders`],
//! [`crate::cave_life`]).
//!
//! - **The abyss** (L2): a ragged shaft from a sinkhole down to a lava lake in a hall near the
//!   dimension's floor, a ledge spiralling down its walls at a walkable grade, natural bridges
//!   across it and side caves at every level (`caverns::build_abyss`).
//! - **The hollow mountain** (L3): a mountain hollowed into one cathedral, its dome fitted under
//!   the peak, windows in its flanks, terraces stepping down to a lake on its floor.
//! - **The crystal heart** (L4): a tall, irregular geode hall, reached by its approach.
//! - **The root cathedral** (L5): a lush hall right under the world tree, its ceiling close
//!   under the roots; sited by the plan where a world tree stands, never by the grid.
//! - **The frozen cathedral** (L6): a hall of standing columns in frozen provinces.

use std::f64::consts::TAU;
use std::sync::Arc;

use soulgen_core::cave::{CaveKind, CaveLayer, CaveTier, Cavern, CavernShape, ProvinceMix};
use soulgen_core::field::{ColumnSample, WorldModel};

use super::caverns::{HallSpec, HallVariant, Site, between, build_abyss, build_spec, sub};
use super::highlights::{Basin, Lake, main_hall};
use super::kinds::{self, Profile};

/// How far an approach reaches beyond a hall's radius (as for the great halls).
const APPROACH_REACH: i32 = 400;
/// How far a hollow mountain's windows reach beyond its radius.
const WINDOW_REACH: i32 = 180;
/// How far the abyss's sinkhole, lake hall and side caves reach beyond its radius.
const ABYSS_REACH: i32 = 90;
/// Basins tried for the abyss's lava lake, so its ledge lands on dry floor.
const BASIN_TRIES: u64 = 6;
/// Blocks of dry floor kept around the foot of the abyss's ledge.
const FOOT_CLEAR: f64 = 6.0;

/// What a legendary cavern is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    Abyss,
    HollowMountain,
    CrystalHeart,
    RootCathedral,
    FrozenCathedral,
}

/// One legendary kind: its profile in the plan and its body.
#[derive(Debug)]
pub(in crate::caves) struct LegendaryKind {
    profile: Profile,
    body: Body,
}

/// L2.
pub(in crate::caves) const ABYSS: LegendaryKind = LegendaryKind {
    profile: kinds::ABYSS,
    body: Body::Abyss,
};
/// L3.
pub(in crate::caves) const HOLLOW_MOUNTAIN: LegendaryKind = LegendaryKind {
    profile: kinds::HOLLOW_MOUNTAIN,
    body: Body::HollowMountain,
};
/// L4.
pub(in crate::caves) const CRYSTAL_HEART: LegendaryKind = LegendaryKind {
    profile: kinds::CRYSTAL_HEART,
    body: Body::CrystalHeart,
};
/// L5.
pub(in crate::caves) const ROOT_CATHEDRAL: LegendaryKind = LegendaryKind {
    profile: kinds::ROOT_CATHEDRAL,
    body: Body::RootCathedral,
};
/// L6.
pub(in crate::caves) const FROZEN_CATHEDRAL: LegendaryKind = LegendaryKind {
    profile: kinds::FROZEN_CATHEDRAL,
    body: Body::FrozenCathedral,
};

impl CaveKind for LegendaryKind {
    fn name(&self) -> &str {
        self.profile.name()
    }

    fn tier(&self) -> CaveTier {
        self.profile.tier()
    }

    fn fantasy(&self) -> bool {
        self.profile.fantasy()
    }

    fn sizes(&self) -> (i32, i32) {
        self.profile.sizes()
    }

    fn layers(&self) -> &[CaveLayer] {
        self.profile.layers()
    }

    fn weight(&self, mix: &ProvinceMix, column: &ColumnSample, landform: Option<&str>) -> f64 {
        self.profile.weight(mix, column, landform)
    }

    fn extent(&self, size: i32) -> (i32, i32) {
        self.profile.extent(size)
    }

    fn reach(&self) -> i32 {
        match self.body {
            Body::Abyss => ABYSS_REACH,
            Body::HollowMountain => WINDOW_REACH,
            Body::CrystalHeart | Body::RootCathedral | Body::FrozenCathedral => APPROACH_REACH,
        }
    }

    fn build(&self, cavern: &Cavern, model: &dyn WorldModel) -> Option<Arc<dyn CavernShape>> {
        let seed = cavern.seed;
        let site = Site {
            x: f64::from(cavern.x),
            z: f64::from(cavern.z),
            y: f64::from(cavern.y),
            size: f64::from(cavern.size),
            seed,
        };
        let size = site.size;
        let tall = |low: f64, high: f64, clamp: (f64, f64)| {
            Some((size * between(seed, 0x1e9, low, high)).clamp(clamp.0, clamp.1))
        };
        match self.body {
            Body::Abyss => abyss(&site, model),
            Body::CrystalHeart => {
                let spec = HallSpec {
                    height: tall(0.6, 0.8, (48.0, 90.0)),
                    light: false,
                    ..HallSpec::great(Some(HallVariant::Plain))
                };
                Some(Arc::new(build_spec(&site, model, spec)?))
            }
            Body::FrozenCathedral => {
                let spec = HallSpec {
                    height: tall(0.4, 0.55, (36.0, 75.0)),
                    ..HallSpec::great(Some(HallVariant::Columns))
                };
                Some(Arc::new(build_spec(&site, model, spec)?))
            }
            Body::RootCathedral => {
                // As close under the ground as its roof allows: right under the roots.
                let site = Site {
                    y: f64::MAX,
                    ..site
                };
                let spec = HallSpec {
                    height: tall(0.4, 0.5, (28.0, 55.0)),
                    light: false,
                    ..HallSpec::great(Some(HallVariant::Plain))
                };
                Some(Arc::new(build_spec(&site, model, spec)?))
            }
            Body::HollowMountain => {
                let spec = HallSpec {
                    height: tall(0.4, 0.5, (50.0, 100.0)),
                    mountain: true,
                    fitted: true,
                    light: false,
                    ..HallSpec::great(Some(HallVariant::Terraced))
                };
                let shape = build_spec(&site, model, spec)?;
                // A lake on the floor, where the terraces step down to it.
                let basin = Basin::new(main_hall(&shape)?, 0.18, 0.32, sub(seed, 0x1a7e));
                Some(match basin {
                    Some(basin) => Arc::new(Lake::new(shape, basin)),
                    None => Arc::new(shape),
                })
            }
        }
    }
}

/// The abyss at `site`, its lake hall's floor at the site's Y (the plan sites it in the
/// lowest layer): its lava lake lies off the foot of its ledge.
fn abyss(site: &Site, model: &dyn WorldModel) -> Option<Arc<dyn CavernShape>> {
    let (shape, hall, foot) = build_abyss(site, model, site.y)?;
    for k in 0..BASIN_TRIES {
        let Some(basin) = Basin::new(&hall, 0.3, 0.5, sub(site.seed, 0xab0 + k)) else {
            continue;
        };
        let wet = basin.pool(foot[0], foot[1]).is_some()
            || (0..8).any(|i| {
                let a = TAU * f64::from(i) / 8.0;
                basin
                    .pool(foot[0] + FOOT_CLEAR * a.cos(), foot[1] + FOOT_CLEAR * a.sin())
                    .is_some()
            });
        if !wet {
            return Some(Arc::new(Lake::new(shape, basin)));
        }
    }
    None
}
