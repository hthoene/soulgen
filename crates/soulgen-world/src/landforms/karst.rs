//! Tower karst: an exaggerated form of the limestone towers of Guilin and Ha Long Bay. Steep,
//! round-topped towers rise from a warm, humid lowland (Vanilla's jungles) in clusters, with
//! gaps of lowland between them for paths and rivers.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::hash::{mix64, unit};
use soulgen_noise::outline::Lobes;
use soulgen_noise::{Cells, Fractal, Warp};

use super::{
    Build, EROSION, HOT, HUMID, LandformsConfig, Member, Site, WARM, above, between, smoothstep,
    stretched,
};

/// How far a tower's outline bulges and dents in lobes, as a share of its radius.
const LOBES: f64 = 0.22;

soulgen_config::options! {
    /// Tower karst.
    pub struct KarstOptions {
        /// Whether tower karst grows.
        pub enabled: bool = true;
        /// How much ground tower karst claims from its neighbours, as a factor on its weight.
        pub share: f64 = 1.0, 0.0..=8.0;
        /// Height of the tallest towers above the lowland, in blocks.
        pub height_blocks: f64 = 100.0, 16.0..=180.0;
        /// Distance between neighbouring towers, in blocks.
        pub spacing_blocks: f64 = 64.0, 24.0..=256.0;
        /// Share of places between 0 and 1 that hold a tower.
        pub density: f64 = 0.6, 0.0..=1.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.karst;
    let spacing = options.spacing_blocks;
    Member::new(options.enabled, options.share, || Karst {
        towers: Cells::new(at.seed.derive("landform.karst"), 0.6),
        occurrence: at.fractal("landform.karst.occurrence", 3, 2400.0),
        lowland: at.fractal("landform.karst.lowland", 3, spacing * 2.0),
        warp: at.warp("landform.karst.warp", spacing / 2.0, 0.25),
        spacing: at.blocks(spacing),
        height: options.height_blocks,
        density: options.density,
    })
}

#[derive(Debug)]
struct Karst {
    /// One possible tower per cell.
    towers: Cells,
    /// Where tower karst may grow: in patches, not in every jungle.
    occurrence: Fractal,
    lowland: Fractal,
    /// Bends the round towers into irregular ones.
    warp: Warp,
    spacing: f64,
    height: f64,
    density: f64,
}

impl Landform for Karst {
    fn name(&self) -> &'static str {
        "karst"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let warm = between(site.temperature, WARM, HOT, 0.08);
        let humid = above(site.humidity, HUMID, 0.1);
        let middle = between(site.erosion, EROSION[1], EROSION[4], 0.1);
        let occurs = above(stretched(&self.occurrence, at.x, at.z), 0.05, 0.2);
        crate::to_f32(1.4 * warm * humid * middle * occurs * site.land)
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let cell = self.towers.sample2(x / self.spacing, z / self.spacing);
        let (size, tall, present) = (
            unit(cell.id),
            unit(cell.id.rotate_left(21)),
            unit(cell.id.rotate_left(42)),
        );
        let lowland = 3.0 * stretched(&self.lowland, at.x, at.z);
        if present >= self.density {
            return crate::to_f32(lowland);
        }
        // Radius in cell units, lobed; walls nearly vertical, tops rounded.
        let lobes = Lobes::new(mix64(cell.id), 1, 4).towards(
            x / self.spacing - cell.point.0,
            z / self.spacing - cell.point.1,
        );
        let radius = (0.2 + 0.14 * size) * (1.0 + LOBES * lobes);
        let wall = 1.0 - smoothstep(radius * 0.85, radius, cell.f1);
        let from_centre = (cell.f1 / radius).min(1.0);
        let dome = 1.0 - 0.3 * from_centre * from_centre;
        let height = self.height * (0.45 + 0.55 * tall) * (0.5 + 0.5 * site.inland);
        crate::to_f32(lowland + height * wall * dome)
    }
}
