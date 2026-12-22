//! Where caves break through the ground: the openings of cave space to the open air on dry
//! land, the columns whose ground is broken through, and the cave air close below the ground.
//!
//! - An **opening** is a patch of open air touching cave air ([`super::enclose`]) of a system of
//!   [`SYSTEM`]+ blocks; patches within [`GAP`] blocks of each other are one opening. Its size
//!   is its number of faces between the two: the hole a player sees.
//! - A column is **broken** where its ground lies [`PIT`]+ blocks below the ground closed over
//!   gaps up to twice [`CLOSE`] blocks wide (a morphological closing of the height field), in a
//!   pit within [`CLOSE`] blocks of an opening in it: open shafts, collapsed roofs, ravines.
//!   Gullies and gorges stay ground but where a cave opens into them.
//! - **Near the ground** is the rock and air down to [`NEAR`] blocks below it: what lies there
//!   makes the land ring hollow.

use super::grid::{AIR, CLASS, Grid, SKY, WATER};
use super::measure::{TILE, Tile};

/// The smallest cave system an opening leads into, in blocks: smaller air is a niche.
const SYSTEM: usize = 500;
/// Blocks between patches of one opening.
const GAP: usize = 3;
/// How far a column's ground lies below the closed ground in a pit.
const PIT: i16 = 4;
/// Radius of the closing, and how far from an opening its pit counts as broken, in blocks.
const CLOSE: usize = 10;
/// Blocks below the ground that count as near it.
pub(crate) const NEAR: usize = 30;
/// Faces from which an opening is a big one.
pub(crate) const BIG: u64 = 100;

/// One opening of cave space to the open air.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Opening {
    /// A block of open air in it.
    pub(crate) at: [i32; 3],
    /// Its faces between open and cave air.
    pub(crate) faces: u64,
}

/// Counts the openings, broken columns and the air near the ground of `g` into its `tiles`;
/// `g` has its open sky marked. Returns the openings.
pub(crate) fn measure(g: &Grid, tiles: &mut [Tile]) -> Vec<Opening> {
    let tile_of = |x: usize, z: usize, tiles: &[Tile]| {
        let at = (x / TILE * TILE, z / TILE * TILE);
        tiles.iter().position(|t| t.at == at)
    };
    let dry: Vec<bool> = (0..g.w * g.d).map(|c| is_dry(g, c)).collect();
    let mouths = mouths(g, &dry);
    let mut pit = pits(g, &dry);
    let mut openings = Vec::new();
    for patch in patches(g, &mouths) {
        let faces = patch.iter().map(|&m| u64::from(mouths[m].1)).sum();
        let at = mouths[patch[0]].0 as usize;
        for &m in &patch {
            let (x, _, z) = g.xyz(mouths[m].0 as usize);
            spread(g, &mut pit, z * g.w + x);
        }
        let (x, _, z) = g.xyz(at);
        if let Some(t) = tile_of(x, z, tiles) {
            tiles[t].openings += 1;
            tiles[t].big_openings += u64::from(faces >= BIG);
        }
        openings.push(Opening {
            at: g.block(at),
            faces,
        });
    }
    for tile in tiles.iter_mut() {
        for z in tile.at.1..(tile.at.1 + TILE).min(g.d) {
            for x in tile.at.0..(tile.at.0 + TILE).min(g.w) {
                let c = z * g.w + x;
                if !dry[c] {
                    continue;
                }
                tile.land += 1;
                tile.broken += u64::from(pit[c] == Pit::Broken);
                let ground = usize::try_from(g.ground[c]).unwrap_or(0);
                for y in ground.saturating_sub(NEAR - 1)..=ground {
                    let cell = g.cells[g.idx(x, y, z)];
                    if cell & SKY == 0 {
                        tile.near += 1;
                        tile.near_air += u64::from(cell & CLASS == AIR);
                    }
                }
            }
        }
    }
    openings
}

/// Whether column `c` is dry land: ground with no water on it.
fn is_dry(g: &Grid, c: usize) -> bool {
    usize::try_from(g.ground[c]).is_ok_and(|ground| {
        let above = c + (ground + 1).min(g.h - 1) * g.w * g.d;
        g.cells[above] & CLASS != WATER
    })
}

/// Open air of dry columns touching cave air of a big enough system, in cell order, with the
/// number of its faces to that air.
fn mouths(g: &Grid, dry: &[bool]) -> Vec<(u32, u8)> {
    let layer = g.w * g.d;
    // Cave air by system: 0 not looked at, 1 of a small one, 2 of a big one.
    let mut system = vec![0u8; g.cells.len()];
    let mut mouths = Vec::new();
    let mut found = Vec::new();
    for i in 0..g.cells.len() {
        if g.cells[i] & (SKY | CLASS) != SKY | AIR || !dry[i % layer] {
            continue;
        }
        let mut faces = 0;
        for n in g.neighbours(i) {
            if !g.under(n, AIR) {
                continue;
            }
            if system[n] == 0 {
                found.clear();
                found.push(n);
                system[n] = 1;
                let mut next = 0;
                while let Some(&at) = found.get(next) {
                    next += 1;
                    for m in g.neighbours(at) {
                        if system[m] == 0 && g.under(m, AIR) {
                            system[m] = 1;
                            found.push(m);
                        }
                    }
                }
                if found.len() >= SYSTEM {
                    for &m in &found {
                        system[m] = 2;
                    }
                }
            }
            faces += u8::from(system[n] == 2);
        }
        if faces > 0 {
            mouths.push((u32::try_from(i).unwrap_or(u32::MAX), faces));
        }
    }
    mouths
}

/// The indices of `mouths` grouped into patches: cells within [`GAP`] blocks along every axis
/// belong together.
fn patches(g: &Grid, mouths: &[(u32, u8)]) -> Vec<Vec<usize>> {
    let index: rustc_hash::FxHashMap<usize, usize> = mouths
        .iter()
        .enumerate()
        .map(|(k, m)| (m.0 as usize, k))
        .collect();
    let mut seen = vec![false; mouths.len()];
    let mut out = Vec::new();
    for start in 0..mouths.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let mut patch = vec![start];
        let mut next = 0;
        while let Some(&k) = patch.get(next) {
            next += 1;
            let (x, y, z) = g.xyz(mouths[k].0 as usize);
            for ny in y.saturating_sub(GAP)..=(y + GAP).min(g.h - 1) {
                for nz in z.saturating_sub(GAP)..=(z + GAP).min(g.d - 1) {
                    for nx in x.saturating_sub(GAP)..=(x + GAP).min(g.w - 1) {
                        if let Some(&m) = index.get(&g.idx(nx, ny, nz))
                            && !std::mem::replace(&mut seen[m], true)
                        {
                            patch.push(m);
                        }
                    }
                }
            }
        }
        out.push(patch);
    }
    out
}

/// What a column is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pit {
    /// Whole ground.
    No,
    /// Ground well below what lies around it.
    Yes,
    /// The same, broken open by a cave.
    Broken,
}

/// The columns lying in pits of dry land.
fn pits(g: &Grid, dry: &[bool]) -> Vec<Pit> {
    let high = extreme(g, &g.ground, i16::max);
    let closed = extreme(g, &high, i16::min);
    (0..g.ground.len())
        .map(|c| {
            if dry[c] && closed[c] - g.ground[c] >= PIT {
                Pit::Yes
            } else {
                Pit::No
            }
        })
        .collect()
}

/// The extreme of `v` over the square of radius [`CLOSE`] around every column.
fn extreme(g: &Grid, v: &[i16], pick: impl Fn(i16, i16) -> i16) -> Vec<i16> {
    let line = |v: &[i16], count: usize, step: usize, at: usize, k: usize| {
        (k.saturating_sub(CLOSE)..=(k + CLOSE).min(count - 1))
            .map(|n| v[at + n * step])
            .reduce(&pick)
            .unwrap_or(-1)
    };
    let along: Vec<i16> = (0..v.len())
        .map(|c| line(v, g.w, 1, c - c % g.w, c % g.w))
        .collect();
    (0..v.len())
        .map(|c| line(&along, g.d, g.w, c % g.w, c / g.w))
        .collect()
}

/// Marks the pit around column `start` as broken, up to [`CLOSE`] blocks from it.
fn spread(g: &Grid, pit: &mut [Pit], start: usize) {
    if pit[start] == Pit::No {
        return;
    }
    let (x, z) = (start % g.w, start / g.w);
    let side = 2 * CLOSE + 1;
    let mut seen = vec![false; side * side];
    let mut stack = vec![start];
    while let Some(c) = stack.pop() {
        let (cx, cz) = (c % g.w, c / g.w);
        if pit[c] == Pit::No || cx.abs_diff(x) > CLOSE || cz.abs_diff(z) > CLOSE {
            continue;
        }
        let at = (cz + CLOSE - z) * side + cx + CLOSE - x;
        if std::mem::replace(&mut seen[at], true) {
            continue;
        }
        pit[c] = Pit::Broken;
        let near = [
            (cx > 0).then(|| c - 1),
            (cx + 1 < g.w).then(|| c + 1),
            (cz > 0).then(|| c - g.w),
            (cz + 1 < g.d).then(|| c + g.w),
        ];
        stack.extend(near.into_iter().flatten());
    }
}

#[cfg(test)]
mod tests {
    use super::super::grid::SOLID;
    use super::*;

    /// Ground at layer 15 with a cave of 12 × 5 × 12 below it: closed, it has no opening; a
    /// shaft of 2 × 2 down to it is one, breaking its own columns; a gully beside it is whole.
    #[test]
    fn a_shaft_into_a_cave_is_an_opening() {
        let (w, h) = (40, 20);
        let mut g = Grid {
            x0: 0,
            z0: 0,
            w,
            d: w,
            h,
            ymin: 0,
            cells: vec![SOLID; w * w * h],
            ground: vec![15; w * w],
            columns: (w * w) as u64,
        };
        for i in 16 * w * w..h * w * w {
            g.cells[i] = SKY | AIR;
        }
        for (x, y, z) in (0..12 * 12 * 5).map(|i| (4 + i % 12, 2 + i / 144, 4 + i / 12 % 12)) {
            let i = g.idx(x, y, z);
            g.cells[i] = AIR;
        }
        let tiles = || {
            vec![Tile {
                at: (0, 0),
                ..Tile::default()
            }]
        };
        let mut whole = tiles();
        assert!(measure(&g, &mut whole).is_empty());
        assert_eq!((whole[0].land, whole[0].broken), (1600, 0));
        assert_eq!(whole[0].near_air, 720);
        let mut dig = |x: usize, z: usize, floor: usize| {
            for y in floor + 1..16 {
                let i = g.idx(x, y, z);
                g.cells[i] = SKY | AIR;
            }
            g.ground[z * w + x] = i16::try_from(floor).unwrap();
        };
        for c in 0..4 {
            dig(8 + c % 2, 8 + c / 2, 1);
            dig(30 + c % 2, 30 + c / 2, 8);
        }
        let mut open = tiles();
        let openings = measure(&g, &mut open);
        assert_eq!(openings.len(), 1);
        assert_eq!(openings[0].faces, 40);
        assert_eq!((open[0].openings, open[0].broken), (1, 4));
    }
}
