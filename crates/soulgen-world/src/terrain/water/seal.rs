//! [`WaterSeal`]: closes the water of rivers and lakes again after the built-in carvers.

use soulgen_core::block::BlockId;
use soulgen_core::chunk::ChunkData;
use soulgen_core::hook::{Hook, Step};

use super::{BANK_BLOCKS, DRY, RING, SHORE_BLOCKS, SIDES, WaterHook, to_i32};

/// Closes the water of rivers and lakes from the caves the built-in carvers cut below it.
#[derive(Debug)]
pub(crate) struct WaterSeal {
    /// Where the water of the next chunks stands.
    hook: WaterHook,
    sea_level: i32,
    water: BlockId,
    air: BlockId,
    stone: BlockId,
}

impl WaterSeal {
    /// The seal of `hook`'s water.
    pub(crate) fn new(hook: &WaterHook) -> Self {
        Self {
            hook: hook.clone(),
            sea_level: hook.sea_level,
            water: hook.water,
            air: hook.air,
            stone: hook.stone,
        }
    }

    /// Closes the chunk's border beside the water of the next chunks, which the seal cannot
    /// see: air the carvers cut there turns to stone down to the water's bed, except above
    /// the chunk's own lower water, where the next chunk's water flows down.
    fn seal_border(&self, chunk: &mut ChunkData<'_>) {
        let columns = self.hook.water(chunk, true);
        for k in 0..256 {
            let (x, z) = (k % 16, k / 16);
            if !(x == 0 || x == 15 || z == 0 || z == 15) {
                continue;
            }
            for (dx, dz) in SIDES {
                let (nx, nz) = (to_i32(x) + dx, to_i32(z) + dz);
                if (0..16).contains(&nx) && (0..16).contains(&nz) {
                    continue;
                }
                let ring = to_i32(BANK_BLOCKS);
                let n = usize::try_from((nz + ring) * to_i32(RING) + nx + ring).unwrap_or(0);
                let c = columns[n];
                if c.top == DRY
                    || (chunk.get(x, c.top, z) == Some(self.air)
                        && self.over_water(chunk, x, c.top, z))
                {
                    continue;
                }
                let bed = c.bed.unwrap_or(c.top - SHORE_BLOCKS + 1);
                for y in bed..=c.top {
                    if chunk.get(x, y, z) == Some(self.air) {
                        chunk.set(x, y, z, self.stone);
                    }
                }
            }
        }
    }

    /// Turns the air beside the water at `(x, y, z)` of the chunk to stone; at the water's
    /// `surface` only where no lower water lies below it: there the water flows down.
    fn seal_sides(&self, chunk: &mut ChunkData<'_>, x: usize, y: i32, z: usize, surface: bool) {
        for (dx, dz) in SIDES {
            let (nx, nz) = (to_i32(x) + dx, to_i32(z) + dz);
            if let (Ok(nx), Ok(nz)) = (usize::try_from(nx), usize::try_from(nz))
                && chunk.get(nx, y, nz) == Some(self.air)
                && !(surface && self.over_water(chunk, nx, y, nz))
            {
                chunk.set(nx, y, nz, self.stone);
            }
        }
    }

    /// Whether the first block below the air at `(x, y, z)` of the chunk is water.
    fn over_water(&self, chunk: &ChunkData<'_>, x: usize, mut y: i32, z: usize) -> bool {
        while chunk.get(x, y, z) == Some(self.air) {
            y -= 1;
        }
        chunk.get(x, y, z) == Some(self.water)
    }
}

impl Hook for WaterSeal {
    fn step(&self) -> Step {
        Step::Surface
    }

    /// Walks each column down from the sky to its first solid block, layer by layer: air right
    /// below water above the sea turns to stone, and so does air beside it below its surface,
    /// and beside its surface where no lower water lies below (a bank the carvers cut); then
    /// the chunk's border beside the next chunks' water.
    fn run(&self, chunk: &mut ChunkData<'_>) {
        // Per column: Y of its water's surface, `DRY` while none was met, `DONE` once solid.
        const DONE: i32 = i32::MAX;
        if chunk.width() != 16 {
            return;
        }
        let mut surface = [DRY; 256];
        let mut left = surface.len();
        let mut started = false;
        let height = i32::try_from(chunk.height).unwrap_or(0);
        for y in (chunk.min_y..chunk.min_y + height).rev() {
            if !started {
                // The sky's layers, skipped whole (`fold` without an early exit vectorizes).
                let base = usize::try_from(y - chunk.min_y).unwrap_or(0) * 256;
                let empty = chunk
                    .blocks
                    .get(base..base + 256)
                    .is_some_and(|layer| layer.iter().fold(0, |a, &b| a | (b ^ self.air.0)) == 0);
                if empty {
                    continue;
                }
                started = true;
            }
            for (k, s) in surface.iter_mut().enumerate() {
                if *s == DONE {
                    continue;
                }
                let (x, z) = (k % 16, k / 16);
                let block = chunk.get(x, y, z);
                let done = if block == Some(self.water) {
                    if *s == DRY {
                        *s = y;
                    }
                    if y < *s || y >= self.sea_level {
                        self.seal_sides(chunk, x, y, z, y == *s);
                    }
                    // The sea's water is the aquifers'.
                    *s < self.sea_level
                } else if block == Some(self.air) {
                    if *s != DRY {
                        chunk.set(x, y, z, self.stone);
                    }
                    *s != DRY
                } else {
                    true
                };
                if done {
                    *s = DONE;
                    left -= 1;
                }
            }
            if left == 0 {
                break;
            }
        }
        self.seal_border(chunk);
    }
}
