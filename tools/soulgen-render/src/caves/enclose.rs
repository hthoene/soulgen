//! Open-sky space below the ground line: air and water under overhangs, arches and floating
//! islands lie below their column's highest terrain block, but they are not caves. A block of
//! air, water or lava below ground is open when, along at least [`OPEN_DIRECTIONS`] of the 8
//! horizontal directions (N, NE, E, ...), a straight line through air, water or lava reaches
//! open sky (a block above its own column's ground) within [`REACH`] blocks; such blocks are
//! marked [`SKY`] and count as open sky from then on. A cave keeps its mouth's line of sight:
//! the blocks that see the sky through one opening, in one direction, stay cave space.

use super::grid::{CLASS, Grid, SKY, SOLID};

/// How far a line looks for open sky, in blocks.
pub(crate) const REACH: usize = 64;
/// The directions with open sky from which a block counts as open.
pub(crate) const OPEN_DIRECTIONS: usize = 2;
/// The 8 horizontal directions.
const DIRECTIONS: [(isize, isize); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Marks the open blocks below ground as [`SKY`]; returns how many there were.
pub(crate) fn enclose(g: &mut Grid, threads: usize) -> u64 {
    let layer = g.w * g.d;
    let per = g.h.div_ceil(threads.max(1)).max(1);
    let grid = &*g;
    let open: Vec<Vec<u32>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..g.h)
            .step_by(per)
            .map(|y0| {
                scope.spawn(move || {
                    let mut out = Vec::new();
                    for y in y0..(y0 + per).min(grid.h) {
                        for i in y * layer..(y + 1) * layer {
                            let c = grid.cells[i];
                            if c & SKY == 0 && c & CLASS != SOLID && open_sides(grid, i) {
                                out.push(u32::try_from(i).unwrap_or(u32::MAX));
                            }
                        }
                    }
                    out
                })
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap_or_default())
            .collect()
    });
    let mut n = 0;
    for i in open.into_iter().flatten() {
        g.cells[i as usize] |= SKY;
        n += 1;
    }
    n
}

/// Whether block `i` sees open sky along at least [`OPEN_DIRECTIONS`] horizontal directions.
fn open_sides(g: &Grid, i: usize) -> bool {
    let (x, y, z) = g.xyz(i);
    let mut found = 0;
    for (k, &(dx, dz)) in DIRECTIONS.iter().enumerate() {
        if found + DIRECTIONS.len() - k < OPEN_DIRECTIONS {
            return false;
        }
        if sees_sky(g, (x, y, z), (dx, dz)) {
            found += 1;
            if found >= OPEN_DIRECTIONS {
                return true;
            }
        }
    }
    false
}

/// Whether the line from `(x, y, z)` along `(dx, dz)` reaches open sky before rock.
fn sees_sky(g: &Grid, (x, y, z): (usize, usize, usize), (dx, dz): (isize, isize)) -> bool {
    for step in 1..=REACH.cast_signed() {
        let (Some(nx), Some(nz)) = (
            x.checked_add_signed(dx * step),
            z.checked_add_signed(dz * step),
        ) else {
            return false;
        };
        if nx >= g.w || nz >= g.d {
            return false;
        }
        let c = g.cells[g.idx(nx, y, nz)];
        if c & CLASS == SOLID {
            return false;
        }
        if c & SKY != 0 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caves::grid::AIR;

    /// A grid of `w × 1 × w` columns, all rock up to layer 3 (the ground), sky above.
    fn grid(w: usize) -> Grid {
        let h = 6;
        let mut cells = vec![SOLID; w * w * h];
        for y in 4..h {
            for c in 0..w * w {
                cells[y * w * w + c] = SKY | AIR;
            }
        }
        Grid {
            x0: 0,
            z0: 0,
            w,
            d: w,
            h,
            ymin: 0,
            cells,
            ground: vec![3; w * w],
            columns: (w * w) as u64,
        }
    }

    #[test]
    fn overhang_air_is_open_and_a_closed_tunnel_is_not() {
        let mut g = grid(20);
        // The western half keeps its ground at layer 3 over air at layer 2 (an overhang); the
        // eastern half is open sky down to its ground at layer 1.
        for z in 0..20 {
            for x in 0..20 {
                let (a, b) = (g.idx(x, 2, z), g.idx(x, 3, z));
                if x < 10 {
                    g.cells[a] = AIR;
                } else {
                    g.cells[a] = SKY | AIR;
                    g.cells[b] = SKY | AIR;
                }
            }
        }
        // A tunnel at layer 1 that meets the sky nowhere along its own layer.
        for x in 2..9 {
            let i = g.idx(x, 1, 5);
            g.cells[i] = AIR;
        }
        assert_eq!(enclose(&mut g, 2), 200);
        assert_ne!(g.cells[g.idx(2, 2, 10)] & SKY, 0, "under the overhang");
        assert_eq!(g.cells[g.idx(5, 1, 5)] & SKY, 0, "the closed tunnel");
    }
}
