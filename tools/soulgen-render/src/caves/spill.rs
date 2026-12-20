//! The spill scan: still water next to air below its level (air beside it or under it), where
//! water would run out when the chunk ticks: sites grouped, below ground and at the surface.
//! Flowing and falling water (falls) is where water runs by design. Cover blocks (plants, snow
//! layers) count as air elsewhere but not here: water next to sugar cane or reeds stays put.

use rustc_hash::FxHashSet;

use super::grid::{AIR, Grid, SKY, WATER};

/// A group of spilling water blocks (26-connected).
#[derive(Debug, Clone)]
pub(crate) struct Site {
    pub(crate) size: usize,
    pub(crate) below_ground: bool,
    pub(crate) at: [i32; 3],
}

#[derive(Debug, Default)]
pub(crate) struct Spills {
    /// Spilling water blocks below ground and at the surface.
    pub(crate) under: u64,
    pub(crate) surface: u64,
    /// Every site, largest first.
    pub(crate) sites: Vec<Site>,
}

/// Scans every still water block of the grid; `flowing` are the cells of flowing water, `cover`
/// those of cover blocks that are not waterlogged.
pub(crate) fn scan(g: &Grid, flowing: &[u32], cover: &[u32]) -> Spills {
    let layer = g.w * g.d;
    let flowing: FxHashSet<usize> = flowing.iter().map(|&i| i as usize).collect();
    let cover: FxHashSet<usize> = cover.iter().map(|&i| i as usize).collect();
    let mut out = Spills::default();
    let mut spilling: FxHashSet<usize> = FxHashSet::default();
    for i in 0..g.cells.len() {
        if g.class(i) != WATER || flowing.contains(&i) {
            continue;
        }
        let (x, _, z) = g.xyz(i);
        let near = [
            (i >= layer).then(|| i - layer),
            (x > 0).then(|| i - 1),
            (x + 1 < g.w).then(|| i + 1),
            (z > 0).then(|| i - g.w),
            (z + 1 < g.d).then(|| i + g.w),
        ];
        let open = |n: usize| g.class(n) == AIR && !cover.contains(&n);
        if near.into_iter().flatten().any(open) {
            spilling.insert(i);
            if g.cells[i] & SKY == 0 {
                out.under += 1;
            } else {
                out.surface += 1;
            }
        }
    }
    let mut seen: FxHashSet<usize> = FxHashSet::default();
    for &start in &spilling {
        if !seen.insert(start) {
            continue;
        }
        let mut group = vec![start];
        let mut k = 0;
        while let Some(&i) = group.get(k) {
            k += 1;
            let (x, y, z) = g.xyz(i);
            for dy in -1..=1isize {
                for dz in -1..=1isize {
                    for dx in -1..=1isize {
                        let (Some(nx), Some(ny), Some(nz)) = (
                            x.checked_add_signed(dx),
                            y.checked_add_signed(dy),
                            z.checked_add_signed(dz),
                        ) else {
                            continue;
                        };
                        if nx >= g.w || ny >= g.h || nz >= g.d {
                            continue;
                        }
                        let n = g.idx(nx, ny, nz);
                        if spilling.contains(&n) && seen.insert(n) {
                            group.push(n);
                        }
                    }
                }
            }
        }
        out.sites.push(Site {
            size: group.len(),
            below_ground: g.cells[start] & SKY == 0,
            at: g.block(start),
        });
    }
    out.sites
        .sort_unstable_by(|a, b| b.size.cmp(&a.size).then(a.at.cmp(&b.at)));
    out
}
