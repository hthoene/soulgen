//! Lava lakes and magma chambers: lava in the basin a cavern's shape holds
//! ([`soulgen_core::cave::CavernShape::pool`]), contained on every side and below.
//!
//! Whether a block is lake is a pure function of the shape (`pooled`), so neighbouring chunks
//! agree on it: each chunk fills its own blocks of the lake with lava and turns its own air
//! beside or below any block of the lake into rock, whichever chunk that block lies in. The
//! lava never flows: every block it could run into is rock or lava. Within [`CLEAR`] blocks of
//! a structure the lake stays basalt, and nothing that burns stays within [`CLEAR`] blocks of
//! the lava.

use std::cell::RefCell;

use soulgen_core::block::BlockId;
use soulgen_core::tree::Layer;
use soulgen_noise::hash::{mix64, unit};

use super::blocks::FACES;
use super::{Paint, chance};
use crate::caves::Sited;

/// Blocks kept between lava and anything that burns, and between lava and a structure.
pub(super) const CLEAR: i32 = 8;
/// Blocks of shore around a lake turned to basalt, blackstone and magma.
const SHORE: i32 = 4;
/// The share of magma chambers with a lava fall.
const FALLS: f64 = 0.4;

/// The lake's blocks in the columns around a chunk: per column its lowest and highest lava Y.
#[derive(Debug, Default)]
struct Grid {
    x0: i32,
    z0: i32,
    width: i32,
    cells: Vec<Option<(i32, i32)>>,
}

impl Grid {
    fn fill(&mut self, sited: &Sited, own: [i32; 4]) {
        let m = CLEAR + 1;
        (self.x0, self.z0, self.width) = (own[0] - m, own[1] - m, own[2] - own[0] + 1 + 2 * m);
        self.cells.clear();
        for dz in 0..self.width {
            for dx in 0..self.width {
                let (x, z) = (f64::from(self.x0 + dx), f64::from(self.z0 + dz));
                self.cells.push(
                    sited
                        .shape
                        .pool(x, z)
                        .map(|(b, l)| (whole(f64::from(b).ceil()), whole(f64::from(l).floor())))
                        .filter(|(b, l)| b <= l),
                );
            }
        }
    }

    fn at(&self, x: i32, z: i32) -> Option<(i32, i32)> {
        let (dx, dz) = (x - self.x0, z - self.z0);
        if dx < 0 || dz < 0 || dx >= self.width || dz >= self.width {
            return None;
        }
        let i = usize::try_from(dz * self.width + dx).ok()?;
        self.cells.get(i).copied().flatten()
    }

    /// Whether `(x, y, z)` is a block of the lake.
    fn pooled(&self, x: i32, y: i32, z: i32) -> bool {
        self.at(x, z).is_some_and(|(b, l)| (b..=l).contains(&y))
    }

    /// The lowest and highest lava Y within `r` blocks of column `(x, z)`, if any.
    fn near(&self, x: i32, z: i32, r: i32) -> Option<(i32, i32)> {
        let mut out: Option<(i32, i32)> = None;
        for dz in -r..=r {
            for dx in -r..=r {
                if dx * dx + dz * dz > r * r {
                    continue;
                }
                if let Some((b, l)) = self.at(x + dx, z + dz) {
                    out = Some(out.map_or((b, l), |(ob, ol)| (ob.min(b), ol.max(l))));
                }
            }
        }
        out
    }
}

thread_local! {
    static GRID: RefCell<Grid> = RefCell::default();
}

/// The lake of `sited` in the chunk of `p`: lava, its containment, shore and clearing; in a
/// magma `chamber` now and then a lava fall from the ceiling.
pub(super) fn lake(p: &mut Paint<'_, '_>, sited: &Sited, seed: u64, chamber: bool) {
    GRID.with_borrow_mut(|grid| {
        grid.fill(sited, p.own);
        if grid.cells.iter().all(Option::is_none) {
            return;
        }
        let [x0, z0, x1, z1] = p.own;
        for z in z0..=z1 {
            for x in x0..=x1 {
                fill(p, grid, x, z);
            }
        }
        for z in z0..=z1 {
            for x in x0..=x1 {
                contain(p, grid, x, z);
                shore(p, grid, x, z, seed);
                clear(p, grid, x, z, chamber.then(|| sited.shape.bounds()[4]));
            }
        }
        if chamber && unit(mix64(seed ^ 0xfa11)) < FALLS {
            fall(p, grid, sited, seed);
        }
    });
}

/// Lava in the open blocks of the lake at `(x, z)`; obsidian where water touches it, basalt
/// near a structure.
fn fill(p: &mut Paint<'_, '_>, grid: &Grid, x: i32, z: i32) {
    let b = p.blocks;
    let Some((low, level)) = grid.at(x, z) else {
        return;
    };
    for y in low..=level {
        let here = p.canvas.get(x, y, z);
        let wet = here == Some(b.water)
            || FACES
                .iter()
                .any(|d| p.canvas.get(x + d[0], y + d[1], z + d[2]) == Some(b.water));
        if !(here == Some(b.water) || p.open(x, y, z)) {
            continue;
        }
        if here == Some(b.water) {
            p.put(x, y, z, b.obsidian, Layer::Submerged);
            continue;
        }
        let block = if wet {
            b.obsidian
        } else if p.near_structure(x, y, z, CLEAR) {
            b.basalt
        } else {
            b.lava
        };
        p.put(x, y, z, block, Layer::Fill);
    }
}

/// Rock in the open blocks at `(x, z)` that lie beside or below a block of the lake.
fn contain(p: &mut Paint<'_, '_>, grid: &Grid, x: i32, z: i32) {
    let Some((low, high)) = grid.near(x, z, 1) else {
        return;
    };
    for y in low - 1..=high {
        if grid.pooled(x, y, z) || !p.open(x, y, z) {
            continue;
        }
        let beside = [[1, 0], [-1, 0], [0, 1], [0, -1]]
            .iter()
            .any(|d| grid.pooled(x + d[0], y, z + d[1]));
        if beside || grid.pooled(x, y + 1, z) {
            let rock = rim(p.blocks, chance(0x7173, x, y, z));
            p.put(x, y, z, rock, Layer::Rock);
        }
    }
}

/// Shores of basalt, blackstone, smooth basalt and a little magma on the floor around the lake.
fn shore(p: &mut Paint<'_, '_>, grid: &Grid, x: i32, z: i32, seed: u64) {
    if grid.at(x, z).is_some() {
        return;
    }
    let Some((_, level)) = grid.near(x, z, SHORE) else {
        return;
    };
    for y in level - 1..=level + 6 {
        if p.rock(x, y, z) && p.open(x, y + 1, z) {
            let u = chance(seed ^ 0x5407, x, y, z);
            let block = if u < 0.1 {
                p.blocks.magma
            } else {
                rim(p.blocks, u)
            };
            p.put(x, y, z, block, Layer::Rock);
        }
    }
}

/// Basalt, blackstone or smooth basalt by `u` in `[0, 1)`.
fn rim(b: &super::blocks::Blocks, u: f64) -> BlockId {
    if u < 0.45 {
        b.basalt
    } else if u < 0.8 {
        b.blackstone
    } else {
        b.smooth_basalt
    }
}

/// Clears what burns within [`CLEAR`] blocks of the lake at `(x, z)`, up to `top` in a
/// chamber (whose fall reaches the ceiling).
fn clear(p: &mut Paint<'_, '_>, grid: &Grid, x: i32, z: i32, top: Option<i32>) {
    let b = p.blocks;
    let Some((low, high)) = grid.near(x, z, CLEAR) else {
        return;
    };
    let top = top.unwrap_or(high + CLEAR).max(high + CLEAR);
    for y in low - CLEAR..=top {
        let Some(block) = p.canvas.get(x, y, z) else {
            continue;
        };
        if !b.burns(block) {
            continue;
        }
        if b.is_open(block) {
            p.put(x, y, z, b.air, Layer::Clear);
        } else {
            p.put(x, y, z, b.tuff, Layer::Rock);
        }
    }
}

/// A lava fall: a source set into the ceiling over the middle of the lake, pouring straight
/// down into it. Only the chunk holding its column sets it.
fn fall(p: &mut Paint<'_, '_>, grid: &Grid, sited: &Sited, seed: u64) {
    let c = &sited.cavern;
    for k in 0..8 {
        let s = mix64(seed ^ 0xfa12 ^ k);
        let angle = std::f64::consts::TAU * unit(s);
        let r = f64::from(c.radius) * 0.4 * unit(mix64(s));
        let x = c.x + whole(r * angle.cos());
        let z = c.z + whole(r * angle.sin());
        // The middle of the lake: lake all around.
        if grid.near(x, z, 3).is_none()
            || [[3, 0], [-3, 0], [0, 3], [0, -3]]
                .iter()
                .any(|d| grid.at(x + d[0], z + d[1]).is_none())
        {
            continue;
        }
        if !p.owns(x, z) {
            return;
        }
        let Some((_, level)) = grid.at(x, z) else {
            return;
        };
        let mut y = level + 1;
        let top = sited.shape.bounds()[4];
        while y <= top && p.open(x, y, z) {
            y += 1;
        }
        if y > top || y < level + 6 || !p.rock(x, y, z) || p.near_structure(x, y, z, CLEAR) {
            return;
        }
        if p.put(x, y, z, p.blocks.lava, Layer::Fill) {
            p.marks.push([x, y, z]);
        }
        return;
    }
}

/// The whole block of `v`, rounded down.
#[expect(
    clippy::cast_possible_truncation,
    reason = "block coordinates lie far inside i32"
)]
fn whole(v: f64) -> i32 {
    v.floor() as i32
}
