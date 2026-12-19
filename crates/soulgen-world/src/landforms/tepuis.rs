//! Tepuis: an exaggerated form of the table mountains of the Guiana Highlands. Steep-walled,
//! flat-topped mountains a few hundred blocks wide stand alone over warm land (Vanilla's
//! jungles and savannas), each a forest island above the land around. They rise out of that
//! land rather than standing on it: a talus apron of foothills climbs to the foot of their
//! walls, and the walls break into two cliffs with a ledge between them where the upper one
//! steps back. They raise the other landforms (hills, plains, karst) instead of mixing with
//! them, so their tops follow the land's gentle swells and their walls stay as high on every
//! side.

use soulgen_core::role::{ColumnContext, Landform};
use soulgen_noise::hash::{mix64, unit};
use soulgen_noise::outline::Lobes;
use soulgen_noise::{Cells, Fractal, Warp};

use super::{
    Build, EROSION, HOT, LandformsConfig, Member, Site, WARM, above, between, smoothstep, stretched,
};

soulgen_config::options! {
    /// Tepuis.
    pub struct TepuisOptions {
        /// Whether tepuis grow.
        pub enabled: bool = true;
        /// Height of the tallest tepuis' tops above the land around them, in blocks. Tepuis
        /// over flat land and near their region's edge stay lower.
        pub height_blocks: f64 = 64.0, 16.0..=160.0;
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
        ledges: at.fractal("landform.tepuis.ledges", 3, 40.0),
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
    /// How far the upper cliff steps back behind the lower one, along the walls.
    ledges: Fractal,
    /// Rough ground on the tops and foothills on the talus.
    surface: Fractal,
    /// Bends the round tables into irregular outlines.
    warp: Warp,
    spacing: f64,
    height: f64,
    density: f64,
}

/// How far a tepui's outline bulges and dents in lobes, as a share of its radius: with the
/// talus it stays inside a quarter cell, so no wall is cut straight at its cell's border.
const LOBES: f64 = 0.2;
/// Width of each near-vertical cliff, in blocks.
const WALL_BLOCKS: f64 = 4.0;
/// Width of the talus apron at the foot of the walls: blocks, plus blocks per block of the
/// tepui's height.
const TALUS_BLOCKS: (f64, f64) = (12.0, 0.6);
/// Share of a tepui's height that its talus reaches up the wall.
const TALUS_SHARE: f64 = 0.25;
/// Share of a tepui's height at the ledge between its lower and upper cliff.
const LEDGE_SHARE: f64 = 0.6;
/// Widest ledge, in blocks; along a third of the walls there is none and one cliff rises
/// from talus to top.
const LEDGE_BLOCKS: f64 = 16.0;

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

    /// Blocks the tepui raises the land at `at`.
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
        // Lower over flatter land and towards the edge of their region, sinking into the land.
        let rugged = 1.0 - smoothstep(EROSION[1], EROSION[4], site.erosion);
        let height = self.height
            * (0.55 + 0.45 * tall)
            * (0.7 + 0.3 * rugged)
            * (0.7 + 0.3 * site.inland)
            * smoothstep(0.0, 0.6, self.presence(at, &site));
        // Radius 64 to 120 blocks at the default spacing; outside it, `outside` blocks away.
        let (dx, dz) = (
            x / self.spacing - cell.point.0,
            z / self.spacing - cell.point.1,
        );
        let lobes = Lobes::new(mix64(cell.id), 1, 4).towards(dx, dz);
        let radius = (0.08 + 0.07 * size) * (1.0 + LOBES * lobes) * self.spacing;
        let outside = cell.f1 * self.spacing + 10.0 * stretched(&self.edges, at.x, at.z) - radius;
        let ledge = LEDGE_BLOCKS * (1.5 * stretched(&self.ledges, at.x, at.z) - 0.5).max(0.0);
        let lower = 1.0 - smoothstep(-WALL_BLOCKS, 0.0, outside);
        let upper = 1.0 - smoothstep(-ledge - WALL_BLOCKS, -ledge, outside);
        let rough = stretched(&self.surface, at.x, at.z);
        let talus_blocks = TALUS_BLOCKS.0 + TALUS_BLOCKS.1 * height;
        let talus = (1.0 - (outside / talus_blocks).clamp(0.0, 1.0)).powi(2);
        let rise = TALUS_SHARE * talus * (0.8 + 0.2 * rough)
            + (LEDGE_SHARE - TALUS_SHARE) * lower
            + (1.0 - LEDGE_SHARE) * upper;
        crate::to_f32(height * rise + 4.0 * rough * upper)
    }
}
