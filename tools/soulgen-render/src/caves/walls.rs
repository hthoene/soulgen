//! Flat walls: patches of rock lying exactly in one plane across X or Z and facing the air of
//! caves or open pits, as large as a player notices.
//!
//! - A **wall face** is a side of a rock block to air (plants hanging on it count as air) that
//!   is cave air, or open air in a **pit**: from there, straight lines meet rock within
//!   [`PIT_REACH`] blocks along at least 3 of the 4 directions of the compass, so gentle slopes
//!   and cliffs beside open land are not counted. Structures are left out with the hollow the
//!   host clears around them.
//! - A **flat wall** is a patch of such faces, side by side in one plane, holding a full
//!   rectangle of at least [`SIZES`]`[0]` blocks (width × height); its size is that of the
//!   largest such rectangle by area.
//! - An **even wall** is the same in two planes side by side: a face in either counts, so walls
//!   that lean or step by a single block are found too, from [`EVEN_SIZES`]`[0]` on.

use super::grid::{AIR, CLASS, Grid, SKY, SOLID, Tally};

/// How far a pit's walls may stand from its open air, in blocks.
const PIT_REACH: usize = 32;
/// How far around a structure's pieces the host shapes the terrain, in blocks (its beards).
const BEARD: i32 = 12;
/// The sizes of flat walls told apart: width and height in blocks, smallest first.
pub(crate) const SIZES: [(usize, usize); 3] = [(8, 10), (12, 16), (16, 24)];

/// The sizes of even walls told apart.
pub(crate) const EVEN_SIZES: [(usize, usize); 2] = [(16, 10), (24, 14)];

/// One flat or even wall.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wall {
    /// The air block before the lower corner of its rectangle with the lowest X or Z.
    pub(crate) at: [i32; 3],
    /// Where its rock faces: `+x`, `-x`, `+z` or `-z`.
    pub(crate) facing: &'static str,
    /// Its largest rectangle.
    pub(crate) width: usize,
    pub(crate) height: usize,
    /// The faces of its whole patch.
    pub(crate) faces: usize,
    /// Whether it stands in an open pit rather than in a cave.
    pub(crate) open: bool,
    /// Whether it is an even wall rather than a flat one.
    pub(crate) even: bool,
}

impl Wall {
    /// Whether its rectangle holds one of `size`.
    pub(crate) fn holds(&self, size: (usize, usize)) -> bool {
        self.width >= size.0 && self.height >= size.1
    }

    /// Whether it shows the same rock as `other`: they face the same way at most a block apart
    /// and their rectangles meet.
    fn meets(&self, other: &Self) -> bool {
        let [a, b] = [self, other].map(|w| {
            let [x, y, z] = w.at;
            let (across, along) = if w.facing.ends_with('x') {
                (x, z)
            } else {
                (z, x)
            };
            let ends = (
                along + super::grid::to_i32(w.width),
                y + super::grid::to_i32(w.height),
            );
            (across, along, y, ends)
        });
        self.facing == other.facing
            && (a.0 - b.0).abs() <= 1
            && a.1 < b.3.0
            && b.1 < a.3.0
            && a.2 < b.3.1
            && b.2 < a.3.1
    }

    /// The air block before the middle of its rectangle.
    pub(crate) fn middle(&self) -> [i32; 3] {
        let half = |v: usize| super::grid::to_i32(v / 2);
        let [x, y, z] = self.at;
        if self.facing.ends_with('x') {
            [x, y + half(self.height), z + half(self.width)]
        } else {
            [x + half(self.width), y + half(self.height), z]
        }
    }
}

/// Every flat and every even wall of `g`, whose open sky is marked, the largest first.
pub(crate) fn measure(g: &Grid, tally: &Tally, threads: usize) -> Vec<Wall> {
    let kept = structures(g, tally);
    let planes: Vec<(usize, usize, bool)> = [(0, g.w), (2, g.d)]
        .into_iter()
        .flat_map(|(axis, n)| (1..n).flat_map(move |at| [(axis, at, false), (axis, at, true)]))
        .collect();
    let per = planes.len().div_ceil(threads.max(1)).max(1);
    let mut walls: Vec<Wall> = std::thread::scope(|scope| {
        let jobs: Vec<_> = planes
            .chunks(per)
            .map(|part| {
                let kept = &kept;
                scope.spawn(move || {
                    let mut out = Vec::new();
                    for &(axis, at, forward) in part {
                        let near = faces(g, kept, axis, at, forward);
                        let mut both = faces(g, kept, axis, at + 1, forward);
                        both.iter_mut().zip(&near).for_each(|(b, n)| *b |= n);
                        out.extend(plane(g, axis, at, forward, near, false));
                        out.extend(plane(g, axis, at, forward, both, true));
                    }
                    out
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|j| j.join().unwrap_or_default())
            .collect()
    });
    walls.sort_by_key(|w| (std::cmp::Reverse(w.width * w.height), w.at));
    // Each pair of planes that holds an even wall reports it: the largest stands for it.
    let mut kept: Vec<Wall> = Vec::with_capacity(walls.len());
    for w in walls {
        if !w.even || !kept.iter().any(|k| k.even && k.meets(&w)) {
            kept.push(w);
        }
    }
    kept
}

/// The blocks of the structures' boxes and the terrain shaped around them (mineshafts leave it).
fn structures(g: &Grid, tally: &Tally) -> Vec<bool> {
    let mut kept = vec![false; g.cells.len()];
    let clip = |v: i32, origin: i32, n: usize| usize::try_from(v - origin).unwrap_or(0).min(n);
    for (name, min, max) in &tally.pieces {
        let m = if name.contains("mineshaft") { 1 } else { BEARD };
        for y in clip(min[1] - m, g.ymin, g.h)..clip(max[1] + m + 1, g.ymin, g.h) {
            for z in clip(min[2] - m, g.z0, g.d)..clip(max[2] + m + 1, g.z0, g.d) {
                let row = clip(min[0] - m, g.x0, g.w)..clip(max[0] + m + 1, g.x0, g.w);
                kept[g.idx(0, y, z)..][row].fill(true);
            }
        }
    }
    kept
}

/// The index of the cell `along` a plane across `axis` (0: X, 2: Z), at height `y` in layer
/// `across`.
fn cell(g: &Grid, axis: usize, along: usize, y: usize, across: usize) -> usize {
    if axis == 0 {
        g.idx(across, y, along)
    } else {
        g.idx(along, y, across)
    }
}

/// The wall faces between the layers `at - 1` and `at` of `axis`, the rock on the lower side if
/// `forward`; none beyond the grid.
fn faces(g: &Grid, kept: &[bool], axis: usize, at: usize, forward: bool) -> Vec<bool> {
    let (n, layers) = if axis == 0 { (g.d, g.w) } else { (g.w, g.d) };
    let mut faces = vec![false; n * g.h];
    if at >= layers {
        return faces;
    }
    let (rock, air) = if forward { (at - 1, at) } else { (at, at - 1) };
    for y in 0..g.h {
        for along in 0..n {
            let i = cell(g, axis, along, y, air);
            faces[y * n + along] = g.cells[i] & CLASS == AIR
                && !kept[i]
                && g.cells[cell(g, axis, along, y, rock)] & (SKY | CLASS) == SOLID
                && (g.cells[i] & SKY == 0 || in_pit(g, i));
        }
    }
    faces
}

/// The flat walls of the wall `faces` at layer `at` of `axis`, or the even ones.
fn plane(
    g: &Grid,
    axis: usize,
    at: usize,
    forward: bool,
    mut faces: Vec<bool>,
    even: bool,
) -> Vec<Wall> {
    let mut out = Vec::new();
    let n = if axis == 0 { g.d } else { g.w };
    let air = if forward { at } else { at - 1 };
    let least = if even { EVEN_SIZES[0] } else { SIZES[0] };
    let (mut stack, mut patch) = (Vec::new(), Vec::new());
    for start in 0..faces.len() {
        if !std::mem::take(&mut faces[start]) {
            continue;
        }
        patch.clear();
        stack.push(start);
        while let Some(c) = stack.pop() {
            patch.push(c);
            let near = [
                (c % n > 0).then(|| c - 1),
                (c % n + 1 < n).then(|| c + 1),
                c.checked_sub(n),
                Some(c + n).filter(|&c| c < faces.len()),
            ];
            for c in near.into_iter().flatten() {
                if std::mem::take(&mut faces[c]) {
                    stack.push(c);
                }
            }
        }
        let Some((along, y, width, height)) = rectangle(&patch, n, least) else {
            continue;
        };
        let middle = g.cells[cell(g, axis, along + width / 2, y + height / 2, air)];
        out.push(Wall {
            at: g.block(cell(g, axis, along, y, air)),
            facing: match (axis, forward) {
                (0, true) => "+x",
                (0, false) => "-x",
                (_, true) => "+z",
                (_, false) => "-z",
            },
            width,
            height,
            faces: patch.len(),
            open: middle & SKY != 0,
            even,
        });
    }
    out
}

/// Whether open air `i` lies in a pit.
fn in_pit(g: &Grid, i: usize) -> bool {
    let (x, _, z) = g.xyz(i);
    let meets = |step: isize, room: usize| {
        (1..=PIT_REACH.min(room).cast_signed())
            .any(|k| g.class(i.wrapping_add_signed(step * k)) == SOLID)
    };
    let across = g.w.cast_signed();
    let sides = [
        meets(1, g.w - 1 - x),
        meets(-1, x),
        meets(across, g.d - 1 - z),
        meets(-across, z),
    ];
    sides.into_iter().filter(|met| *met).count() >= 3
}

/// The largest full rectangle of at least `least` blocks in `patch`, cells of a
/// plane `n` wide: its lowest corner, width and height.
fn rectangle(
    patch: &[usize],
    n: usize,
    least: (usize, usize),
) -> Option<(usize, usize, usize, usize)> {
    let span = |of: fn(usize, usize) -> usize| {
        let values = patch.iter().map(|&c| of(c, n));
        let (low, high) = values.fold((usize::MAX, 0), |(a, b), v| (a.min(v), b.max(v)));
        (low, high - low + 1)
    };
    let ((x0, w), (y0, h)) = (span(|c, n| c % n), span(|c, n| c / n));
    if w < least.0 || h < least.1 || patch.len() < least.0 * least.1 {
        return None;
    }
    let mut full = vec![false; w * h];
    for c in patch {
        full[(c / n - y0) * w + c % n - x0] = true;
    }
    let mut best: Option<(usize, usize, usize, usize)> = None;
    let mut heights = vec![0; w];
    for y in 0..h {
        for (x, height) in heights.iter_mut().enumerate() {
            *height = if full[y * w + x] { *height + 1 } else { 0 };
        }
        for x in 0..w {
            let mut height = heights[x];
            for (end, &next) in heights.iter().enumerate().skip(x) {
                height = height.min(next);
                if height < least.1 {
                    break;
                }
                let width = end + 1 - x;
                if width >= least.0 && best.is_none_or(|b| width * height > b.2 * b.3) {
                    best = Some((x0 + x, y0 + y + 1 - height, width, height));
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closed room of 20 × 14 × 20 in rock: its four walls are flat; with one of them broken
    /// up into steps of 4 blocks, three, though it stays an even
    /// one; with a structure around it, none.
    #[test]
    fn plane_walls_are_found() {
        let (w, h) = (30, 24);
        let mut g = Grid {
            x0: 100,
            z0: 0,
            w,
            d: w,
            h,
            ymin: -10,
            cells: vec![SOLID; w * w * h],
            ground: vec![23; w * w],
            columns: (w * w) as u64,
        };
        for (x, y, z) in (0..20 * 20 * 14).map(|i| (5 + i % 20, 4 + i / 400, 5 + i / 20 % 20)) {
            let i = g.idx(x, y, z);
            g.cells[i] = AIR;
        }
        let mut tally = Tally::default();
        let flat = |g: &Grid, tally: &Tally, even: bool| -> Vec<Wall> {
            let all = measure(g, tally, 2).into_iter();
            all.filter(|w| w.even == even).collect()
        };
        let walls = flat(&g, &tally, false);
        assert_eq!(walls.len(), 4);
        assert_eq!(flat(&g, &tally, true).len(), 4);
        assert_eq!(
            (walls[0].width, walls[0].height, walls[0].faces),
            (20, 14, 280)
        );
        assert!(walls[0].holds(SIZES[0]) && !walls[0].holds(SIZES[1]) && !walls[0].open);
        for (x, y) in (0..20 * 14).map(|i| (i % 20, i / 20)) {
            if (x / 4 + y / 4) % 2 == 0 {
                let i = g.idx(5 + x, 4 + y, 5);
                g.cells[i] = SOLID;
            }
        }
        let walls = flat(&g, &tally, false);
        assert_eq!(walls.len(), 3);
        assert_eq!(flat(&g, &tally, true).len(), 4);
        assert!(walls.iter().all(|w| w.facing != "+z"));
        let room = ("room".to_owned(), [100, -10, 0], [130, 10, 30]);
        tally.pieces.push(room);
        assert!(measure(&g, &tally, 2).is_empty());
    }
}
