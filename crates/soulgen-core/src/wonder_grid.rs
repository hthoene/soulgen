//! The wonder grid: where sited highlights may stand (`docs/design/fantasy-nature.md`, section
//! 2, "Building blocks").
//!
//! A jittered grid of square cells, one grid per tier (highlights about every kilometre,
//! legendary wonders about every 8 km). A cell holds at most one candidate, anywhere in the
//! cell, so neighbours stand from a few dozen blocks to almost two cells apart. Whether a cell
//! holds one follows a slow noise of richer and quieter regions: where it is low, long
//! stretches stay empty. Now and then a candidate brings one or two companions close by (a
//! cluster). Each candidate carries its own draws for the kind and size its module gives it, so
//! the cell size is a mean, never a rhythm a walker could count.
//!
//! A pure function of the seed, the tier and the cell: no map, no state, the same whichever
//! area asks first. A chunk meets one to four cells of a highlight grid.

use soulgen_noise::gradient2;
use soulgen_noise::hash::{self, mix64};

/// Scales the region noise (mostly within `±0.5`) so that its quietest and richest regions
/// reach the ends of [`Tier::variation`].
const REGION_GAIN: f64 = 3.0;
/// Share of clusters with two companions instead of one.
const TRIO_SHARE: f64 = 0.4;
/// The nearest a companion stands to its candidate, as a share of [`Tier::cluster_reach`].
const CLUSTER_INNER: f64 = 0.3;

/// Salts of a cell's independent draws.
const FILL: u64 = 0xf111;
const POS_X: u64 = 0x0a5e;
const POS_Z: u64 = 0x0a5f;
const CLUSTER: u64 = 0xc105;
const SIZE: u64 = 0x5123;
const SEED: u64 = 0x5eed;
const REGION: u64 = 0x7e61;
/// Salt step between the draws of a cell's members.
const MEMBER: u64 = 0x1_0000;

/// One tier of the grid: how far apart and how evenly its candidates stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tier {
    /// Blocks per cell side: the mean spacing of candidates.
    pub cell: i32,
    /// Share of cells holding a candidate in a region of average richness.
    pub fill: f64,
    /// How much richer and quieter regions differ: `0` the same fill everywhere, `1` from empty
    /// stretches to regions with a candidate in every cell.
    pub variation: f64,
    /// Size of the richer and quieter regions, in cells.
    pub region: f64,
    /// Share of candidates that bring one or two companions.
    pub cluster: f64,
    /// The farthest a companion stands from its candidate, in blocks.
    pub cluster_reach: i32,
}

/// One place where a wonder may stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    /// Block X.
    pub x: i32,
    /// Block Z.
    pub z: i32,
    /// The cell it belongs to.
    pub cell: (i32, i32),
    /// `0` the cell's candidate, `1` and `2` its companions in a cluster.
    pub member: u8,
    /// A draw in `[0, 1)` for its size, which its module scales to the kind's sizes.
    pub size: f64,
    /// Everything else random about it, its kind first, comes from here.
    pub seed: u64,
}

/// The jittered cell grid of one tier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WonderGrid {
    seed: u64,
    tier: Tier,
}

impl WonderGrid {
    /// The grid of `tier`, drawn from `seed` (the tier's own part of the world seed). Values
    /// out of range are clamped: cells of at least 16 blocks, shares in `0..=1`, regions of at
    /// least one cell, companions inside the cell size.
    pub fn new(seed: u64, tier: Tier) -> Self {
        let cell = tier.cell.max(16);
        Self {
            seed,
            tier: Tier {
                cell,
                fill: tier.fill.clamp(0.0, 1.0),
                variation: tier.variation.clamp(0.0, 1.0),
                region: tier.region.max(1.0),
                cluster: tier.cluster.clamp(0.0, 1.0),
                cluster_reach: tier.cluster_reach.clamp(1, cell),
            },
        }
    }

    /// The tier, as clamped.
    pub fn tier(&self) -> &Tier {
        &self.tier
    }

    /// The chance that cell `(cx, cz)` holds a candidate: the fill, raised or lowered by its
    /// region.
    pub fn chance(&self, cx: i32, cz: i32) -> f64 {
        let t = &self.tier;
        let region = gradient2(
            mix64(self.seed ^ REGION),
            (f64::from(cx) + 0.5) / t.region,
            (f64::from(cz) + 0.5) / t.region,
        );
        let richness = (REGION_GAIN * region).clamp(-1.0, 1.0);
        (t.fill * (1.0 + t.variation * richness)).clamp(0.0, 1.0)
    }

    /// Adds the candidates of cell `(cx, cz)` to `out`: none, one, or one with its companions.
    pub fn cell(&self, cx: i32, cz: i32, out: &mut Vec<Candidate>) {
        out.extend(self.members(cx, cz).into_iter().flatten());
    }

    /// Adds every candidate within `reach` blocks of the blocks `x0..=x1` by `z0..=z1` (a
    /// square reach: the rectangle grown by it) to `out`, cell by cell in row order, each
    /// cell's candidate before its companions. Callers pass their wonders' largest radius as
    /// `reach` to get every wonder overlapping the area.
    pub fn query(&self, [x0, z0, x1, z1]: [i32; 4], reach: i32, out: &mut Vec<Candidate>) {
        let cell = self.tier.cell;
        let (x0, z0) = (x0.saturating_sub(reach), z0.saturating_sub(reach));
        let (x1, z1) = (x1.saturating_add(reach), z1.saturating_add(reach));
        // Companions may stand outside their cell.
        let spill = if self.tier.cluster > 0.0 {
            self.tier.cluster_reach
        } else {
            0
        };
        let cells = |a: i32, b: i32| {
            a.saturating_sub(spill).div_euclid(cell)..=b.saturating_add(spill).div_euclid(cell)
        };
        let xs = cells(x0, x1);
        for cz in cells(z0, z1) {
            for cx in xs.clone() {
                out.extend(
                    self.members(cx, cz)
                        .into_iter()
                        .flatten()
                        .filter(|c| (x0..=x1).contains(&c.x) && (z0..=z1).contains(&c.z)),
                );
            }
        }
    }

    /// The candidate of cell `(cx, cz)` and its companions.
    fn members(&self, cx: i32, cz: i32) -> [Option<Candidate>; 3] {
        let mut out = [None; 3];
        let h = hash::at2(self.seed, cx, cz);
        let draw = |salt: u64| hash::unit(mix64(h ^ salt));
        if draw(FILL) >= self.chance(cx, cz) {
            return out;
        }
        let t = &self.tier;
        let cell = f64::from(t.cell);
        let first = Candidate {
            x: offset(cx, t.cell, draw(POS_X) * cell),
            z: offset(cz, t.cell, draw(POS_Z) * cell),
            cell: (cx, cz),
            member: 0,
            size: draw(SIZE),
            seed: mix64(h ^ SEED),
        };
        out[0] = Some(first);
        let cluster = draw(CLUSTER);
        if cluster >= t.cluster {
            return out;
        }
        // The same draw, rescaled, picks pairs or trios.
        let companions = if cluster < t.cluster * TRIO_SHARE {
            2
        } else {
            1
        };
        let reach = f64::from(t.cluster_reach);
        for member in 1..=companions {
            let salt = u64::from(member) * MEMBER;
            let angle = std::f64::consts::TAU * draw(salt ^ POS_X);
            let distance = reach * (CLUSTER_INNER + (1.0 - CLUSTER_INNER) * draw(salt ^ POS_Z));
            out[usize::from(member)] = Some(Candidate {
                x: shift(first.x, distance * angle.cos()),
                z: shift(first.z, distance * angle.sin()),
                member,
                size: draw(salt ^ SIZE),
                seed: mix64(h ^ salt ^ SEED),
                ..first
            });
        }
        out
    }
}

/// The block `within` blocks into cell `c` of `cell` blocks.
fn offset(c: i32, cell: i32, within: f64) -> i32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "below the cell size, an i32"
    )]
    let within = within as i32;
    c.saturating_mul(cell)
        .saturating_add(within.clamp(0, cell - 1))
}

/// `v` moved by `by` blocks (at most a cell size).
fn shift(v: i32, by: f64) -> i32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "at most a cell size, an i32"
    )]
    let by = by.round() as i32;
    v.saturating_add(by)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HIGHLIGHT: Tier = Tier {
        cell: 1024,
        fill: 0.8,
        variation: 1.0,
        region: 5.0,
        cluster: 0.12,
        cluster_reach: 300,
    };

    fn all(grid: &WonderGrid, area: [i32; 4]) -> Vec<Candidate> {
        let mut out = Vec::new();
        grid.query(area, 0, &mut out);
        out
    }

    #[test]
    fn same_seed_same_candidates_in_any_order() {
        let grid = WonderGrid::new(7, HIGHLIGHT);
        let area = [-20_000, -20_000, 19_999, 19_999];
        let whole = all(&grid, area);
        assert_eq!(whole, all(&WonderGrid::new(7, HIGHLIGHT), area));
        assert_ne!(whole, all(&WonderGrid::new(8, HIGHLIGHT), area));
        // Chunk-sized and odd tiles, asked in reverse order, find the same candidates.
        let mut tiles = Vec::new();
        for (step, from) in [(16, -2048), (700, -20_000)] {
            let mut z = from;
            while z < -from {
                let mut x = from;
                while x < -from {
                    tiles.push([
                        x,
                        z,
                        (x + step - 1).min(-from - 1),
                        (z + step - 1).min(-from - 1),
                    ]);
                    x += step;
                }
                z += step;
            }
        }
        let mut pieces = Vec::new();
        for &tile in tiles.iter().rev() {
            grid.query(tile, 0, &mut pieces);
        }
        let mut expected: Vec<_> = all(&grid, [-2048, -2048, 2047, 2047]);
        expected.extend(whole);
        let key = |c: &Candidate| (c.x, c.z, c.member, c.cell);
        pieces.sort_by_key(key);
        expected.sort_by_key(key);
        assert_eq!(pieces, expected);
    }

    #[test]
    fn query_finds_what_reaches_the_area() {
        let grid = WonderGrid::new(3, HIGHLIGHT);
        let mut near = Vec::new();
        grid.query([0, 0, 15, 15], 2000, &mut near);
        let wide = all(&grid, [-2000, -2000, 2015, 2015]);
        assert_eq!(near, wide);
        assert_ne!(near.len(), 0);
    }

    #[test]
    fn companions_stay_near_their_candidate() {
        let grid = WonderGrid::new(11, HIGHLIGHT);
        let found = all(&grid, [-40_000, -40_000, 39_999, 39_999]);
        let (mut firsts, mut clusters) = (0, 0);
        for c in &found {
            let mut cell = Vec::new();
            grid.cell(c.cell.0, c.cell.1, &mut cell);
            let first = cell[0];
            let d = f64::from(c.x - first.x).hypot(f64::from(c.z - first.z));
            match c.member {
                0 => firsts += 1,
                _ => assert!((89.0..=301.0).contains(&d), "{d}"),
            }
            clusters += usize::from(c.member == 1);
        }
        // About 12 % of candidates start a cluster.
        assert!(
            (firsts / 12..firsts / 6).contains(&clusters),
            "{clusters} of {firsts}"
        );
    }

    /// How many `gaps` fall in each `width`-block bin, the last one open.
    fn histogram(gaps: &[f64], width: f64, bins: usize) -> Vec<usize> {
        let mut out = vec![0; bins];
        for g in gaps {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "gaps are positive and small"
            )]
            let bin = ((g / width) as usize).min(bins - 1);
            out[bin] += 1;
        }
        out
    }

    /// The user's rule: highlights feel random, a walker cannot tell where the next one comes.
    /// Gaps to the nearest neighbour and between highlights met along straight walks spread
    /// wide with no peak at the cell size, and regions range from empty to rich.
    #[test]
    fn gaps_are_wide_and_irregular() {
        let grid = WonderGrid::new(42, HIGHLIGHT);
        let found = all(&grid, [-32_768, -32_768, 32_767, 32_767]);
        let distance =
            |a: &Candidate, b: &Candidate| f64::from(a.x - b.x).hypot(f64::from(a.z - b.z));
        let mut nearest: Vec<f64> = found
            .iter()
            .map(|a| {
                found
                    .iter()
                    .filter(|b| *b != a)
                    .map(|b| distance(a, b))
                    .fold(f64::INFINITY, f64::min)
            })
            .collect();
        nearest.sort_by(f64::total_cmp);
        let at = |gaps: &[f64], q: usize| gaps[gaps.len() * q / 100];
        assert!(at(&nearest, 5) < 150.0 && at(&nearest, 95) > 1000.0);
        let bins = histogram(&nearest, 128.0, 24);
        let most = *bins.iter().max().unwrap();
        assert!(bins[1024 / 128] * 2 < most, "{bins:?}");

        // Walks along every second kilometre, seeing 200 blocks to each side.
        let mut walked = Vec::new();
        for line in -16..16 {
            let z = line * 2048;
            let mut seen: Vec<i32> = found
                .iter()
                .filter(|c| (c.z - z).abs() <= 200)
                .map(|c| c.x)
                .collect();
            seen.sort_unstable();
            walked.extend(seen.windows(2).map(|w| f64::from(w[1] - w[0])));
        }
        walked.sort_by(f64::total_cmp);
        assert!(at(&walked, 10) < 300.0 && at(&walked, 90) > 4000.0);
        let bins = histogram(&walked, 256.0, 32);
        let most = *bins.iter().max().unwrap();
        assert!(bins[1024 / 256] * 10 < most * 7, "{bins:?}");

        // Blocks of 4 × 4 cells: some nearly empty, some full.
        let mut counts = Vec::new();
        for bz in -8..8 {
            for bx in -8..8 {
                let (x, z) = (bx * 4096, bz * 4096);
                counts.push(all(&grid, [x, z, x + 4095, z + 4095]).len());
            }
        }
        counts.sort_unstable();
        assert!(counts[5] <= 2 && counts[250] >= 18, "{counts:?}");
    }
    #[test]
    fn empty_and_full_tiers() {
        let none = WonderGrid::new(
            1,
            Tier {
                fill: 0.0,
                ..HIGHLIGHT
            },
        );
        assert_eq!(all(&none, [-10_000, -10_000, 10_000, 10_000]).len(), 0);
        let even = Tier {
            fill: 1.0,
            variation: 0.0,
            cluster: 0.0,
            ..HIGHLIGHT
        };
        let full = all(&WonderGrid::new(1, even), [0, 0, 10_239, 10_239]);
        assert_eq!(full.len(), 100);
        for c in &full {
            assert_eq!((c.x.div_euclid(1024), c.z.div_euclid(1024)), c.cell);
        }
    }
}
