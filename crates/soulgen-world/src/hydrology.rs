//! Rivers and lakes: drainage of each continent on a coarse lattice, the river graph flowing
//! downhill to the ocean, meanders, valley profiles, water levels and waterfalls.
//!
//! [`SeaOnly`] is a placeholder until ROADMAP W4/W5: water stands at sea level, no rivers.

use soulgen_core::role::{ColumnContext, Hydrology, WaterSample};

/// Placeholder hydrology: the sea and nothing else.
#[derive(Debug)]
pub(crate) struct SeaOnly {
    sea_level: f32,
}

impl SeaOnly {
    pub(crate) fn new(sea_level: i32) -> Self {
        Self {
            sea_level: crate::as_f32(sea_level),
        }
    }
}

impl Hydrology for SeaOnly {
    fn sample(&self, _: &ColumnContext, _: f32) -> WaterSample {
        WaterSample {
            level: self.sea_level,
            river: 0.0,
            carve: 0.0,
        }
    }
}
