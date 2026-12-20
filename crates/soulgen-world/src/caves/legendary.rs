//! The legendary caverns (`docs/design/caves.md`, section 3.5, L1–L6): their shapes. What
//! lines and fills them comes in the populate steps ([`crate::cave_water`],
//! [`crate::cave_wonders`], [`crate::cave_life`]).
//!
//! - **The underground sea** (L1): a vast hall of columns as high under the ground as its dome
//!   fits (which keeps it above the trial chambers), its floor one lake around an island, fed by
//!   falls from the roof; with fantasy on its ceiling glows.
//! - **The abyss** (L2): a ragged shaft from a sinkhole down to a lava lake in a hall near the
//!   dimension's floor, a ledge spiralling down its walls at a walkable grade, natural bridges
//!   across it and side caves at every level (`caverns::build_abyss`).
//! - **The hollow mountain** (L3): a mountain hollowed into one cathedral, its dome fitted under
//!   the peak, windows in its flanks, its floor stepping down in terraces to a lake.
//! - **The crystal heart** (L4): a tall, irregular geode hall, reached by its approach.
//! - **The root cathedral** (L5): a lush hall right under the world tree, its ceiling close
//!   under the roots; sited by the plan where a world tree stands, never by the grid.
//! - **The frozen cathedral** (L6): a hall of standing columns in frozen provinces.

use std::f64::consts::TAU;
use std::sync::Arc;

use soulgen_core::cave::{CaveKind, CaveLayer, CaveTier, Cavern, CavernShape, ProvinceMix};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};

use super::caverns::{HallSpec, HallVariant, Site, between, build_abyss, build_spec, sub, whole};
use super::highlights::{Basin, Lake, main_hall};
use super::kinds::{self, Profile};
use super::water;

/// How far an approach reaches beyond a hall's radius (as for the great halls).
const APPROACH_REACH: i32 = 400;
/// How far a hollow mountain's windows reach beyond its radius.
const WINDOW_REACH: i32 = 180 + CLIMB;
/// How far the abyss's sinkhole, lake hall and side caves reach beyond its radius.
const ABYSS_REACH: i32 = 90;
/// How far a hollow mountain climbs from its site to the peak, and its steps, coarse first.
const CLIMB: i32 = 400;
const CLIMB_STEPS: [f64; 3] = [64.0, 24.0, 8.0];
/// The field the climb reads.
const HEIGHT: FieldSet = FieldSet::of(&[Field::Height]);
/// The shares of its drawn size a hollow mountain tries, largest first.
const MOUNTAIN_SCALES: [f64; 4] = [1.0, 0.8, 0.65, 0.5];
/// The shares of its drawn size an underground sea tries, largest first (never below the
/// kind's smallest size).
const SEA_SCALES: [f64; 4] = [1.0, 0.8, 0.65, 0.5];
/// The share of an underground sea's hall across that its lake takes: its rim stays on the
/// hall's floor.
const SEA_LAKE: (f64, f64) = (0.55, 0.7);
/// The deepest an underground sea's floor lies below the sea level: deeper, its lake would
/// reach the trial chambers' depth.
const SEA_FLOOR: f64 = 14.0;
/// The least height of the ground above the sea level over an underground sea's middle: lower
/// ground cannot hold its dome above the trial chambers.
const SEA_GROUND: f64 = 65.0;
/// The falls from an underground sea's roof: at least, and at most more.
const SEA_FALLS: (usize, f64) = (2, 4.0);
/// The share of a hollow mountain's hall across that its lake takes.
const MOUNTAIN_LAKE: (f64, f64) = (0.25, 0.4);
/// Basins tried for the abyss's lava lake, so its ledge lands on dry floor.
const BASIN_TRIES: u64 = 6;
/// Blocks of dry floor kept around the foot of the abyss's ledge.
const FOOT_CLEAR: f64 = 6.0;

/// What a legendary cavern is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    UndergroundSea,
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

/// L1.
pub(in crate::caves) const UNDERGROUND_SEA: LegendaryKind = LegendaryKind {
    profile: kinds::UNDERGROUND_SEA,
    body: Body::UndergroundSea,
};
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
            Body::UndergroundSea => APPROACH_REACH + CLIMB,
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
            Body::UndergroundSea => sea(&site, model),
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
                    height: tall(0.35, 0.5, (22.0, 55.0)),
                    light: false,
                    ..HallSpec::great(Some(HallVariant::Plain))
                };
                Some(Arc::new(build_spec(&site, model, spec)?))
            }
            Body::HollowMountain => {
                // Under the peak nearby, as big as the mountain holds: where the drawn size does
                // not fit under it, smaller ones try.
                let [x, z] = peak(model, [site.x, site.z]);
                MOUNTAIN_SCALES.iter().find_map(|&scale| {
                    let site = Site {
                        x,
                        z,
                        size: size * scale,
                        ..site
                    };
                    let spec = HallSpec {
                        height: Some(
                            (size * scale * between(seed, 0x1e9, 0.3, 0.42)).clamp(40.0, 90.0),
                        ),
                        mountain: true,
                        fitted: true,
                        light: false,
                        ..HallSpec::great(Some(HallVariant::Terraced))
                    };
                    let shape = build_spec(&site, model, spec)?;
                    // A lake on its floor, where the terraces close around one.
                    let shape: Arc<dyn CavernShape> = match water::lake_in(
                        shape,
                        MOUNTAIN_LAKE.0,
                        MOUNTAIN_LAKE.1,
                        sub(seed, 0x1a6),
                    ) {
                        Ok(lake) => Arc::new(lake),
                        Err(shape) => Arc::new(shape),
                    };
                    Some(shape)
                })
            }
        }
    }
}

/// The underground sea at `site`: a hall of columns as high under the ground as its dome fits,
/// its floor one lake around an island, fed by falls from its roof. Where the drawn size does
/// not fit, smaller ones try.
fn sea(site: &Site, model: &dyn WorldModel) -> Option<Arc<dyn CavernShape>> {
    let seed = site.seed;
    // Under the high ground nearby: only there its dome stays above the trial chambers.
    let [x, z] = peak(model, [site.x, site.z]);
    if height(model, [x, z]) < f64::from(model.sea_level()) + SEA_GROUND {
        return None;
    }
    let site = &Site { x, z, ..*site };
    let smallest = f64::from(kinds::UNDERGROUND_SEA.sizes().0);
    let mut tried = f64::NAN;
    SEA_SCALES.iter().find_map(|&scale| {
        let size = (site.size * scale).max(smallest);
        if (size - tried).abs() < 1.0 {
            return None;
        }
        tried = size;
        let site = Site {
            y: f64::MAX,
            size,
            ..*site
        };
        let spec = HallSpec {
            height: Some((size * between(seed, 0x5e0, 0.15, 0.2)).clamp(60.0, 100.0)),
            fitted: true,
            light: false,
            ..HallSpec::great(Some(HallVariant::Columns))
        };
        let shape = build_spec(&site, model, spec)?;
        let hall = main_hall(&shape)?;
        // Deeper, it would meet the trial chambers: a smaller one may lie higher.
        if hall.floor() < f64::from(model.sea_level()) - SEA_FLOOR {
            return None;
        }
        let basin = Basin::new(hall, SEA_LAKE.0, SEA_LAKE.1, sub(seed, 0x5e1))?
            .deeper()
            .with_island();
        let want = SEA_FALLS.0 + whole(between(seed, 0x5e2, 0.0, SEA_FALLS.1 + 0.99));
        let falls = water::falls_into(&basin, want, sub(seed, 0x5e3));
        let lake: Arc<dyn CavernShape> = Arc::new(Lake::water(shape, basin, falls));
        Some(lake)
    })
}

/// The highest ground within [`CLIMB`] blocks of `from`, found by climbing the slope.
fn peak(model: &dyn WorldModel, from: [f64; 2]) -> [f64; 2] {
    let height = |p: [f64; 2]| height(model, p);
    let (mut at, mut top) = (from, height(from));
    for step in CLIMB_STEPS {
        loop {
            let best = (0..8)
                .map(|k| {
                    let a = TAU * f64::from(k) / 8.0;
                    [at[0] + step * a.cos(), at[1] + step * a.sin()]
                })
                .filter(|p| (p[0] - from[0]).hypot(p[1] - from[1]) <= f64::from(CLIMB))
                .map(|p| (p, height(p)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((p, h)) if h > top => (at, top) = (p, h),
                _ => break,
            }
        }
    }
    at
}

/// The ground's height at `(x, z)`.
fn height(model: &dyn WorldModel, [x, z]: [f64; 2]) -> f64 {
    let mut out = [ColumnSample::default()];
    model.sample(&[[block(x), block(z)]], HEIGHT, &mut out);
    f64::from(out[0].height)
}

/// The block holding coordinate `v`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "coordinates of the climb lie far inside i32"
)]
fn block(v: f64) -> i32 {
    v.floor() as i32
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
                    .pool(
                        foot[0] + FOOT_CLEAR * a.cos(),
                        foot[1] + FOOT_CLEAR * a.sin(),
                    )
                    .is_some()
            });
        if !wet {
            return Some(Arc::new(Lake::lava(shape, basin)));
        }
    }
    None
}
