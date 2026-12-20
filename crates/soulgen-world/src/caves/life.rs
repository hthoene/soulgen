//! The caverns the cave life fills (`docs/design/caves.md`, C17 and C19): plain great halls
//! sited by their own profile; their giant mushrooms and dripstone columns grow in
//! [`crate::cave_life`].

use std::sync::Arc;

use soulgen_core::cave::{CaveKind, CaveLayer, CaveTier, Cavern, CavernShape, ProvinceMix};
use soulgen_core::field::{ColumnSample, WorldModel};

use super::caverns::{HallVariant, Site, build_hall};
use super::kinds::{self, Profile};

/// How far a hall's approach reaches beyond its radius, as the great halls'.
const APPROACH_REACH: i32 = 400;

/// Humidity from which a kind that wants humid ground above fits fully, and up to which it
/// fades to [`DRY_SHARE`] of its weight (Vanilla's humid band: dark forests, swamps).
const HUMID: (f32, f32) = (-0.1, 0.3);
/// The share of its weight a kind that wants humid ground keeps under dry ground.
const DRY_SHARE: f64 = 0.2;

/// A cavern kind built as a plain great hall.
#[derive(Debug)]
pub(super) struct HallKind {
    profile: Profile,
    /// Whether it lies mostly under humid ground.
    humid: bool,
}

/// C17: halls of giant mushrooms, mostly under humid ground (dark forests, swamps).
pub(super) const MUSHROOM_CAVERNS: HallKind = HallKind {
    profile: kinds::MUSHROOM_CAVERNS,
    humid: true,
};
/// C19: dripstone cathedrals, mostly in karst.
pub(super) const DRIPSTONE_CATHEDRALS: HallKind = HallKind {
    profile: kinds::DRIPSTONE_CATHEDRALS,
    humid: false,
};

impl CaveKind for HallKind {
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
        let weight = self.profile.weight(mix, column, landform);
        if !self.humid {
            return weight;
        }
        let t = ((column.climate.humidity - HUMID.0) / (HUMID.1 - HUMID.0)).clamp(0.0, 1.0);
        weight * (DRY_SHARE + (1.0 - DRY_SHARE) * f64::from(t))
    }

    fn extent(&self, size: i32) -> (i32, i32) {
        self.profile.extent(size)
    }

    fn reach(&self) -> i32 {
        APPROACH_REACH
    }

    fn build(&self, cavern: &Cavern, model: &dyn WorldModel) -> Option<Arc<dyn CavernShape>> {
        let site = Site {
            x: f64::from(cavern.x),
            z: f64::from(cavern.z),
            y: f64::from(cavern.y),
            size: f64::from(cavern.size),
            seed: cavern.seed,
        };
        let shape = build_hall(&site, model, Some(HallVariant::Plain))?;
        Some(Arc::new(shape))
    }
}
