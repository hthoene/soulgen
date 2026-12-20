//! The great caverns as kinds of the cave plan: each wraps the plan's profile of its kind (where
//! it fits, its sizes and layers) and builds its shape ([`super::build()`]).

use std::sync::Arc;

use soulgen_core::cave::{
    CaveKind, CaveLayer, CaveTier, Cavern, CavernShape, Opening, ProvinceMix,
};
use soulgen_core::field::{ColumnSample, WorldModel};

use super::{Great, Shape, Site, build, build_hall, sub, unit};
use crate::caves::kinds::{self, Profile};
use crate::caves::water;

/// How far an approach reaches beyond a cavern's radius: its run, its start inside the cavern
/// and its mouth.
const APPROACH_REACH: i32 = 400;

/// One kind of great cavern.
#[derive(Debug)]
pub(in crate::caves) struct GreatKind {
    profile: Profile,
    great: Great,
}

/// C1.
pub(in crate::caves) const GREAT_HALLS: GreatKind = GreatKind {
    profile: kinds::GREAT_HALLS,
    great: Great::Hall,
};
/// C2.
pub(in crate::caves) const CHASMS: GreatKind = GreatKind {
    profile: kinds::CHASMS,
    great: Great::Chasm,
};
/// C3.
pub(in crate::caves) const SHAFTS: GreatKind = GreatKind {
    profile: kinds::SHAFTS,
    great: Great::Shaft,
};
/// C4.
pub(in crate::caves) const KARST_GALLERIES: GreatKind = GreatKind {
    profile: kinds::KARST_GALLERIES,
    great: Great::Galleries,
};
/// C5.
pub(in crate::caves) const MOUNTAIN_HALLS: GreatKind = GreatKind {
    profile: kinds::MOUNTAIN_HALLS,
    great: Great::MountainHall,
};
/// C6.
pub(in crate::caves) const WALK_IN_MOUTHS: GreatKind = GreatKind {
    profile: kinds::WALK_IN_MOUTHS,
    great: Great::Mouth,
};
/// C7.
pub(in crate::caves) const SINKHOLES: GreatKind = GreatKind {
    profile: kinds::SINKHOLES,
    great: Great::Sinkhole,
};
/// C8.
pub(in crate::caves) const SEA_CAVES: GreatKind = GreatKind {
    profile: kinds::SEA_CAVES,
    great: Great::SeaCave,
};

/// Salt of a great hall's lake.
const LAKE: u64 = 0x1a4e;
/// Continentalness of the coasts sea caves look for: shallow sea to the first land.
const COAST: (f32, f32) = (-0.3, -0.05);

impl CaveKind for GreatKind {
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
        if self.great == Great::SeaCave {
            let c = column.climate.continentalness;
            return if (COAST.0..=COAST.1).contains(&c) {
                0.6
            } else {
                0.0
            };
        }
        self.profile.weight(mix, column, landform)
    }

    fn extent(&self, size: i32) -> (i32, i32) {
        self.profile.extent(size)
    }

    fn reach(&self) -> i32 {
        match self.great {
            Great::Hall | Great::Chasm | Great::Shaft | Great::Galleries | Great::Mouth => {
                APPROACH_REACH
            }
            Great::MountainHall => 180,
            Great::Sinkhole => 40,
            Great::SeaCave => 160,
        }
    }

    fn build(&self, cavern: &Cavern, model: &dyn WorldModel) -> Option<Arc<dyn CavernShape>> {
        let site = Site {
            x: f64::from(cavern.x),
            z: f64::from(cavern.z),
            y: f64::from(cavern.y),
            size: f64::from(cavern.size),
            seed: cavern.seed,
        };
        let shape = match self.great {
            Great::Hall => build_hall(&site, model, None),
            great => build(great, &site, model),
        }?;
        // A share of the great halls holds a lake.
        if self.great == Great::Hall && unit(cavern.seed, LAKE) < water::HALL_LAKES {
            return Some(
                match water::lake_in(shape, 0.3, 0.55, sub(cavern.seed, LAKE)) {
                    Ok(lake) => Arc::new(lake),
                    Err(shape) => Arc::new(shape),
                },
            );
        }
        Some(Arc::new(shape))
    }
}

impl CavernShape for Shape {
    fn bounds(&self) -> [i32; 6] {
        blocks(&Shape::bounds(self))
    }

    fn boxes(&self, out: &mut Vec<[i32; 6]>) {
        out.extend(Shape::boxes(self).map(|b| blocks(&b)));
    }

    fn carve(&self, x: f64, y: f64, z: f64) -> f32 {
        crate::to_f32(-self.depth([x, y, z]))
    }

    fn fill(&self, x: f64, y: f64, z: f64) -> f32 {
        crate::to_f32(self.kept([x, y, z]))
    }

    fn span(&self, x: f64, z: f64) -> Option<(f32, f32)> {
        Shape::span(self, x, z).map(|(f, c)| (crate::to_f32(f), crate::to_f32(c)))
    }

    fn openings(&self, out: &mut Vec<Opening>) {
        out.extend_from_slice(Shape::openings(self));
    }
}

/// The blocks of `b`, grown to whole blocks.
fn blocks(b: &super::Box3) -> [i32; 6] {
    let lo = b.min.map(|v| super::build::block(v.floor()));
    let hi = b.max.map(|v| super::build::block(v.ceil()));
    [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
}
