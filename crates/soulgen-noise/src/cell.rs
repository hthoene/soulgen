//! Cell noise (Worley 1996): one random point per unit cell of a jittered grid; a position's
//! nearest points give regions (continent cells, plates), their borders (`f2 − f1`) and
//! per-region random values (the cell's `id`).

use crate::gradient::split;
use crate::hash::{PRIME_X, PRIME_Z, lattice, mix64, unit};

/// The largest jitter for which [`Cells::sample2`] always finds the true nearest point.
///
/// A cell's point lies in its central `jitter`-wide square. The own cell's point is at most
/// `√2 (1 + j) / 2` away, a point beyond the 3×3 neighbourhood at least `1 + (1 − j) / 2`; the
/// first is smaller for `j ≤ 0.657`.
pub const EXACT_JITTER: f64 = 0.65;

/// A jittered grid of cells with unit spacing. Callers scale positions (`x / cell_size`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cells {
    seed: u64,
    jitter: f64,
}

/// What [`Cells::sample2`] finds around a position, in cell units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellSample {
    /// The cell whose point is nearest.
    pub cell: (i32, i32),
    /// That point.
    pub point: (f64, f64),
    /// A random value of that cell: the same for every position in it.
    pub id: u64,
    /// The distance to the nearest point.
    pub f1: f64,
    /// The distance to the second nearest point; `f2 − f1` is 0 on a border between cells.
    pub f2: f64,
}

impl Cells {
    /// A grid drawing from `seed`, each point moved randomly within the central `jitter`-wide
    /// square of its cell (`0` a regular grid, `1` anywhere; clamped to `0..=1`). Up to
    /// [`EXACT_JITTER`] the nearest point is exact; above it, rare positions near a corner may
    /// get the second nearest.
    pub fn new(seed: u64, jitter: f64) -> Self {
        Self {
            seed,
            jitter: jitter.clamp(0.0, 1.0),
        }
    }

    /// The random value of cell `(cx, cz)`.
    #[inline(always)]
    pub fn id(&self, cx: i32, cz: i32) -> u64 {
        mix64(self.seed ^ lattice(cx, PRIME_X) ^ lattice(cz, PRIME_Z))
    }

    /// The point of cell `(cx, cz)`, in cell units.
    #[inline(always)]
    pub fn point(&self, cx: i32, cz: i32) -> (f64, f64) {
        let h = self.id(cx, cz);
        let ux = unit(h);
        let uz = unit(mix64(h));
        let spread = 0.5 * (1.0 - self.jitter);
        (
            f64::from(cx) + spread + self.jitter * ux,
            f64::from(cz) + spread + self.jitter * uz,
        )
    }

    /// The nearest and second nearest points around `(x, z)` (cell units), searching the 3×3
    /// cells around it.
    #[inline]
    pub fn sample2(&self, x: f64, z: f64) -> CellSample {
        let (ix, _) = split(x);
        let (iz, _) = split(z);
        let mut best = CellSample {
            cell: (ix, iz),
            point: (x, z),
            id: 0,
            f1: f64::INFINITY,
            f2: f64::INFINITY,
        };
        let mut best_d2 = f64::INFINITY;
        let mut second_d2 = f64::INFINITY;
        for cz in iz.saturating_sub(1)..=iz.saturating_add(1) {
            for cx in ix.saturating_sub(1)..=ix.saturating_add(1) {
                let (px, pz) = self.point(cx, cz);
                let d2 = (px - x) * (px - x) + (pz - z) * (pz - z);
                if d2 < best_d2 {
                    second_d2 = best_d2;
                    best_d2 = d2;
                    best.cell = (cx, cz);
                    best.point = (px, pz);
                } else if d2 < second_d2 {
                    second_d2 = d2;
                }
            }
        }
        best.id = self.id(best.cell.0, best.cell.1);
        best.f1 = best_d2.sqrt();
        best.f2 = second_d2.sqrt();
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The nearest point by brute force over 7×7 cells.
    fn nearest(cells: &Cells, x: f64, z: f64) -> f64 {
        let (ix, iz) = (split(x).0, split(z).0);
        let mut best = f64::INFINITY;
        for cz in iz - 3..=iz + 3 {
            for cx in ix - 3..=ix + 3 {
                let (px, pz) = cells.point(cx, cz);
                best = best.min(((px - x) * (px - x) + (pz - z) * (pz - z)).sqrt());
            }
        }
        best
    }

    #[test]
    fn nearest_point_is_exact_up_to_the_exact_jitter() {
        let cells = Cells::new(8, EXACT_JITTER);
        for i in 0..40_000 {
            let x = f64::from(i % 200) * 0.0731 - 7.0;
            let z = f64::from(i / 200) * 0.0617 - 6.0;
            let s = cells.sample2(x, z);
            assert_eq!(s.f1, nearest(&cells, x, z));
            assert!(s.f1 <= s.f2);
            assert_eq!(s.id, cells.id(s.cell.0, s.cell.1));
        }
    }

    #[test]
    fn points_stay_in_their_cell() {
        let cells = Cells::new(2, 1.0);
        for c in -50..50 {
            let (px, pz) = cells.point(c, -c);
            assert!((f64::from(c)..f64::from(c) + 1.0).contains(&px));
            assert!((f64::from(-c)..f64::from(-c) + 1.0).contains(&pz));
        }
        let regular = Cells::new(2, 0.0);
        assert_eq!(regular.point(3, -4), (3.5, -3.5));
    }

    #[test]
    fn same_cell_same_id() {
        let cells = Cells::new(5, 0.5);
        let a = cells.sample2(10.2, 10.2);
        let b = cells.sample2(10.25, 10.2);
        if a.cell == b.cell {
            assert_eq!(a.id, b.id);
        }
        assert_ne!(cells.id(0, 0), cells.id(0, 1));
    }
}
