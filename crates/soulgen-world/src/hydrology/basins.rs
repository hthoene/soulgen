//! Lakes in closed basins at their own level, beside the drainage's rivers and lakes: ponds in
//! every biome (more in wet land, bog pockets in swamps), tarns held by moraines below
//! headwalls in high land, kettle lakes crowding lake districts, and crater lakes in ring walls,
//! some with an island (dry craters in deserts).
//!
//! Each kind has a lattice of cells with at most one basin each, placed and sized by hashes;
//! how likely a cell holds one varies by region, so basins cluster in places and leave long
//! stretches without. A basin's level comes from the ground around it, sampled once and kept
//! in a bounded cache; it carves its bowl below that level, holds its water with a low dam
//! where the land falls away, and keeps clear of rivers, lakes and structure sites. Basins
//! never feed rivers: their water stays at its level.

use soulgen_config::{Problems, Section};
use soulgen_core::cache::Cache;
use soulgen_core::role::{ColumnContext, Land, WaterSample};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::{at2, mix64, unit};
use soulgen_noise::outline::Lobes;
use soulgen_noise::{Fractal, FractalParams};

use super::plan::Plan;
use super::smoothstep;

/// Ground samples around a basin for its level.
const RING_SAMPLES: usize = 16;
/// The weight of a structure site's blend below which its edge does not count.
const SITE_EDGE: f32 = 0.1;
/// How far from a basin rivers and lakes of the drainage stay, beyond its reach, blocks.
const WATER_CLEARANCE: f64 = 64.0;
/// Where a crater's water ends, as a share of its rim's radius.
const CRATER_WATER: f64 = 0.7;
/// How far a lake's shore bulges and dents in lobes, as a share of its radius.
const LAKE_LOBES: f64 = 0.25;
/// How far a crater's rim does: craters stay rounder.
const CRATER_LOBES: f64 = 0.15;
/// How far an island's shore does.
const ISLAND_LOBES: f64 = 0.35;
/// Width of the flat shore around a basin's water, blocks.
const SHORE_BLOCKS: f64 = 3.0;
/// Lowest a basin's water lies above the sea, blocks.
const ABOVE_SEA: f32 = 2.0;

soulgen_config::options! {
    /// Lakes in closed basins at their own level, beside the drainage's lakes (`[rivers]`):
    /// ponds, mountain tarns, kettle lakes in lake districts and crater lakes. Each spacing is
    /// the mean distance between basins of the kind where they are most common; regions vary.
    pub struct LakesConfig {
        /// Whether basins are generated.
        pub enabled: bool = true;
        /// Mean distance between ponds in wet land, blocks; dry land has fewer, swamps more.
        pub pond_spacing_blocks: u32 = 96, 48..=2048;
        /// Mean distance between tarns in high land, blocks.
        pub tarn_spacing_blocks: u32 = 384, 128..=4096;
        /// Mean distance between kettle lakes inside lake districts, blocks.
        pub district_spacing_blocks: u32 = 176, 128..=2048;
        /// Share of cool and temperate land that lies in lake districts, `0..=1`.
        pub districts: f64 = 0.25, 0.0..=1.0;
        /// Mean distance between crater lakes, blocks.
        pub crater_spacing_blocks: u32 = 1280, 1024..=16384;
        /// Basins whose ground samples are kept in memory, about 200 bytes each.
        pub cached_basins: u32 = 1024, 64..=16384;
    }
}

impl Section for LakesConfig {
    const NAME: &'static str = "lakes";

    fn rules(&self, _: &mut Problems) {}
}

/// The kinds of basins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Pond,
    Tarn,
    Kettle,
    Crater,
}

const KINDS: [Kind; 4] = [Kind::Pond, Kind::Tarn, Kind::Kettle, Kind::Crater];

/// How a kind of basin is shaped.
#[derive(Debug, Clone, Copy)]
struct Shape {
    /// Cell size, blocks.
    spacing: f64,
    /// Radius of the water, blocks.
    radius: [f64; 2],
    /// Depth of the middle below the water, blocks.
    depth: [f64; 2],
    /// How far the shore may be raised to hold the water, blocks; and the dam's outer slope.
    dam: f64,
    dam_slope: f64,
    /// How far the land around may rise above the water, blocks; and the slope cut into it.
    wall: f64,
    wall_slope: f64,
    /// How long a basin gets at most, as a share of its width.
    stretch: f64,
}

/// One basin, from its cell's hashes and the ground around it.
#[derive(Debug, Clone, Copy)]
struct Basin {
    kind: Kind,
    center: [f64; 2],
    /// Radius of the water (a crater's rim), blocks, before stretching.
    radius: f64,
    /// Stretch along `axis`, `>= 1`.
    stretch: f64,
    axis: [f64; 2],
    /// Bulges and dents of the shore (a crater's rim) around the middle.
    lobes: Lobes,
    level: f32,
    depth: f64,
    /// Whether it holds water (dry craters do not).
    wet: bool,
    /// An island: its middle, radius and height above the water.
    island: Option<([f64; 2], f64, f64)>,
    /// A crater's rim crest by direction.
    crest: [f32; RING_SAMPLES],
    /// How far the basin shapes the land from its middle, blocks.
    reach: f64,
}

/// Every basin of a world.
#[derive(Debug)]
pub(super) struct Basins {
    enabled: bool,
    seed: u64,
    sea_level: f32,
    shapes: [Shape; 4],
    districts: f64,
    /// Where lake districts lie, and how ponds and tarns thin out and crowd by region.
    district: Fractal,
    density: Fractal,
    /// Moves the shores.
    shore: Fractal,
    cache: Cache<(u8, i32, i32), Option<Basin>>,
}

impl Basins {
    pub(super) fn new(config: &LakesConfig, seed: WorldSeed, sea_level: i32) -> Self {
        let noise = |name: &str, frequency: f64, octaves: u8| {
            Fractal::new(
                seed.derive(name),
                FractalParams {
                    octaves,
                    frequency,
                    ..FractalParams::default()
                },
            )
        };
        let spacing = |v: u32| f64::from(v);
        let pond = spacing(config.pond_spacing_blocks);
        let tarn = spacing(config.tarn_spacing_blocks);
        let kettle = spacing(config.district_spacing_blocks);
        let crater = spacing(config.crater_spacing_blocks);
        Self {
            enabled: config.enabled,
            seed: seed.derive("lakes.basins"),
            sea_level: crate::as_f32(sea_level),
            shapes: [
                Shape {
                    spacing: pond,
                    radius: [5.0, 13.0f64.min(0.15 * pond)],
                    depth: [1.5, 3.5],
                    dam: 3.0,
                    dam_slope: 0.5,
                    wall: 9.0,
                    wall_slope: 1.2,
                    stretch: 1.6,
                },
                Shape {
                    spacing: tarn,
                    radius: [10.0, 26.0f64.min(0.1 * tarn)],
                    depth: [4.0, 10.0],
                    dam: 8.0,
                    dam_slope: 0.6,
                    wall: 28.0,
                    wall_slope: 2.5,
                    stretch: 1.5,
                },
                Shape {
                    spacing: kettle,
                    radius: [14.0, 44.0f64.min(0.18 * kettle)],
                    depth: [3.0, 8.0],
                    dam: 3.0,
                    dam_slope: 0.4,
                    wall: 10.0,
                    wall_slope: 1.0,
                    stretch: 2.2,
                },
                Shape {
                    spacing: crater,
                    radius: [40.0, 110.0],
                    depth: [8.0, 20.0],
                    dam: 0.0,
                    dam_slope: 0.0,
                    wall: 40.0,
                    wall_slope: 0.0,
                    stretch: 1.0,
                },
            ],
            districts: config.districts,
            district: noise("lakes.districts", 1.0 / 2400.0, 2),
            density: noise("lakes.density", 1.0 / 1400.0, 2),
            shore: noise("lakes.shore", 1.0 / 24.0, 2),
            cache: Cache::new(usize::try_from(config.cached_basins).unwrap_or(1024)),
        }
    }

    /// Shapes `out` (the drainage's sample of the column at `at` with `ground`) by the basins
    /// around it.
    pub(super) fn shape(
        &self,
        at: &ColumnContext,
        ground: f32,
        plan: &Plan,
        land: &dyn Land,
        out: &mut WaterSample,
    ) {
        if !self.enabled {
            return;
        }
        let (x, z) = (at.x, at.z);
        let mut height = f64::from(ground - out.carve);
        let mut shaped = false;
        for (k, kind) in KINDS.iter().enumerate() {
            let shape = &self.shapes[k];
            let (ci, cj) = (cell(x, shape.spacing), cell(z, shape.spacing));
            for gj in cj - 1..=cj + 1 {
                for gi in ci - 1..=ci + 1 {
                    let (center, reach) = self.candidate(*kind, shape, gi, gj);
                    let (dx, dz) = (x - center[0], z - center[1]);
                    if dx * dx + dz * dz >= reach * reach {
                        continue;
                    }
                    let key = (u8::try_from(k).unwrap_or(0), gi, gj);
                    let basin = self.cache.get_or_compute(key, || {
                        self.compute(*kind, (gi, gj), at.continent.cell, plan, land)
                    });
                    let Some(basin) = &*basin else {
                        continue;
                    };
                    let (h, level) = self.apply(basin, x, z, height);
                    (height, shaped) = (h, true);
                    if let Some(level) = level
                        && out.river <= 0.0
                    {
                        out.level = level;
                    }
                }
            }
        }
        if shaped {
            out.carve = ground - crate::to_f32(height);
        }
    }

    /// The middle of the basin a cell of `kind` may hold and the farthest it may reach: from
    /// the cell's hash alone, cheaply.
    fn candidate(&self, kind: Kind, shape: &Shape, gi: i32, gj: i32) -> ([f64; 2], f64) {
        let h = at2(self.seed ^ salt(kind), gi, gj);
        let center = [
            (f64::from(gi) + 0.1 + 0.8 * unit(h)) * shape.spacing,
            (f64::from(gj) + 0.1 + 0.8 * unit(mix64(h))) * shape.spacing,
        ];
        (center, reach(kind, shape, shape.radius[1]))
    }

    /// The basin of cell `(gi, gj)` of `kind`, if it holds one: on the land of continent
    /// `cell`, away from rivers, lakes and structure sites, on ground that can hold it.
    fn compute(
        &self,
        kind: Kind,
        (gi, gj): (i32, i32),
        cell: [i32; 2],
        plan: &Plan,
        land: &dyn Land,
    ) -> Option<Basin> {
        let shape = &self.shapes[kind as usize];
        let h = at2(self.seed ^ salt(kind), gi, gj);
        let roll = |n: u64| unit(mix64(h ^ n.wrapping_mul(0x9e37_79b9_7f4a_7c15)));
        let (center, _) = self.candidate(kind, shape, gi, gj);
        let (at, middle) = land.column(center[0], center[1]);
        if at.continent.cell != cell || roll(1) >= self.chance(kind, &at, middle) {
            return None;
        }
        let lerp = |[a, b]: [f64; 2], t: f64| a + (b - a) * t;
        let radius = lerp(shape.radius, roll(2));
        let reach = reach(kind, shape, radius);
        if plan.water_near(center, reach + WATER_CLEARANCE) {
            return None;
        }
        let angle = roll(3) * std::f64::consts::TAU;
        let mut basin = Basin {
            kind,
            center,
            radius,
            stretch: 1.0 + (shape.stretch - 1.0) * roll(4),
            axis: [angle.cos(), angle.sin()],
            lobes: Lobes::new(mix64(h ^ 0x6c6f_6265), 1, 3),
            level: 0.0,
            depth: lerp(shape.depth, roll(5)),
            wet: true,
            island: None,
            crest: [0.0; RING_SAMPLES],
            reach,
        };
        // No structure may start where it carves or dams: in its water and on its shore.
        let site = (0..17).any(|k| {
            let [dx, dz] = match k {
                0 => [0.0; 2],
                k => basin.offset(direction(k % 8, 8), radius * if k > 8 { 0.5 } else { 1.2 }),
            };
            land.site(center[0] + dx, center[1] + dz) > SITE_EDGE
        });
        if site {
            return None;
        }
        // The ground around: where the shore (a crater's rim) will lie.
        let mut ring = [0.0_f32; RING_SAMPLES];
        let out = if kind == Kind::Crater { 1.0 } else { 1.15 };
        for (k, g) in ring.iter_mut().enumerate() {
            let [dx, dz] = basin.offset(direction(k, RING_SAMPLES), radius * out);
            *g = land.column(center[0] + dx, center[1] + dz).1;
        }
        let (low, high) = ring
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), &g| {
                (l.min(g), h.max(g))
            });
        let wall = crate::to_f32(shape.wall);
        if kind == Kind::Crater {
            let rim = crate::to_f32(8.0 + 12.0 * roll(6));
            if low < self.sea_level + 6.0 || high - low > wall {
                return None;
            }
            for (c, g) in basin.crest.iter_mut().zip(ring) {
                *c = g + rim;
            }
            basin.level = basin.crest.iter().copied().fold(f32::INFINITY, f32::min) - 2.0;
            // Deserts have dry craters.
            basin.wet = !(at.climate.humidity < -0.35 && at.climate.temperature > 0.35);
        } else {
            let dam = crate::to_f32(shape.dam);
            basin.level = (middle - 1.0).min(low + dam - 1.0);
            if high - basin.level > wall {
                return None;
            }
        }
        if basin.level < self.sea_level + ABOVE_SEA {
            return None;
        }
        let island = match kind {
            Kind::Crater => roll(7) < 0.4,
            Kind::Kettle => radius > 28.0 && roll(7) < 0.4,
            Kind::Pond | Kind::Tarn => false,
        };
        if island {
            let water = if kind == Kind::Crater {
                CRATER_WATER
            } else {
                1.0
            } * radius;
            let (a, off) = (roll(8) * std::f64::consts::TAU, 0.3 * water * roll(9));
            basin.island = Some((
                [center[0] + a.cos() * off, center[1] + a.sin() * off],
                water * (0.15 + 0.1 * roll(10)),
                3.0 + 6.0 * roll(11),
            ));
        }
        Some(basin)
    }

    /// How likely a cell of `kind` holds a basin whose middle is the column `at` with `ground`.
    fn chance(&self, kind: Kind, at: &ColumnContext, ground: f32) -> f64 {
        let c = &at.climate;
        let wet = f64::from(f32::midpoint(c.humidity.clamp(-1.0, 1.0), 1.0));
        let region = (1.0 + 1.4 * self.density.sample2(at.x, at.z)).clamp(0.3, 1.8);
        let above = f64::from(ground - self.sea_level);
        match kind {
            Kind::Pond => {
                // Bog pockets crowd warm, wet lowlands.
                let swamp = if c.humidity > 0.3 && c.temperature > -0.2 && above < 12.0 {
                    2.0
                } else {
                    1.0
                };
                (0.3 + 0.6 * wet) * swamp * region
            }
            Kind::Tarn => 0.7 * smoothstep(30.0, 60.0, above) * region,
            Kind::Kettle => {
                let cool = smoothstep(0.6, 0.2, f64::from(c.temperature));
                let edge = 0.35 - self.districts;
                let district = smoothstep(edge, edge + 0.12, self.district.sample2(at.x, at.z));
                0.85 * district * cool * smoothstep(0.1, 0.35, wet)
            }
            Kind::Crater => 0.7,
        }
    }

    /// The ground at `(x, z)` with `height` shaped by `basin`, and its water level there if
    /// the column lies in its water.
    fn apply(&self, basin: &Basin, x: f64, z: f64, height: f64) -> (f64, Option<f32>) {
        let (dx, dz) = (x - basin.center[0], z - basin.center[1]);
        if dx * dx + dz * dz >= basin.reach * basin.reach {
            return (height, None);
        }
        let level = f64::from(basin.level);
        let shape = &self.shapes[basin.kind as usize];
        let island = |floor: f64| match basin.island {
            Some(([ix, iz], r, top)) => {
                // Lobed like the shore, though not along with it.
                let r = r * (1.0 + ISLAND_LOBES * basin.lobes.towards(x - ix, z - iz));
                let d2 = ((x - ix) * (x - ix) + (z - iz) * (z - iz)) / (r * r);
                floor.max(level - 1.5 + (top + 1.5) * (1.0 - d2))
            }
            None => floor,
        };
        if basin.kind == Kind::Crater {
            let d = (dx * dx + dz * dz).sqrt();
            let q = d / basin.rim(dx, dz) * (1.0 + 0.05 * self.shore.sample2(x, z));
            let crest = f64::from(basin.crest_at(dx, dz));
            if q < CRATER_WATER {
                let s = q / CRATER_WATER;
                if !basin.wet {
                    return (level - 1.0 - 2.0 * (1.0 - s * s), None);
                }
                let floor = island(level - 1.0 - basin.depth * (1.0 - s * s));
                return (floor, (floor < level).then_some(basin.level));
            }
            if q <= 1.0 {
                return (
                    level + 1.0 + (crest - level - 1.0) * smoothstep(CRATER_WATER, 1.0, q),
                    None,
                );
            }
            let flank = crest
                + (height - crest)
                    * smoothstep(0.0, rim_flank(shape.wall), (q - 1.0) * basin.radius);
            return (height.max(flank), None);
        }
        // Distance across the basin, stretched along its axis; the shore wanders.
        let along = (dx * basin.axis[0] + dz * basin.axis[1]) / basin.stretch;
        let across = -dx * basin.axis[1] + dz * basin.axis[0];
        let d = (along * along + across * across).sqrt();
        let q = d / basin.rim(along, across) * (1.0 + 0.15 * self.shore.sample2(x, z));
        if q < 1.0 {
            let floor = level - 1.0 - (basin.depth - 1.0) * (1.0 - q * q);
            let floor = island(height.min(floor));
            return (floor, (floor < level).then_some(basin.level));
        }
        // Beyond the shore: a flat strip at the water's height, then a dam where the land lies
        // low and a bank cut where it rises.
        let beyond = ((q - 1.0) * basin.radius - SHORE_BLOCKS).max(0.0);
        let shore = super::shore(basin.level);
        let low = shore - shape.dam_slope * beyond;
        let high = shore + shape.wall_slope * beyond;
        (height.clamp(low, high), None)
    }
}

impl Basin {
    /// The radius of the shore (a crater's rim) towards `(along, across)` (crosswise to the
    /// axis, before stretching), blocks: lobed.
    fn rim(&self, along: f64, across: f64) -> f64 {
        let lobes = if self.kind == Kind::Crater {
            CRATER_LOBES
        } else {
            LAKE_LOBES
        };
        self.radius * (1.0 + lobes * self.lobes.towards(along, across))
    }

    /// `direction` scaled to `distance` (a share of the radius) along the basin's stretched,
    /// lobed shape.
    fn offset(&self, [dx, dz]: [f64; 2], distance: f64) -> [f64; 2] {
        let [ax, az] = self.axis;
        let along = dx * ax + dz * az;
        let across = -dx * az + dz * ax;
        let distance = distance * self.rim(along, across) / self.radius;
        let along = along * self.stretch;
        [
            (along * ax - across * az) * distance,
            (along * az + across * ax) * distance,
        ]
    }

    /// A crater's rim crest towards `(dx, dz)`: between the samples around it.
    fn crest_at(&self, dx: f64, dz: f64) -> f32 {
        let turns = dz.atan2(dx).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU;
        #[expect(clippy::cast_precision_loss, reason = "a small constant")]
        let k = turns * RING_SAMPLES as f64;
        let s = k.fract();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "k lies in 0..RING_SAMPLES"
        )]
        let i = (k.floor() as usize) % RING_SAMPLES;
        let (a, b) = (self.crest[i], self.crest[(i + 1) % RING_SAMPLES]);
        a + (b - a) * crate::to_f32(s)
    }
}

/// How far a basin of `kind` with `radius` shapes the land, blocks.
fn reach(kind: Kind, shape: &Shape, radius: f64) -> f64 {
    if kind == Kind::Crater {
        return (radius + rim_flank(shape.wall)) * (1.0 + CRATER_LOBES) * 1.05;
    }
    // The shore band lies outside the lobed, stretched shore that the shore noise moves.
    let band = (shape.dam / shape.dam_slope).max(shape.wall / shape.wall_slope);
    (radius + band + SHORE_BLOCKS) * (1.0 + LAKE_LOBES) * shape.stretch * 1.1 + 2.0
}

/// Width of a crater's outer flank with `wall` (its highest rim), blocks.
fn rim_flank(wall: f64) -> f64 {
    1.5 * wall + 16.0
}

/// The cell of a lattice of `spacing` holding coordinate `v`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "cells of block coordinates stay far inside i32"
)]
fn cell(v: f64, spacing: f64) -> i32 {
    (v / spacing).floor() as i32
}

/// Direction `k` of `n` around a circle, as a unit vector.
fn direction(k: usize, n: usize) -> [f64; 2] {
    let k = u32::try_from(k).unwrap_or(0);
    let n = u32::try_from(n).unwrap_or(1).max(1);
    let a = f64::from(k) / f64::from(n) * std::f64::consts::TAU;
    [a.cos(), a.sin()]
}

fn salt(kind: Kind) -> u64 {
    match kind {
        Kind::Pond => 0x706f_6e64,
        Kind::Tarn => 0x7461_726e,
        Kind::Kettle => 0x6b65_7474_6c65,
        Kind::Crater => 0x6372_6174_6572,
    }
}
