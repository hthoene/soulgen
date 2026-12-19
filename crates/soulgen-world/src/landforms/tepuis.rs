//! Tepuis: an exaggerated form of the table mountains of the Guiana Highlands. Sheer-walled,
//! flat-topped mountains a few hundred blocks wide stand alone over warm land (Vanilla's
//! jungles and savannas), each a forest island high above the land around, with talus at the
//! foot of its walls. They stand on the other landforms (hills, plains, karst) instead of
//! mixing with them.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::hash::unit;
use soulgen_noise::{Cells, Fractal, Warp};

use super::{
    Build, EROSION, HOT, LandformsConfig, Member, Site, WARM, above, between, smoothstep, stretched,
};

soulgen_config::options! {
    /// Tepuis.
    pub struct TepuisOptions {
        /// Whether tepuis grow.
        pub enabled: bool = true;
        /// Height of the tallest tepuis' tops above the land's base height (hills reach about
        /// half of it), in blocks.
        pub height_blocks: f64 = 140.0, 24.0..=220.0;
        /// Distance between neighbouring tepuis, in blocks.
        pub spacing_blocks: f64 = 800.0, 256.0..=4096.0;
        /// Share of places between 0 and 1 that hold a tepui.
        pub density: f64 = 0.6, 0.0..=1.0;
    }
}

pub(super) fn build(config: &LandformsConfig, at: &Build) -> Option<Member> {
    let options = &config.tepuis;
    let spacing = options.spacing_blocks;
    Member::standing(options.enabled, || Tepuis {
        tables: Cells::new(at.seed.derive("landform.tepuis"), 0.5),
        occurrence: at.fractal("landform.tepuis.occurrence", 3, 3200.0),
        edges: at.fractal("landform.tepuis.edges", 3, 48.0),
        surface: at.fractal("landform.tepuis.surface", 3, 96.0),
        warp: at.warp("landform.tepuis.warp", spacing / 4.0, 0.3),
        spacing: at.blocks(spacing),
        height: options.height_blocks,
        density: options.density,
    })
}

#[derive(Debug)]
struct Tepuis {
    /// One possible tepui per cell.
    tables: Cells,
    /// Where tepuis may stand: in regions, not over every warm land.
    occurrence: Fractal,
    /// Notches, buttresses and gullies in the walls.
    edges: Fractal,
    /// Rough ground on the tops.
    surface: Fractal,
    /// Bends the round tables into irregular outlines.
    warp: Warp,
    spacing: f64,
    height: f64,
    density: f64,
}

/// Width of the near-vertical wall, in blocks.
const WALL_BLOCKS: f64 = 5.0;
/// Width of the talus slope at the foot of the walls, in blocks.
const TALUS_BLOCKS: f64 = 36.0;
/// Share of a tepui's height that its talus reaches up the wall.
const TALUS_SHARE: f64 = 0.2;

impl Tepuis {
    /// How fully the column belongs to tepuis, `0..=1`.
    fn presence(&self, at: &ColumnContext, site: &Site) -> f64 {
        let warm = between(site.temperature, WARM, HOT, 0.08);
        // Over hills and plains, not among mountains and tablelands.
        let lowland = above(site.erosion, EROSION[1], 0.1);
        let occurs = above(stretched(&self.occurrence, at.x, at.z), 0.0, 0.25);
        let inland = above(site.inland, 0.35, 0.15);
        warm * lowland * occurs * inland * site.land
    }
}

impl Landform for Tepuis {
    fn name(&self) -> &'static str {
        "tepuis"
    }

    fn weight(&self, at: &ColumnContext) -> f32 {
        crate::to_f32(self.presence(at, &Site::of(at)))
    }

    fn height(&self, at: &ColumnContext) -> f32 {
        let site = Site::of(at);
        let (x, z) = self.warp.warp2(at.x, at.z);
        let cell = self.tables.sample2(x / self.spacing, z / self.spacing);
        let (size, tall, present) = (
            unit(cell.id),
            unit(cell.id.rotate_left(21)),
            unit(cell.id.rotate_left(42)),
        );
        if present >= self.density {
            return 0.0;
        }
        // Radius and distance in blocks: 80 to 144 blocks at the default spacing.
        let radius = (0.1 + 0.08 * size) * self.spacing;
        let distance = cell.f1 * self.spacing + 10.0 * stretched(&self.edges, at.x, at.z);
        let wall = 1.0 - smoothstep(radius - WALL_BLOCKS, radius, distance);
        let talus = 1.0 - smoothstep(radius - WALL_BLOCKS, radius + TALUS_BLOCKS, distance);
        let top = 4.0 * stretched(&self.surface, at.x, at.z) * wall;
        let rise = (1.0 - TALUS_SHARE) * wall + TALUS_SHARE * talus * talus;
        // Lower towards the edge of their region, sinking into the land around.
        let height = self.height
            * (0.5 + 0.5 * tall)
            * (0.6 + 0.4 * site.inland)
            * smoothstep(0.0, 0.6, self.presence(at, &site));
        crate::to_f32(height * rise + top)
    }
}
