//! Plains: wide, gently rolling lowland where erosion is high (Vanilla's flat erosion levels),
//! broken in places by rolling downs, and the uneven floor of the sea, where no other landform
//! grows.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::Fractal;

use super::{Build, EROSION, LandformsConfig, Member, Site, above, stretched};

soulgen_config::options! {
    /// Plains.
    pub struct PlainsOptions {
        /// Whether plains grow; without them coasts and the sea floor take the neighbouring
        /// landforms' shapes.
        pub enabled: bool = true;
        /// How much ground plains claim from their neighbours, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of the gentle swells, in blocks.
        pub height_blocks: f64 = 18.0, 0.0..=48.0;
        /// Height of the rolling downs that break up the plains in places, in blocks; 0 keeps
        /// every plain gentle.
        pub downs_blocks: f64 = 52.0, 0.0..=96.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.plains;
    Member::new(options.enabled, options.share, || Plains {
        roll: at.fractal("landform.plains", 4, 480.0),
        swell: at.fractal("landform.plains.swell", 2, 1800.0),
        downs: at.fractal("landform.plains.downs", 4, 260.0),
        downland: at.fractal("landform.plains.downland", 2, 2400.0),
        height: options.height_blocks,
        downs_height: options.downs_blocks,
    })
}

#[derive(Debug)]
struct Plains {
    /// Low undulation.
    roll: Fractal,
    /// Broad rises: plains are not flat.
    swell: Fractal,
    /// Rounded rises of the downs.
    downs: Fractal,
    /// Which plains are downland: wide stretches, with open flat land between.
    downland: Fractal,
    height: f64,
    downs_height: f64,
}

impl Landform for Plains {
    fn name(&self) -> &'static str {
        "plains"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let flat = above(site.erosion, EROSION[3], 0.2);
        crate::to_f32(flat.max(1.0 - site.land))
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let roll = stretched(&self.roll, at.x, at.z);
        let swell = stretched(&self.swell, at.x, at.z).max(0.0);
        let shape = 0.5 * roll + 0.6 * swell;
        // Downs only on land: the coast and the sea floor stay low.
        let downland = above(stretched(&self.downland, at.x, at.z), -0.35, 0.35) * site.land;
        let rise = (0.5 + 0.6 * stretched(&self.downs, at.x, at.z)).clamp(0.0, 1.0);
        let downs = self.downs_height * downland * rise * rise;
        crate::to_f32((self.height * shape + downs) * (0.35 + 0.65 * site.inland))
    }
}
