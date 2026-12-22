//! Basalt coasts: hexagonal columns along some cold and temperate coasts, a ragged basalt bed in
//! the shallows and stepping stones out into the sea.

use soulgen_core::block::BlockId;
use soulgen_core::chunk::ChunkData;
use soulgen_noise::gradient::gradient2;
use soulgen_noise::hash::{self, mix64};

use super::super::{CONTINENTALNESS, Column, TEMPERATURE, floor, patches};
use super::{EDGE, Materials, WONDER_DEPTH};
use crate::continents::coast_blocks;

/// Above this temperature coasts get no basalt columns.
pub(super) const BASALT_WARM: f32 = 0.2;
/// How far inland basalt columns reach from the coast, blocks.
const BASALT_REACH: f64 = 28.0;
/// How high above the sea the columns of a coast stand at most, blocks.
const BASALT_HEIGHT: i32 = 24;
/// The depth of water a basalt coast's bed ends at, blocks, and how far it moves with the
/// fray of its edge: on the even slope of a sea floor one depth alone draws a ruled line.
const BASALT_DEPTH: (f64, f64) = (3.0, 4.0);
/// How far into a basalt coast its bed starts, and how far that moves with the fray.
const BASALT_BED: (f64, f64) = (0.2, 0.4);
/// Size of the tongues and gaps the edge of a basalt bed frays in, blocks (large, small).
const BASALT_FRAY_BLOCKS: (f64, f64) = (15.0, 5.0);
/// How much each hexagonal column strays from the fray around it: a block of depth either way,
/// so no edge follows a depth line.
const BASALT_FRAY_JITTER: f64 = 0.5;
/// Size of the stretches of coast with and without basalt, blocks.
const BASALT_BLOCKS: f64 = 220.0;
/// Width of a hexagonal basalt column across its flats, blocks.
const HEX_BLOCKS: f64 = 3.0;
/// Size of the clusters of basalt stepping stones, blocks.
const STONE_BLOCKS: f64 = 18.0;
/// How far the outlines of the clusters of stepping stones are warped, blocks.
const STONE_WARP: f64 = 8.0;
/// Cluster noise above which stepping stones rise, at the heart of a basalt coast and where it
/// fades (so the stones thin out there).
const STONE_THRESHOLD: (f64, f64) = (0.1, 0.35);
/// How much each hexagonal column's own height varies, in cluster noise.
const STONE_JITTER: f64 = 0.16;
/// Blocks a stepping stone rises per unit of cluster noise above the threshold; the lowest stay
/// a block under the water.
const STONE_RISE: f64 = 9.0;
/// The most blocks a stepping stone stands above the water.
const STONE_HEIGHT: i32 = 3;

impl Materials {
    /// Paints a column under the sea up to `water` with the bed of a basalt coast and its
    /// stepping stones; whether it did.
    pub(super) fn basalt_under_water(
        &self,
        chunk: &mut ChunkData<'_>,
        c: &Column,
        water: i32,
    ) -> bool {
        let depth = f64::from(water - c.top);
        if water >= self.sea_level || depth > BASALT_DEPTH.0 + BASALT_DEPTH.1 {
            return false;
        }
        let b = self.basalt_coast(c);
        if b <= 0.0 || !self.basalt_bed(c.x, c.z, depth, b) {
            return false;
        }
        self.cover(chunk, c, c.top, 2, |_| self.blocks.basalt);
        if let Some(target) = self.stepping_stone(c.x, c.z, water, b) {
            let h = self.cell(c);
            for y in c.top + 1..=target {
                let here = chunk.get(c.lx, y, c.lz);
                if here == Some(self.blocks.water) || here == Some(self.blocks.air) {
                    chunk.set(c.lx, y, c.lz, self.column_top(h, y == target));
                }
            }
        }
        true
    }

    /// How much dry column `c` lies on a basalt coast, `0..=1`: fading inland.
    pub(super) fn basalt_coast(&self, c: &Column) -> f64 {
        if self.basalt > 1.0 || c.top - self.sea_level > BASALT_HEIGHT {
            return 0.0;
        }
        let inland = coast_blocks(f64::from(c.fields[CONTINENTALNESS]));
        if inland > BASALT_REACH {
            return 0.0;
        }
        self.basalt_coast_stretch(c)
            .min(1.0 - inland / BASALT_REACH)
    }

    /// How much column `c` lies in a stretch of basalt coast, `0..=1`, fading at its ends.
    fn basalt_coast_stretch(&self, c: &Column) -> f64 {
        if self.basalt > 1.0 || c.fields[TEMPERATURE] >= BASALT_WARM {
            return 0.0;
        }
        let [broad, detail, ..] = self.seeds.basalt;
        let n = Self::region(&[broad, detail], c.x, c.z, BASALT_BLOCKS);
        ((n - self.basalt) / EDGE).clamp(0.0, 1.0)
    }

    /// Basalt columns on dry column `c`, `b` into a basalt coast: each hexagonal column its own
    /// height near the sea, tuff and moss where they fade inland.
    pub(super) fn dry_basalt(&self, chunk: &mut ChunkData<'_>, c: &Column, b: f64) {
        let h = self.cell(c);
        let blocks = &self.blocks;
        if b < 0.35 {
            let fringe = if h & 0x100 == 0 {
                blocks.moss
            } else {
                blocks.tuff
            };
            self.cover(chunk, c, c.top, 1, |_| fringe);
            return;
        }
        let rise = if b > 0.6 {
            i32::try_from(h % 3).unwrap_or(0)
        } else {
            0
        };
        self.cover(chunk, c, c.top, WONDER_DEPTH, |d| {
            self.column_top(h, d == 0 && rise == 0)
        });
        for y in c.top + 1..=c.top + rise {
            if chunk.get(c.lx, y, c.lz) != Some(blocks.air) {
                break;
            }
            chunk.set(c.lx, y, c.lz, self.column_top(h, y == c.top + rise));
        }
    }

    /// Whether the bed `depth` blocks under the sea at block `(x, z)`, `b` into a basalt coast,
    /// is basalt: down to about [`BASALT_DEPTH`], the edge frayed in tongues, gaps and single
    /// hexagonal columns.
    fn basalt_bed(&self, x: i32, z: i32, depth: f64, b: f64) -> bool {
        let [_, _, cells, stones] = self.seeds.basalt;
        let (fx, fz) = (f64::from(x), f64::from(z));
        let (large, small) = BASALT_FRAY_BLOCKS;
        let (q, r) = hex(x, z);
        let jitter = hash::unit(mix64(!hash::at2(cells, q, r))) - 0.5;
        let fray = 0.65 * gradient2(mix64(stones ^ 3), fx / large, fz / large)
            + 0.35 * gradient2(mix64(stones ^ 4), fx / small, fz / small)
            + BASALT_FRAY_JITTER * jitter;
        depth <= BASALT_DEPTH.0 + BASALT_DEPTH.1 * fray && b > BASALT_BED.0 - BASALT_BED.1 * fray
    }

    /// The top of the basalt stepping stone at block `(x, z)` in shallow water up to `water`,
    /// `b` into a basalt coast; `None` where the water stays open. The stones gather
    /// in clusters with warped, ragged outlines that thin out where the coast fades: just under
    /// or flush with the water at their edges, each hexagonal column its own height, the cores
    /// standing up to [`STONE_HEIGHT`] blocks out of the water.
    fn stepping_stone(&self, x: i32, z: i32, water: i32, b: f64) -> Option<i32> {
        let [_, _, cells, stones] = self.seeds.basalt;
        let (x0, z0) = (f64::from(x) / STONE_BLOCKS, f64::from(z) / STONE_BLOCKS);
        let warp = STONE_WARP / STONE_BLOCKS;
        let (x0, z0) = (
            x0 + warp * gradient2(mix64(stones ^ 1), x0 * 2.0, z0 * 2.0),
            z0 + warp * gradient2(mix64(stones ^ 2), x0 * 2.0, z0 * 2.0),
        );
        let cluster = patches::BROAD * gradient2(stones, x0, z0)
            + (1.0 - patches::BROAD)
                * gradient2(mix64(stones), x0 * patches::DETAIL, z0 * patches::DETAIL);
        let (q, r) = hex(x, z);
        let jitter = hash::unit(mix64(hash::at2(cells, q, r))) - 0.5;
        let threshold = STONE_THRESHOLD.1 + (STONE_THRESHOLD.0 - STONE_THRESHOLD.1) * b;
        let above = cluster + jitter * STONE_JITTER - threshold;
        (above > 0.0).then(|| water + floor(above * STONE_RISE).min(STONE_HEIGHT + 1) - 1)
    }

    /// The block of a basalt column with hash `h`: smooth basalt on top of some.
    pub(super) fn column_top(&self, h: u64, top: bool) -> BlockId {
        if top && h & 0x30 == 0 {
            self.blocks.smooth_basalt
        } else {
            self.blocks.basalt
        }
    }

    /// The hash of the hexagonal basalt column holding column `c`.
    pub(super) fn cell(&self, c: &Column) -> u64 {
        let (q, r) = hex(c.x, c.z);
        hash::at2(self.seeds.basalt[2], q, r)
    }
}

/// The axial coordinates of the cell of a hexagonal grid ([`HEX_BLOCKS`] across its flats)
/// holding block `(x, z)`.
fn hex(x: i32, z: i32) -> (i32, i32) {
    let size = HEX_BLOCKS / 3.0_f64.sqrt();
    let (x, z) = (f64::from(x) + 0.5, f64::from(z) + 0.5);
    let q = (3.0_f64.sqrt() / 3.0 * x - z / 3.0) / size;
    let r = (2.0 / 3.0 * z) / size;
    let s = -q - r;
    let round = |v: f64| floor(v + 0.5);
    let (mut rq, mut rr, rs) = (round(q), round(r), round(s));
    let (dq, dr, ds) = (
        (f64::from(rq) - q).abs(),
        (f64::from(rr) - r).abs(),
        (f64::from(rs) - s).abs(),
    );
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    (rq, rr)
}

#[cfg(test)]
mod tests {
    use soulgen_core::seed::WorldSeed;

    use super::super::MaterialsConfig;
    use super::*;

    #[test]
    fn hex_cells_are_about_three_blocks_across() {
        let mut cells = Vec::new();
        for z in 0..30 {
            for x in 0..30 {
                cells.push(hex(x, z));
            }
        }
        cells.sort_unstable();
        cells.dedup();
        // 900 blocks over cells of about 7.8 blocks (a hexagon 3 across its flats).
        assert!((100..130).contains(&cells.len()), "{}", cells.len());
    }

    fn materials() -> Materials {
        let names = soulgen_core::headless::Names::default();
        Materials::new(
            MaterialsConfig::default(),
            1.0,
            WorldSeed::new(7),
            &names,
            None,
            63,
        )
        .unwrap()
        .unwrap()
    }

    #[test]
    fn basalt_beds_end_ragged_on_an_even_sea_floor() {
        let materials = materials();
        // A floor falling one block every three along z: its depth lines run dead straight.
        let bed = |x: i32, z: i32| {
            (0..32).contains(&z) && materials.basalt_bed(x, z, f64::from(1 + z / 3), 1.0)
        };
        let basalt: u32 = (0..512)
            .map(|x| (0..32).map(|z| u32::from(bed(x, z))).sum::<u32>())
            .sum();
        assert!((6..12).contains(&(basalt / 512)), "{basalt}");
        for z in 1..32 {
            let mut run = 0;
            for x in 0..512 {
                run = if bed(x, z - 1) && !bed(x, z) {
                    run + 1
                } else {
                    0
                };
                assert!(run < 20, "a straight edge at {x} {z}");
            }
        }
    }

    #[test]
    fn stepping_stones_vary_in_height_and_leave_open_water() {
        let materials = materials();
        // Tops at the heart of a basalt coast in water up to 62: open water, a block under the
        // water, flush, 1, 2 and 3 blocks above it.
        let mut tops = [0_u32; 6];
        for z in 0..256 {
            for x in 0..256 {
                let top = materials
                    .stepping_stone(x, z, 62, 1.0)
                    .map_or(-2, |t| t - 62);
                tops[usize::try_from(top + 2).unwrap()] += 1;
            }
        }
        let stones: u32 = tops[1..].iter().sum();
        assert!(
            (0.2..0.6).contains(&(f64::from(stones) / 65536.0)),
            "{tops:?}"
        );
        assert!(tops[1..].iter().all(|&n| n > 0), "{tops:?}");
        assert!(tops[1..].iter().all(|&n| n * 2 < stones), "{tops:?}");
        // A few stand tall.
        assert!(tops[5] * 8 < stones, "{tops:?}");
    }
}
