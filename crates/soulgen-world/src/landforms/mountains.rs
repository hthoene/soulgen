//! Mountains: ranges of sharp ridges and deep valleys where erosion is low (Vanilla's erosion
//! levels E0–E1), rising towards the lowest erosion, where Vanilla's biome table places jagged,
//! frozen and stony peaks, and a little more where the ridges input peaks; lowest towards the
//! coast.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::{Fractal, Warp};

use super::{Build, EROSION, LandformsConfig, Member, Site, above, below, smoothstep, stretched};

soulgen_config::options! {
    /// Mountains.
    pub struct MountainsOptions {
        /// Whether mountains grow.
        pub enabled: bool = true;
        /// How much ground mountains claim from their neighbours, as a factor on their weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of the highest summits above the land around the range, in blocks.
        pub height_blocks: f64 = 210.0, 16.0..=280.0;
        /// Distance between neighbouring ridges, in blocks.
        pub size_blocks: f64 = 760.0, 128.0..=4096.0;
        /// How sharp the crests are: 0 rounds them off, 1 makes knife-edged arêtes with horns
        /// where two ridges meet.
        pub aretes: f64 = 0.8, 0.0..=1.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.mountains;
    let size = options.size_blocks;
    Member::new(options.enabled, options.share, || Mountains {
        ridges: at.fractal("landform.mountains", 7, size),
        crest_lines: at.fractal("landform.mountains", CREST_OCTAVES, size),
        cross_ridges: at.fractal("landform.mountains.cross", CREST_OCTAVES, size * 0.8),
        massifs: at.fractal("landform.mountains.massifs", 3, size * 3.0),
        foothills: at.fractal("landform.mountains.foothills", 4, size / 3.0),
        rough: at.fractal("landform.mountains.rough", 4, size / 12.0),
        warp: at.warp("landform.mountains.warp", size, 0.3),
        height: options.height_blocks,
        aretes: options.aretes,
    })
}

#[derive(Debug)]
struct Mountains {
    ridges: Fractal,
    /// The first octave of `ridges` alone: 1 on the main crests, where arêtes stand.
    crest_lines: Fractal,
    /// A second set of crest lines: horns rise where it crosses the first.
    cross_ridges: Fractal,
    /// Which parts of a range carry its highest summits.
    massifs: Fractal,
    /// Rough ground between the ridges.
    foothills: Fractal,
    /// Crags and gullies, strongest high up.
    rough: Fractal,
    warp: Warp,
    height: f64,
    aretes: f64,
}

/// Octaves of the crest lines: the main crests of the ridges, without their detail.
const CREST_OCTAVES: u8 = 1;
/// Height of an arête's knife edge above the rounded crest, as a share of the range's height.
const KNIFE: f64 = 0.4;
/// Crest-line values from which the knife edge rises: a band a few dozen blocks wide.
const KNIFE_FROM: f64 = 0.88;
/// Height of a horn above the arêtes it joins, as a share of the range's height.
const HORN: f64 = 0.45;
/// Crest-line values from which a horn rises: wider than the knife edge, a pyramid.
const HORN_FROM: f64 = 0.8;

impl Landform for Mountains {
    fn name(&self) -> &'static str {
        "mountains"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let rugged = below(site.erosion, EROSION[1], 0.12);
        crate::to_f32(rugged * site.land)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let ridge = self.ridges.ridged2(x, z);
        let crest = smoothstep(0.3, 0.9, ridge);
        // Arêtes: a knife edge on the main crests with concave flanks, steepest at the top;
        // pyramidal horns where a second set of crest lines crosses them.
        let line = self.crest_lines.ridged2(x, z);
        let knife = ((line - KNIFE_FROM) / (1.0 - KNIFE_FROM)).max(0.0);
        let along = ((line - HORN_FROM) / (1.0 - HORN_FROM)).max(0.0);
        let across = ((self.cross_ridges.ridged2(x, z) - HORN_FROM) / (1.0 - HORN_FROM)).max(0.0);
        let horn = (along * across).powi(2);
        // Only where the full ridges crest too: the crest lines alone also cross their flanks.
        let top = smoothstep(0.6, 0.8, ridge);
        let aretes = self.aretes * top * (KNIFE * knife * knife + HORN * horn);
        let massif = (0.75 + 0.5 * stretched(&self.massifs, at.x, at.z)).clamp(0.35, 1.0);
        let foothills = 0.5 + 0.5 * stretched(&self.foothills, x, z);
        // Ranges rise gradually from the edge of their region towards the lowest erosion: no
        // wall where the weight changes.
        let core = below(site.erosion, -0.5, 0.3);
        // The ridges input changes within a few dozen blocks: it only tilts the summits, so
        // peak biomes sit on the highest ground without walls where it changes.
        let lift = (0.8 + 0.2 * above(site.peaks, 0.2, 0.6))
            * (0.2 + 0.8 * core)
            * (0.6 + 0.4 * site.inland);
        // The whole range stands raised; ridges and summits rise from that.
        let rough = stretched(&self.rough, x, z);
        let shape = massif * (0.25 + 0.75 * crest * crest + aretes)
            + 0.08 * foothills
            + 0.07 * crest * rough;
        crate::to_f32(self.height * lift * shape)
    }
}
