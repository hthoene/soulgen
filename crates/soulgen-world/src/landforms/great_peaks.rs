//! Great peaks: an exaggerated form of the highest mountains, inspired by the Himalaya and the
//! Karakoram but taller still. Far inland where erosion is lowest (Vanilla's E0, where its
//! biome table places the peaks), sharp summits tower over the ranges around them. Rare by
//! design.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::{Fractal, Warp};

use super::{Build, EROSION, LandformsConfig, Member, Site, above, below, smoothstep, stretched};

soulgen_config::options! {
    /// Great peaks.
    pub struct GreatPeaksOptions {
        /// Whether great peaks grow; without them the mountains are the highest land.
        pub enabled: bool = true;
        /// How much ground great peaks claim from the mountains, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of the highest summits above the land around them, in blocks (the ground
        /// stays under `landforms.max_height`).
        pub height_blocks: f64 = 230.0, 64.0..=300.0;
        /// Distance between neighbouring summits, in blocks.
        pub size_blocks: f64 = 1100.0, 256.0..=4096.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.great_peaks;
    let size = options.size_blocks;
    Member::new(options.enabled, options.share, || GreatPeaks {
        ridges: at.fractal("landform.great_peaks", 8, size),
        rough: at.fractal("landform.great_peaks.rough", 4, size / 12.0),
        occurrence: at.fractal("landform.great_peaks.occurrence", 3, size * 4.0),
        warp: at.warp("landform.great_peaks.warp", size, 0.35),
        height: options.height_blocks,
    })
}

#[derive(Debug)]
struct GreatPeaks {
    ridges: Fractal,
    /// Crags and gullies on the slopes.
    rough: Fractal,
    /// Where great peaks may rise at all: they are rarer than the climate alone would allow.
    occurrence: Fractal,
    warp: Warp,
    height: f64,
}

impl GreatPeaks {
    /// How fully the column belongs to great peaks, `0..=1`.
    fn presence(&self, at: &ColumnContext, site: &Site) -> f64 {
        let rugged = below(site.erosion, EROSION[0], 0.2);
        let inland = above(site.inland, 0.55, 0.3);
        let occurs = above(stretched(&self.occurrence, at.x, at.z), -0.1, 0.35);
        rugged * inland * occurs * site.land
    }
}

impl Landform for GreatPeaks {
    fn name(&self) -> &'static str {
        "great_peaks"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        crate::to_f32(1.3 * self.presence(at, &Site::of(at)))
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let crest = smoothstep(0.15, 0.85, self.ridges.ridged2(x, z));
        // Rising gradually from the edge of their region: no wall where the weight changes.
        let lift = (0.85 + 0.15 * above(site.peaks, 0.5, 0.4)) * self.presence(at, &site);
        let rough = stretched(&self.rough, x, z);
        let shape = 0.15 + 0.85 * crest * crest + 0.06 * crest * rough;
        crate::to_f32(self.height * lift * shape)
    }
}
