//! Ravines with rugged walls (`docs/design/caves.md`, "No plane walls").
//!
//! Vanilla's canyon carver cuts long rifts whose walls stand upright and run straight for dozens
//! of blocks, and a carver knows no relief. So SoulGen switches it off
//! ([`super::ground::Ground::carver_rules`]) and carves the ravines itself, through the wrapped
//! cave functions like its caverns ([`super::density`]). They are Vanilla's own: drawn from the
//! same random numbers, so each lies where Vanilla puts it, as long, wide and deep. Only the
//! walls differ: they lean, bulge and step back into ledges in forms of a dozen blocks and more,
//! with gullies running down them.

use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use soulgen_core::cache::Cache;
use soulgen_core::cave::CavernShape;
use soulgen_core::seed::WorldSeed;
use soulgen_noise::gradient3;
use soulgen_noise::hash::mix64;

use crate::sites::JavaRandom;

/// `minecraft:canyon`: its place in every Overworld biome's list of carvers, which its random
/// numbers depend on.
const CARVER_INDEX: i64 = 2;
/// `minecraft:canyon`: the chance that one starts in a chunk.
const PROBABILITY: f32 = 0.01;
/// `minecraft:canyon`: the lowest height of its axis, and how many heights there are.
const AXIS_Y: (i32, i32) = (10, 58);
/// `minecraft:canyon`: `y_scale`, how much taller than wide it is.
const TALL: f64 = 3.0;
/// `minecraft:canyon`: `width_smoothness`.
const WIDTH_SMOOTHNESS: i32 = 3;
/// `WorldCarver`: the most steps of about a block a carver takes.
const STEPS: f32 = 112.0;
/// Heights the Overworld generates: the canyon draws a width for each.
const HEIGHTS: i32 = 384;
/// Chunks from its start a ravine may reach, walls included.
const REACH: i32 = 8;

/// How much narrower than its radius Vanilla cuts a ravine on average over its heights.
const NARROW: f64 = 0.82;
/// The least half width, in blocks: a narrower rift would fall between the host's cells.
const LEAST: f64 = 1.8;
/// Steps between two points of the axis kept.
const STRIDE: i32 = 4;
/// How far the walls lean and wander sideways, at most, and in forms how wide and how high.
const LEAN: (f64, f64, f64) = (4.0, 16.0, 13.0);
/// How far bulges and gullies stand out of the walls or cut into them, as a share of the half
/// width and in blocks at most, and how wide and how high they are.
const GULLIES: (f64, f64, f64, f64) = (0.7, 3.5, 11.0, 26.0);
/// How uneven the floor and the ceiling are, in blocks.
const UNEVEN: f64 = 2.5;
/// How deep its air is per block from its walls, as a share of a cavern's: about as shallow as
/// the caves and the rock beside it, or the host's interpolation would snap the walls to the
/// corners of its cells: flat planes.
const SHALLOW: f64 = 0.4;
/// Blocks around a ravine's walls where its shape has values: beyond, nothing is carved.
const MARGIN: f64 = 8.0;
/// Ravines kept: the starts around a few hundred chunks.
const CACHED: usize = 128;

/// The ravines of a world.
#[derive(Debug)]
pub(crate) struct Ravines {
    seed: i64,
    relief: Relief,
    cache: Cache<(i32, i32), Ravine>,
}

impl Ravines {
    /// The ravines of the world of `seed`, their relief at `strength` (`0..=1`).
    pub(crate) fn new(strength: f64, seed: WorldSeed) -> Self {
        let relief = mix64(seed.derive("caves.ravines"));
        Self {
            seed: seed.value().wrapping_add(CARVER_INDEX),
            relief: Relief {
                strength,
                seeds: [relief, mix64(relief ^ 1), mix64(relief ^ 2)],
            },
            cache: Cache::new(CACHED),
        }
    }

    /// Adds the shapes of the ravines reaching into the columns `area` to `out`.
    pub(crate) fn shapes_in(
        &self,
        [x0, z0, x1, z1]: [i32; 4],
        out: &mut Vec<Arc<dyn CavernShape>>,
    ) {
        for cz in (z0 >> 4) - REACH..=(z1 >> 4) + REACH {
            for cx in (x0 >> 4) - REACH..=(x1 >> 4) + REACH {
                let mut random = JavaRandom::large_feature_of_chunk(self.seed, cx, cz);
                if random.next_float() > PROBABILITY {
                    continue;
                }
                let ravine = self
                    .cache
                    .get_or_compute((cx, cz), || Ravine::draw(random, [cx, cz], self.relief));
                let [bx0, _, bz0, bx1, _, bz1] = ravine.bounds;
                if bx0 <= x1 && bx1 >= x0 && bz0 <= z1 && bz1 >= z0 {
                    out.push(ravine);
                }
            }
        }
    }
}

/// The relief of the walls.
#[derive(Debug, Clone, Copy)]
struct Relief {
    strength: f64,
    seeds: [u64; 3],
}

impl Relief {
    /// How far the walls stand off at a point, along X and Z, and how far bulges (negative) or
    /// gullies reach there, as a share of their most.
    #[inline]
    fn at(&self, x: f64, y: f64, z: f64) -> [f64; 3] {
        let noise = |seed, wide: f64, high: f64| {
            self.strength * (2.0 * gradient3(seed, x / wide, y / high, z / wide)).clamp(-1.0, 1.0)
        };
        let (lean, wide, high) = LEAN;
        let (_, _, narrow, tall) = GULLIES;
        [
            lean * noise(self.seeds[0], wide, high),
            lean * noise(self.seeds[1], wide, high),
            noise(self.seeds[2], narrow, tall),
        ]
    }
}

/// A point of a ravine's axis.
#[derive(Debug, Clone, Copy)]
struct Point {
    at: [f64; 3],
    half_width: f64,
    half_height: f64,
}

/// One ravine.
#[derive(Debug)]
struct Ravine {
    axis: Vec<Point>,
    bounds: [i32; 6],
    relief: Relief,
}

impl Ravine {
    /// The ravine that starts in `chunk`, drawn from `random` as `CanyonWorldCarver` draws it.
    fn draw(mut random: JavaRandom, [cx, cz]: [i32; 2], relief: Relief) -> Self {
        let between =
            |random: &mut JavaRandom, low: f32, high: f32| low + random.next_float() * (high - low);
        let mut x = f64::from(cx * 16 + random.next_bounded(16));
        let mut y = f64::from(AXIS_Y.0 + random.next_bounded(AXIS_Y.1));
        let mut z = f64::from(cz * 16 + random.next_bounded(16));
        let mut heading = f64::from(random.next_float()) * TAU;
        let mut pitch = f64::from(between(&mut random, -0.125, 0.125));
        // Between 0 and 6, a trapezoid with a plateau of 2.
        let thickness = f64::from(random.next_float() * 4.0 + random.next_float() * 2.0);
        let distance = STEPS * between(&mut random, 0.75, 1.0);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Java's (int) cast below 113"
        )]
        let steps = distance as i32;

        let mut random = JavaRandom::new(random.next_long());
        // The widths of the heights, which the relief stands in for.
        for y in 0..HEIGHTS {
            if y == 0 || random.next_bounded(WIDTH_SMOOTHNESS) == 0 {
                random.next_float();
                random.next_float();
            }
        }
        let mut axis = Vec::new();
        let (mut turn, mut tilt) = (0.0, 0.0);
        for step in 0..steps {
            let radius = 1.5 + (f64::from(step) * PI / f64::from(steps)).sin() * thickness;
            // The factors on both radii of this step: the widest steps make the walls.
            random.next_float();
            random.next_float();
            x += heading.cos() * pitch.cos();
            y += pitch.sin();
            z += heading.sin() * pitch.cos();
            pitch = pitch * 0.7 + tilt * 0.05;
            heading += turn * 0.05;
            let mut swerve = |most: f64| {
                let way = random.next_float() - random.next_float();
                f64::from(way * random.next_float()) * most
            };
            tilt = tilt * 0.8 + swerve(2.0);
            turn = turn * 0.5 + swerve(4.0);
            random.next_bounded(4);
            if step % STRIDE == 0 || step == steps - 1 {
                axis.push(Point {
                    at: [x, y, z],
                    half_width: (radius * NARROW).max(LEAST),
                    half_height: radius * TALL,
                });
            }
        }
        let bounds = bounds(&axis);
        Self {
            axis,
            bounds,
            relief,
        }
    }
}

/// The box around the ravine along `axis`, its relief and its margin.
fn bounds(axis: &[Point]) -> [i32; 6] {
    let around = LEAN.0 + GULLIES.1 + MARGIN;
    let mut out = [i32::MAX, i32::MAX, i32::MAX, i32::MIN, i32::MIN, i32::MIN];
    for p in axis {
        let reach = [p.half_width, p.half_height, p.half_width].map(|r| r + around);
        for k in 0..3 {
            #[expect(clippy::cast_possible_truncation, reason = "block coordinates")]
            let (low, high) = (
                (p.at[k] - reach[k]).floor() as i32,
                (p.at[k] + reach[k]).ceil() as i32,
            );
            out[k] = out[k].min(low);
            out[k + 3] = out[k + 3].max(high);
        }
    }
    out
}

impl CavernShape for Ravine {
    fn bounds(&self) -> [i32; 6] {
        self.bounds
    }

    fn carve(&self, x: f64, y: f64, z: f64) -> f32 {
        let near = LEAN.0 + GULLIES.1 + MARGIN;
        let mut relief = None;
        let mut out = f64::INFINITY;
        for pair in self.axis.windows(2) {
            let &[a, b] = pair else { continue };
            let reach = a.half_width.max(b.half_width) + near;
            let away = |k: usize, v: f64| (v - a.at[k].max(b.at[k])).max(a.at[k].min(b.at[k]) - v);
            if away(0, x) > reach || away(2, z) > reach {
                continue;
            }
            let [lean_x, lean_z, gully] = *relief.get_or_insert_with(|| self.relief.at(x, y, z));
            let (px, pz) = (x + lean_x - a.at[0], z + lean_z - a.at[2]);
            let (dx, dz) = (b.at[0] - a.at[0], b.at[2] - a.at[2]);
            let t = ((px * dx + pz * dz) / (dx * dx + dz * dz).max(0.01)).clamp(0.0, 1.0);
            let mix = |a: f64, b: f64| a + (b - a) * t;
            let half_height = mix(a.half_height, b.half_height);
            let up = (y - mix(a.at[1], b.at[1])).abs();
            let above = up - half_height + UNEVEN * gully;
            if above > MARGIN {
                continue;
            }
            // Vanilla's section: a little narrower towards the floor and the ceiling.
            let level = (up / half_height).min(1.0);
            let half_width = mix(a.half_width, b.half_width) * (1.0 - level * level / 6.0).sqrt();
            let most = (GULLIES.0 * half_width).min(GULLIES.1);
            let wall = (px - t * dx).hypot(pz - t * dz) - (half_width + most * gully).max(LEAST);
            out = out.min(wall.max(above));
        }
        crate::to_f32(out * SHALLOW)
    }

    fn dry(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(seed: i64, strength: f64, area: [i32; 4]) -> Vec<Arc<dyn CavernShape>> {
        let mut out = Vec::new();
        Ravines::new(strength, WorldSeed::new(seed)).shapes_in(area, &mut out);
        out
    }

    /// About one ravine per 100 chunks, of Vanilla's size, whichever area asks.
    #[test]
    fn ravines_are_as_many_and_as_big_as_vanillas() {
        let area = [0, 0, 1599, 1599];
        let all = drawn(5, 1.0, area);
        assert!((80..180).contains(&all.len()), "{}", all.len());
        for shape in &all {
            let [x0, y0, z0, x1, y1, z1] = shape.bounds();
            assert!(y0 > -64 && y1 < 140, "{y0}..{y1}");
            assert!(f64::from(x1 - x0).hypot(f64::from(z1 - z0)) < 220.0);
        }
        let boxes = |shapes: &[Arc<dyn CavernShape>]| -> Vec<_> {
            let mut boxes: Vec<_> = shapes.iter().map(|s| s.bounds()).collect();
            boxes.sort_unstable();
            boxes
        };
        for shape in &all {
            let b = shape.bounds();
            let one = drawn(5, 1.0, [b[0], b[2], b[0], b[2]]);
            assert!(boxes(&one).contains(&b));
        }
    }

    /// The relief moves the walls by blocks and keeps about as much air as the smooth ravine.
    #[test]
    fn walls_are_rugged_and_ravines_keep_their_room() {
        let area = [0, 0, 799, 799];
        let (smooth, rugged) = (drawn(5, 0.0, area), drawn(5, 1.0, area));
        let (mut plain, mut open, mut moved) = (0.0, 0.0, 0.0);
        for (a, b) in smooth.iter().zip(&rugged) {
            let [x0, y0, z0, x1, y1, z1] = a.bounds();
            for x in (x0..x1).step_by(4) {
                for z in (z0..z1).step_by(4) {
                    for y in (y0..y1).step_by(8) {
                        let at = [x, y, z].map(f64::from);
                        let (a, b) = (a.carve(at[0], at[1], at[2]), b.carve(at[0], at[1], at[2]));
                        plain += f64::from(u8::from(a < 0.0));
                        open += f64::from(u8::from(b < 0.0));
                        moved += f64::from(u8::from((a < 0.0) != (b < 0.0)));
                    }
                }
            }
        }
        assert!(plain > 1000.0);
        assert!((0.85..1.15).contains(&(open / plain)), "{}", open / plain);
        assert!(moved / plain > 0.2, "{}", moved / plain);
    }
}
