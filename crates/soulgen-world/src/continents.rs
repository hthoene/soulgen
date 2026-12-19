//! Continents and oceans: where land is, how high it rises at large scale, coasts, shelves, the
//! deep ocean with its trenches and seamounts, islands and mushroom islands. Mountains, hills
//! and valleys are not this module's: landforms ([`crate::landform`]) and rivers
//! ([`crate::hydrology`]) shape the land on top of it.
//!
//! The world is a jittered grid of continent cells (`docs/ARCHITECTURE.md`, "Rivers"). Each cell
//! holds one continent, an archipelago or open ocean, and its land stays inside the cell with an
//! ocean margin: oceans are large by construction and every continent drains on its own. Within
//! a cell, `t = f1 / f2` (cell noise, Worley 1996) is 0 at the cell's point and 1 on its border;
//! a continent is where `t` stays below its size, its coast bent by domain warping and fractal
//! noise. The signed coast distance gives the profile (`docs/ARCHITECTURE.md`, "Oceans"): land
//! rising inland, the shelf, the slope and the deep ocean floor with its relief and trenches.
//! Seamounts, volcanic islands and mushroom islands rise from the deep floor at rare spots.
//!
//! Continentalness, the biome input, follows the coast distance on land and the water depth at
//! sea, so Vanilla's biome table picks coast, ocean and deep ocean biomes where the ground is
//! that, at every temperature the climate gives. Around mushroom islands it falls below `-1.05`
//! (mushroom fields).

use soulgen_config::{Problems, Section};
use soulgen_core::role::{Bounds, ContinentSample, Continents};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::{mix64, unit};
use soulgen_noise::outline::Lobes;
use soulgen_noise::{Cells, Fractal, FractalParams, Warp, cell::EXACT_JITTER};

/// Continentalness of mushroom islands and the sea around them: Vanilla's table picks mushroom
/// fields below `-1.05`.
const MUSHROOM_CONTINENTALNESS: f64 = -1.15;
/// Coast distances saturate here, in blocks: no profile changes farther from a coast.
const FAR_BLOCKS: f64 = 4096.0;
/// The `t` (0 at the cell's point, 1 on its border) over which the ocean margin pulls a cell's
/// land seaward by [`MARGIN_PULL`] (in `t`), so its shelf and slope end inside the cell ...
const MARGIN: (f64, f64) = (0.8, 0.97);
/// See [`MARGIN`].
const MARGIN_PULL: f64 = 1.5;
/// ... and over which the coast distance then goes to [`FAR_BLOCKS`] at sea: neighbouring cells
/// meet on the same deep floor.
const EDGE: (f64, f64) = (0.93, 1.0);
/// How far a continent's outline (lobes, large bays) and its coast's detail (small bays,
/// headlands) move its coast with [`ContinentsConfig::coast_roughness`] 1, in `t`.
const COAST_SHIFT: (f64, f64) = (0.22, 0.06);
/// The largest `t` a continent's outline reaches, approached smoothly over [`REACH_SOFTNESS`]:
/// its coast stays clear of the ocean margin, which would cut it straight.
const REACH: f64 = 0.72;
/// See [`REACH`].
const REACH_SOFTNESS: f64 = 0.12;
/// How far a cell's land may lie from its point, in cells: the farthest a position of the cell
/// is from its point (jittered grid) plus the warp's reach.
const LAND_REACH_CELLS: f64 = 1.8;
/// Step of the scan for a cell's land, in blocks.
const LAND_SCAN_BLOCKS: f64 = 256.0;
/// How much a continent's size varies from cell to cell around
/// [`ContinentsConfig::continent_size`], in `t`.
const SIZE_SPREAD: f64 = 0.1;
/// Blocks per unit of the archipelago noise near its coasts: converts it to a coast distance.
const ISLAND_SPAN_BLOCKS: f64 = 600.0;
/// Width of the continental slope between the shelf edge and the deep ocean floor, in blocks.
const SLOPE_BLOCKS: f64 = 320.0;
/// The land's rise inland: it approaches this height above sea level far from the coast ...
const LAND_RISE_BLOCKS: f64 = 50.0;
/// ... and is half way up this far inland, in blocks.
const LAND_HALF_BLOCKS: f64 = 2200.0;
/// Relief of the deep ocean floor, blocks up and down.
const FLOOR_RELIEF_BLOCKS: f64 = 6.0;
/// Spacing of the cells that may hold a seamount or volcanic island, in blocks.
const SEAMOUNT_CELL_BLOCKS: f64 = 2048.0;
/// Spacing of the cells that may hold a mushroom island, in blocks.
const MUSHROOM_CELL_BLOCKS: f64 = 4096.0;
/// Jitter of the seamount and mushroom island cells: points stay at least half a cell apart, so
/// a spot reaching less than a quarter cell never crosses its cell's border.
const SPOT_JITTER: f64 = 0.5;
/// How much the rims of seamounts and islands bulge and dent in lobes, and fray, as shares
/// of their radius, and the most both reach together.
const RIM_LOBES: f64 = 0.25;
/// See [`RIM_LOBES`].
const RIM_FRAY: f64 = 0.12;
/// See [`RIM_LOBES`].
const RIM_SWING: f64 = RIM_LOBES + RIM_FRAY;
/// Size of the fray of their rims, blocks.
const RIM_BLOCKS: f64 = 160.0;
/// Salt of the lobes of their rims.
const RIM_SALT: u64 = 0x6c0b_e5a1;
/// Land continentalness by coast distance (blocks inland): coast, near, mid and far inland.
const LAND_CONTINENTALNESS: [(f64, f64); 5] = [
    (0.0, -0.19),
    (48.0, -0.11),
    (400.0, 0.03),
    (1500.0, 0.3),
    (FAR_BLOCKS, 1.0),
];

soulgen_config::options! {
    /// Continents and oceans: how large continents are, how ragged their coasts, how wide and
    /// deep the seas around them, and how often islands rise from the deep ocean.
    pub struct ContinentsConfig {
        /// Spacing of the continent cells, in blocks. Each cell holds one continent, an
        /// archipelago or open ocean: larger cells give larger continents and wider oceans.
        pub cell_size_blocks: u32 = 8192, 2048..=32768;
        /// Share of the cells holding a continent.
        pub continent_share: f64 = 0.6, 0.0..=1.0;
        /// Share of the cells holding an archipelago; the cells neither continent nor
        /// archipelago are open ocean. Together with `continent_share` at most 1.
        pub archipelago_share: f64 = 0.2, 0.0..=1.0;
        /// How much of its cell a continent fills: 0.5 leaves about as much ocean as land
        /// between two continents.
        pub continent_size: f64 = 0.62, 0.3..=0.72;
        /// How ragged coasts are: 0 gives smooth round coasts, 2 deep bays, long peninsulas
        /// and many islands off the coast.
        pub coast_roughness: f64 = 1.0, 0.0..=2.0;
        /// Mean width of the continental shelf, the shallow sea along coasts, in blocks. It
        /// varies between half and one and a half times this.
        pub shelf_width_blocks: u32 = 600, 0..=2000;
        /// Depth of the water at the shelf's outer edge, in blocks.
        pub shelf_depth_blocks: u32 = 22, 4..=40;
        /// Depth of the deep ocean floor below sea level, in blocks; at least
        /// `shelf_depth_blocks` + 5.
        pub deep_ocean_depth_blocks: u32 = 46, 20..=90;
        /// How much deeper trenches cut into the deep ocean floor, in blocks; with
        /// `deep_ocean_depth_blocks` at most 120.
        pub trench_depth_blocks: u32 = 26, 0..=60;
        /// Chance of a seamount in each 2048-block cell; only those in the deep ocean rise.
        pub seamount_chance: f64 = 0.35, 0.0..=1.0;
        /// Chance that a seamount breaks the surface as a volcanic island.
        pub volcanic_island_chance: f64 = 0.25, 0.0..=1.0;
        /// Chance of a mushroom island in each 4096-block cell; only cells whose spot lies far
        /// out in the deep ocean get one.
        pub mushroom_island_chance: f64 = 0.2, 0.0..=1.0;
    }
}

impl Section for ContinentsConfig {
    const NAME: &'static str = "continents";

    fn rules(&self, problems: &mut Problems) {
        if self.continent_share + self.archipelago_share > 1.0 {
            problems.push(
                "continents.archipelago_share",
                "is more than 1 - continents.continent_share",
            );
        }
        if self.deep_ocean_depth_blocks < self.shelf_depth_blocks.saturating_add(5) {
            problems.push(
                "continents.deep_ocean_depth_blocks",
                "is less than continents.shelf_depth_blocks + 5",
            );
        }
        if self
            .deep_ocean_depth_blocks
            .saturating_add(self.trench_depth_blocks)
            > 120
        {
            problems.push(
                "continents.trench_depth_blocks",
                "is more than 120 - continents.deep_ocean_depth_blocks",
            );
        }
    }
}

/// Continents in cells, oceans between them.
#[derive(Debug)]
pub(crate) struct CellContinents {
    sea_level: f64,
    cell_blocks: f64,
    continent_share: f64,
    archipelago_share: f64,
    continent_size: f64,
    coast_roughness: f64,
    shelf_width: f64,
    shelf_depth: f64,
    deep_depth: f64,
    trench_depth: f64,
    seamount_chance: f64,
    volcanic_island_chance: f64,
    mushroom_island_chance: f64,
    /// Continentalness at sea by water depth (blocks).
    ocean_continentalness: [(f64, f64); 5],
    cells: Cells,
    /// Bends the cells, and with them the continents' outlines.
    warp: Warp,
    outline: Fractal,
    coast: Fractal,
    shelf: Fractal,
    islands: Fractal,
    floor: Fractal,
    /// Trenches follow the zero lines of this noise: long winding curves.
    trenches: Fractal,
    trench_mask: Fractal,
    seamounts: Cells,
    mushrooms: Cells,
    /// Frays the outlines of seamounts and islands.
    rims: Fractal,
}

/// A cell's land at a column, before the deep sea's features.
#[derive(Debug, Clone, Copy)]
struct Coast {
    /// Signed coast distance, blocks: positive inland.
    distance: f64,
    /// The shelf's width here, blocks (0 on land).
    shelf: f64,
    /// The continent cell.
    cell: [i32; 2],
}

/// A feature rising from the deep ocean floor at a column.
#[derive(Debug, Clone, Copy)]
struct Rise {
    /// Its ground, blocks above sea level.
    ground: f64,
    /// Signed coast distance of its island, blocks.
    coast: f64,
}

impl CellContinents {
    /// The continents of `config` (checked by the schema) for `seed`.
    pub(crate) fn new(config: &ContinentsConfig, seed: WorldSeed, sea_level: i32) -> Self {
        let seed = seed.derive("continents");
        let part = |n: u64| mix64(seed ^ n);
        let fractal = |n: u64, octaves: u8, wavelength: f64| {
            let params = FractalParams {
                octaves,
                frequency: 1.0 / wavelength,
                ..FractalParams::default()
            };
            Fractal::new(part(n), params)
        };
        let cell_blocks = f64::from(config.cell_size_blocks);
        let shelf_depth = f64::from(config.shelf_depth_blocks);
        let deep_depth = f64::from(config.deep_ocean_depth_blocks);
        let trench_depth = f64::from(config.trench_depth_blocks);
        let warp = FractalParams {
            octaves: 3,
            frequency: 1.5 / cell_blocks,
            ..FractalParams::default()
        };
        Self {
            sea_level: f64::from(sea_level),
            cell_blocks,
            continent_share: config.continent_share,
            archipelago_share: config.archipelago_share,
            continent_size: config.continent_size,
            coast_roughness: config.coast_roughness,
            shelf_width: f64::from(config.shelf_width_blocks),
            shelf_depth,
            deep_depth,
            trench_depth,
            seamount_chance: config.seamount_chance,
            volcanic_island_chance: config.volcanic_island_chance,
            mushroom_island_chance: config.mushroom_island_chance,
            ocean_continentalness: [
                (0.0, -0.19),
                (shelf_depth, -0.43),
                (shelf_depth + 0.3 * (deep_depth - shelf_depth), -0.47),
                (deep_depth, -0.75),
                (deep_depth + trench_depth.max(1.0), -1.0),
            ],
            cells: Cells::new(part(1), EXACT_JITTER),
            warp: Warp::new(part(2), warp, 0.45 * cell_blocks),
            outline: fractal(11, 4, 0.35 * cell_blocks),
            coast: fractal(3, 6, 1024.0),
            shelf: fractal(4, 2, 1536.0),
            islands: fractal(5, 5, 1024.0),
            floor: fractal(6, 4, 512.0),
            trenches: fractal(7, 2, 6144.0),
            trench_mask: fractal(8, 2, 4096.0),
            seamounts: Cells::new(part(9), SPOT_JITTER),
            mushrooms: Cells::new(part(10), SPOT_JITTER),
            rims: fractal(12, 3, RIM_BLOCKS),
        }
    }

    /// The land of the continent cell around `(x, z)`.
    fn mainland(&self, x: f64, z: f64) -> Coast {
        let (wx, wz) = self.warp.warp2(x, z);
        let cell = self
            .cells
            .sample2(wx / self.cell_blocks, wz / self.cell_blocks);
        let t = if cell.f2 > 0.0 {
            cell.f1 / cell.f2
        } else {
            0.0
        };
        // Blocks per unit of t, about: the distance between the cell's and the next point.
        let span = cell.f2 * self.cell_blocks;
        let pull = MARGIN_PULL * smoothstep(MARGIN.0, MARGIN.1, t);
        let kind = unit(cell.id);
        let distance = if !self.has_land(kind) {
            -FAR_BLOCKS
        } else if kind < self.continent_share {
            let size = self.continent_size + SIZE_SPREAD * (2.0 * unit(mix64(cell.id)) - 1.0);
            let outline = COAST_SHIFT.0 * self.coast_roughness * stretched(&self.outline, wx, wz);
            let detail = COAST_SHIFT.1 * self.coast_roughness * stretched(&self.coast, x, z);
            (smooth_min(size + outline, REACH, REACH_SOFTNESS) + detail - t - pull) * span
        } else {
            let rough = 0.1 * self.coast_roughness * stretched(&self.coast, x, z);
            let land = stretched(&self.islands, x, z) + rough;
            // Islands thin out towards the cell's border, where the sea is deep before the margin.
            (land + 0.1 - 2.6 * t * t - pull) * ISLAND_SPAN_BLOCKS
        };
        let edge = smoothstep(EDGE.0, EDGE.1, t);
        let distance = (distance - (FAR_BLOCKS + distance) * edge).clamp(-FAR_BLOCKS, FAR_BLOCKS);
        // Only the sea has a shelf.
        let shelf = if distance >= 0.0 {
            0.0
        } else if kind < self.continent_share {
            self.shelf_width * (1.0 + 0.5 * stretched(&self.shelf, x, z))
        } else {
            0.3 * self.shelf_width * (1.0 + 0.5 * stretched(&self.shelf, x, z))
        };
        Coast {
            distance,
            shelf,
            cell: [cell.cell.0, cell.cell.1],
        }
    }

    /// Whether a cell of `kind` (`unit` of its id) holds a continent or an archipelago.
    fn has_land(&self, kind: f64) -> bool {
        kind < self.continent_share + self.archipelago_share
    }

    /// Ground above sea level by the coast distance: the rise inland, shelf, slope, deep floor.
    fn profile(&self, coast: Coast) -> f64 {
        if coast.distance >= 0.0 {
            return LAND_RISE_BLOCKS * coast.distance / (coast.distance + LAND_HALF_BLOCKS);
        }
        let offshore = -coast.distance;
        let shelf = coast.shelf.max(1.0);
        if offshore <= shelf {
            // Deepening quickly off the beach, then gently across the shelf.
            let s = offshore / shelf;
            return -self.shelf_depth * (0.3 * smoothstep(0.0, 0.12, s) + 0.7 * s);
        }
        let slope = smoothstep(shelf, shelf + SLOPE_BLOCKS, offshore);
        -(self.shelf_depth + (self.deep_depth - self.shelf_depth) * slope)
    }

    /// How much of the deep ocean's features a column far `offshore` gets, `0..=1`.
    fn deep_weight(coast: Coast) -> f64 {
        let offshore = -coast.distance;
        smoothstep(
            coast.shelf + 0.5 * SLOPE_BLOCKS,
            coast.shelf + 2.0 * SLOPE_BLOCKS,
            offshore,
        )
    }

    /// The deep floor's relief and trenches at `(x, z)`, blocks (negative: deeper).
    fn floor_relief(&self, x: f64, z: f64) -> f64 {
        let relief = FLOOR_RELIEF_BLOCKS * stretched(&self.floor, x, z);
        let mask = smoothstep(0.0, 0.4, stretched(&self.trench_mask, x, z));
        if mask <= 0.0 || self.trench_depth <= 0.0 {
            return relief;
        }
        let line = self.trenches.sample2(x, z).abs();
        relief - self.trench_depth * mask * smoothstep(0.035, 0.0, line)
    }

    /// A seamount or volcanic island at `(x, z)` rising from the floor at `ground`, faded in by
    /// `deep` (see `deep_weight`).
    fn seamount(&self, x: f64, z: f64, ground: f64, deep: f64) -> Option<Rise> {
        let spot = self
            .seamounts
            .sample2(x / SEAMOUNT_CELL_BLOCKS, z / SEAMOUNT_CELL_BLOCKS);
        let h = mix64(spot.id);
        if unit(spot.id) >= self.seamount_chance {
            return None;
        }
        let radius = 0.12 + 0.12 * unit(h);
        if spot.f1 >= radius * (1.0 + RIM_SWING) {
            return None;
        }
        let (dx, dz) = (
            x / SEAMOUNT_CELL_BLOCKS - spot.point.0,
            z / SEAMOUNT_CELL_BLOCKS - spot.point.1,
        );
        // Under a quarter cell, so no seamount reaches over its cell's border.
        let reach = (radius * self.rim(h, x, z, dx, dz)).min(0.249);
        let f = 1.0 - spot.f1 / reach;
        if f <= 0.0 {
            return None;
        }
        let h = mix64(h);
        let peak = if unit(h) < self.volcanic_island_chance {
            8.0 + 37.0 * unit(mix64(h))
        } else {
            -self.deep_depth * (0.15 + 0.5 * unit(mix64(h)))
        };
        let rise = (peak + self.deep_depth) * deep;
        let ground = ground + rise * f * f;
        let steepness = 2.0 * rise * f / (reach * SEAMOUNT_CELL_BLOCKS);
        Some(Rise {
            ground,
            coast: if steepness > 0.0 {
                ground / steepness
            } else {
                -FAR_BLOCKS
            },
        })
    }

    /// A mushroom island near `(x, z)` rising from the floor at `ground`, and how much its
    /// continentalness applies, `0..=1`.
    fn mushroom_island(&self, x: f64, z: f64, ground: f64) -> Option<(Rise, f64)> {
        let spot = self
            .mushrooms
            .sample2(x / MUSHROOM_CELL_BLOCKS, z / MUSHROOM_CELL_BLOCKS);
        if unit(spot.id) >= self.mushroom_island_chance {
            return None;
        }
        let h = mix64(spot.id);
        let radius = MUSHROOM_CELL_BLOCKS * (0.05 + 0.04 * unit(h));
        if spot.f1 * MUSHROOM_CELL_BLOCKS >= 1.6 * radius * (1.0 + RIM_SWING) {
            return None;
        }
        let (dx, dz) = (
            x / MUSHROOM_CELL_BLOCKS - spot.point.0,
            z / MUSHROOM_CELL_BLOCKS - spot.point.1,
        );
        // Measured against a lobed, frayed rim instead of a circle.
        let distance = spot.f1 * MUSHROOM_CELL_BLOCKS / self.rim(h, x, z, dx, dz);
        if distance >= 1.6 * radius {
            return None;
        }
        // Only far out in the deep ocean: decided at the spot, so for the whole island at once.
        let (px, pz) = (
            spot.point.0 * MUSHROOM_CELL_BLOCKS,
            spot.point.1 * MUSHROOM_CELL_BLOCKS,
        );
        let centre = self.mainland(px, pz);
        if -centre.distance < centre.shelf + 2.0 * SLOPE_BLOCKS + 1.6 * radius {
            return None;
        }
        let peak = 5.0 + 12.0 * unit(mix64(h));
        let plateau = smoothstep(radius, 0.55 * radius, distance);
        let ground = ground + (peak - ground) * plateau;
        let rise = Rise {
            ground,
            coast: 0.75 * radius - distance,
        };
        Some((rise, smoothstep(1.6 * radius, 1.2 * radius, distance)))
    }

    /// How far the rim of the round feature drawn from `h` reaches towards `(dx, dz)` from its
    /// middle, at `(x, z)`, as a share of its radius: lobes around it and a frayed edge.
    fn rim(&self, h: u64, x: f64, z: f64, dx: f64, dz: f64) -> f64 {
        let lobes = Lobes::new(mix64(h ^ RIM_SALT), 1, 4).towards(dx, dz);
        1.0 + RIM_LOBES * lobes + RIM_FRAY * stretched(&self.rims, x, z)
    }
}

impl Continents for CellContinents {
    fn sample(&self, x: f64, z: f64) -> ContinentSample {
        let main = self.mainland(x, z);
        let mut ground = self.profile(main);
        let mut coast = main.distance;
        let mut mushroom = 0.0;
        if main.distance < 0.0 {
            let deep = Self::deep_weight(main);
            if deep > 0.0 {
                ground += deep * self.floor_relief(x, z);
                if let Some(rise) = self.seamount(x, z, ground, deep) {
                    ground = rise.ground;
                    coast = coast.max(rise.coast);
                }
            }
            if let Some((rise, weight)) = self.mushroom_island(x, z, ground) {
                ground = rise.ground;
                coast = coast.max(rise.coast);
                mushroom = weight;
            }
        }
        let continentalness = if ground > 0.0 {
            interpolate(&LAND_CONTINENTALNESS, coast.max(0.0))
        } else {
            interpolate(&self.ocean_continentalness, -ground)
        };
        let continentalness =
            continentalness + (MUSHROOM_CONTINENTALNESS - continentalness) * mushroom;
        ContinentSample {
            continentalness: crate::to_f32(continentalness),
            base_height: crate::to_f32(self.sea_level + ground),
            coast_distance: crate::to_f32(coast.clamp(-FAR_BLOCKS, FAR_BLOCKS)),
            cell: main.cell,
        }
    }

    fn land_bounds(&self, cell: [i32; 2]) -> Option<Bounds> {
        let [cx, cz] = cell;
        if !self.has_land(unit(self.cells.id(cx, cz))) {
            return None;
        }
        let (px, pz) = self.cells.point(cx, cz);
        let reach = LAND_REACH_CELLS * self.cell_blocks;
        let steps = (2.0 * reach / LAND_SCAN_BLOCKS).ceil();
        let mut found: Option<Bounds> = None;
        let mut j = 0.0;
        while j <= steps {
            let z = pz * self.cell_blocks - reach + j * LAND_SCAN_BLOCKS;
            let mut i = 0.0;
            while i <= steps {
                let x = px * self.cell_blocks - reach + i * LAND_SCAN_BLOCKS;
                let coast = self.mainland(x, z);
                // Near a coast: land narrower than a step between the scan's columns is found too.
                if coast.cell == cell && coast.distance > -LAND_SCAN_BLOCKS {
                    let b = found.get_or_insert(Bounds {
                        x0: x,
                        z0: z,
                        x1: x,
                        z1: z,
                    });
                    *b = Bounds {
                        x0: b.x0.min(x),
                        z0: b.z0.min(z),
                        x1: b.x1.max(x),
                        z1: b.z1.max(z),
                    };
                }
                i += 1.0;
            }
            j += 1.0;
        }
        let pad = LAND_SCAN_BLOCKS;
        found.map(|b| Bounds {
            x0: b.x0 - pad,
            z0: b.z0 - pad,
            x1: b.x1 + pad,
            z1: b.z1 + pad,
        })
    }
}

/// `fractal` at `(x, z)` stretched to about `-1..=1`: fractal sums rarely leave `-0.4..0.4`.
fn stretched(fractal: &Fractal, x: f64, z: f64) -> f64 {
    (fractal.sample2(x, z) * 2.5).clamp(-1.0, 1.0)
}

/// 0 at `edge0`, 1 at `edge1`, smooth between (either order).
fn smoothstep(edge0: f64, edge1: f64, v: f64) -> f64 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The smaller of `a` and `b`, rounded off where they are less than `softness` apart
/// (polynomial smooth minimum, Quilez).
fn smooth_min(a: f64, b: f64, softness: f64) -> f64 {
    let h = (softness - (a - b).abs()).max(0.0) / softness;
    a.min(b) - h * h * softness * 0.25
}

/// How far inland a column of land lies, in blocks, by its continentalness: the inverse of
/// [`LAND_CONTINENTALNESS`] (0 at the coast and at sea).
pub(crate) fn coast_blocks(continentalness: f64) -> f64 {
    interpolate(&LAND_CONTINENTALNESS.map(|(d, c)| (c, d)), continentalness)
}

/// `table` (rising first values) at `v`, linear between its points, flat beyond its ends.
pub(crate) fn interpolate(table: &[(f64, f64)], v: f64) -> f64 {
    let i = table
        .iter()
        .position(|(at, _)| *at > v)
        .unwrap_or(table.len().saturating_sub(1))
        .max(1);
    match (table.get(i - 1), table.get(i)) {
        (Some(&(x0, y0)), Some(&(x1, y1))) => {
            y0 + (y1 - y0) * ((v - x0) / (x1 - x0)).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: WorldSeed = WorldSeed::new(-4_172_144_997_902_289_642);

    fn continents() -> CellContinents {
        CellContinents::new(&ContinentsConfig::default(), SEED, 63)
    }

    #[test]
    fn defaults_are_valid_and_every_bad_value_is_reported() {
        let schema = crate::config::schema();
        assert_eq!(
            schema
                .resolve("default", None)
                .unwrap()
                .section::<ContinentsConfig>()
                .unwrap(),
            ContinentsConfig::default()
        );
        let file = "[continents]\ncell_size_blocks = 100\ncontinent_share = 0.9\n\
                    archipelago_share = 0.3\nshelf_depth_blocks = 30\n\
                    deep_ocean_depth_blocks = 32\n";
        let problems = schema
            .resolve("default", Some(("test.toml", file)))
            .unwrap_err()
            .0;
        assert_eq!(
            problems,
            [
                "continents.cell_size_blocks: 100 is below 2048",
                "continents.archipelago_share: is more than 1 - continents.continent_share",
                "continents.deep_ocean_depth_blocks: is less than continents.shelf_depth_blocks + 5",
            ]
        );
    }

    #[test]
    fn columns_are_deterministic_and_depend_on_the_seed() {
        let (a, b) = (continents(), continents());
        let other = CellContinents::new(&ContinentsConfig::default(), WorldSeed::new(7), 63);
        let mut differs = 0;
        for i in 0..2000 {
            let (x, z) = (f64::from(i * 97 - 90_000), f64::from(i * -61 + 30_000));
            assert_eq!(a.sample(x, z), b.sample(x, z));
            differs += usize::from(a.sample(x, z) != other.sample(x, z));
        }
        assert!(differs > 1900, "{differs}");
    }

    /// Every kind of sea and land the biome table tells apart occurs, in sensible amounts.
    #[test]
    fn every_ocean_kind_mushroom_islands_and_far_inland_occur() {
        let continents = continents();
        let mut counts = [0_u32; 6];
        let (mut land, mut trench, mut total) = (0_u32, 0_u32, 0_u32);
        for z in (-32_768..32_768).step_by(128) {
            for x in (-32_768..32_768).step_by(128) {
                let s = continents.sample(f64::from(x), f64::from(z));
                let c = s.continentalness;
                let kind = [-1.05, -0.455, -0.19, -0.11, 0.3]
                    .iter()
                    .position(|limit| c < *limit)
                    .unwrap_or(5);
                counts[kind] += 1;
                land += u32::from(s.base_height > 63.0);
                trench += u32::from(s.base_height < 63.0 - 46.0 - 12.0);
                total += 1;
            }
        }
        // Mushroom, deep ocean, ocean, coast, inland, far inland.
        assert!(counts.iter().all(|n| *n > 20), "{counts:?}");
        let land_share = f64::from(land) / f64::from(total);
        assert!((0.25..0.5).contains(&land_share), "land {land_share}");
        assert!(trench > 100, "trench {trench}");
    }

    /// No jumps where cells, islands or spots meet: a 32nd of a block apart, the base height
    /// differs by a fraction of a block everywhere.
    #[test]
    fn the_ground_is_continuous() {
        let continents = continents();
        for line in 0..6 {
            let z = f64::from(line * 5111 - 15_000);
            for x in -40_000..40_000 {
                let x = f64::from(x);
                let a = continents.sample(x, z).base_height;
                let b = continents.sample(x + 1.0 / 32.0, z).base_height;
                assert!((a - b).abs() < 0.5, "{x} {z}: {a} -> {b}");
            }
        }
    }

    /// The land of each cell lies in its bounds; open ocean cells have none.
    #[test]
    fn land_lies_in_its_cells_bounds() {
        let continents = continents();
        let mut cells: Vec<([i32; 2], Option<Bounds>)> = Vec::new();
        let (mut land, mut outside) = (0, 0);
        for z in (-24_576..24_576).step_by(200) {
            for x in (-24_576..24_576).step_by(200) {
                let (x, z) = (f64::from(x), f64::from(z));
                let coast = continents.mainland(x, z);
                if coast.distance <= 0.0 {
                    continue;
                }
                let bounds = if let Some((_, b)) = cells.iter().find(|(c, _)| *c == coast.cell) {
                    *b
                } else {
                    let b = continents.land_bounds(coast.cell);
                    cells.push((coast.cell, b));
                    b
                };
                land += 1;
                outside += usize::from(!bounds.is_some_and(|b| b.contains(x, z)));
            }
        }
        assert!(land > 10_000, "{land}");
        assert_eq!(outside, 0);
        let ocean = (-20..20)
            .flat_map(|cz| (-20..20).map(move |cx| [cx, cz]))
            .find(|&[cx, cz]| !continents.has_land(unit(continents.cells.id(cx, cz))))
            .unwrap();
        assert_eq!(continents.land_bounds(ocean), None);
    }

    #[test]
    fn interpolate_is_linear_and_flat_beyond_the_ends() {
        let table = [(0.0, 1.0), (10.0, 3.0), (20.0, -1.0)];
        assert_eq!(interpolate(&table, 5.0), 2.0);
        assert_eq!(interpolate(&table, 15.0), 1.0);
        assert!((coast_blocks(-0.15) - 24.0).abs() < 1e-9);
        assert_eq!(coast_blocks(-0.5), 0.0);
        assert_eq!(interpolate(&table, -4.0), 1.0);
        assert_eq!(interpolate(&table, 40.0), -1.0);
    }
}
