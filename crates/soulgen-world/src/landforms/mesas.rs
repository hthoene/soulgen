//! Mesas: buttes and mesas of layered rock rising in terraces out of a flat desert floor, like
//! Monument Valley, where it is hot (Vanilla's badlands and wooded badlands) and erosion is not
//! high.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::{Fractal, Warp};

use super::{
    Build, EROSION, HOT, LandformsConfig, Member, Site, above, below, rhythm, smoothstep,
    stretched, terrace,
};

soulgen_config::options! {
    /// Mesas.
    pub struct MesasOptions {
        /// Whether mesas grow.
        pub enabled: bool = true;
        /// How much ground mesas claim from their neighbours, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of the highest mesas above the desert floor, in blocks.
        pub height_blocks: f64 = 84.0, 8.0..=160.0;
        /// Height of one terrace, in blocks.
        pub terrace_blocks: f64 = 9.0, 3.0..=40.0;
        /// Distance between neighbouring mesas, in blocks.
        pub size_blocks: f64 = 420.0, 64.0..=2048.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.mesas;
    let size = options.size_blocks;
    Member::new(options.enabled, options.share, || Mesas {
        tops: at.fractal("landform.mesas", 5, size),
        floor: at.fractal("landform.mesas.floor", 3, size / 3.0),
        warp: at.warp("landform.mesas.warp", size, 0.3),
        rhythm: at.fractal("landform.mesas.rhythm", 1, size * 2.0),
        height: options.height_blocks,
        terrace: options.terrace_blocks,
    })
}

#[derive(Debug)]
struct Mesas {
    tops: Fractal,
    /// Low dunes and washes of the desert floor.
    floor: Fractal,
    warp: Warp,
    /// Varies the heights of the terraces.
    rhythm: Fractal,
    height: f64,
    terrace: f64,
}

impl Landform for Mesas {
    fn name(&self) -> &'static str {
        "mesas"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let hot = above(site.temperature, HOT, 0.1);
        let rough = below(site.erosion, EROSION[3], 0.15);
        crate::to_f32(1.2 * hot * rough * site.land)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let level = stretched(&self.tops, x, z);
        // Steep walls around the tops, and a gentler rise of the land they stand on.
        let butte = 0.7 * smoothstep(0.1, 0.16, level) + 0.3 * smoothstep(-0.3, 0.45, level);
        let phase = rhythm(&self.rhythm, at.x, at.z);
        let rock = terrace(self.height * butte, self.terrace, 0.3, phase);
        let floor = 3.0 * stretched(&self.floor, at.x, at.z);
        crate::to_f32((rock + floor) * (0.4 + 0.6 * site.inland))
    }
}
