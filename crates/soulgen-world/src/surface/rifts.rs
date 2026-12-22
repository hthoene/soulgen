//! Flooded rifts: where the built-in carvers cut a ravine or a cave open in low land by the
//! coast, the sea's level fills it, and it looks like a river that ends in the middle of the
//! beach. The ground closes over such water before anything is painted, so only planned rivers,
//! lakes and pools show water there. Rifts higher up and dry ones stay.

use soulgen_core::block::BlockId;
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::scratch::LATTICE_FIELDS;

use super::{
    COLUMNS, CONTINENTALNESS, HEIGHT, NONE, RIVER, SIDE, SurfaceHook, WATER_LEVEL, floor,
    interpolate, to_i32,
};
use crate::continents::coast_blocks;

/// How high above the sea the land may lie, and how far inland, blocks.
const LOW_BLOCKS: f32 = 7.0;
const COAST_BLOCKS: f64 = 160.0;
/// How far the ground is cut below the model's before its water counts as a rift's, blocks.
const CUT_BLOCKS: f32 = 2.0;
/// Thickness of the ground over the water, from its surface down, blocks.
const ROOF_BLOCKS: i32 = 5;
/// Blocks of soil the closed ground takes from the land beside it.
const SOIL_BLOCKS: i32 = 3;

impl SurfaceHook {
    /// Closes the rifts of the chunk whose ground lies at `tops` under the water at `wet`, and
    /// updates both.
    pub(super) fn close_rifts(
        &self,
        chunk: &mut ChunkData<'_>,
        lattice: &[[f32; LATTICE_FIELDS]; SIDE * SIDE],
        tops: &mut [i32; COLUMNS],
        wet: &mut [i32; COLUMNS],
    ) {
        let surface = self.sea_level - 1;
        if !self.config.close_flooded_rifts || !wet.contains(&surface) {
            return;
        }
        let sea = crate::as_f32(self.sea_level);
        let mut rifts = [NONE; COLUMNS];
        for (k, rift) in rifts.iter_mut().enumerate() {
            if wet[k] != surface {
                continue;
            }
            let fields = interpolate(lattice, k % 16, k / 16);
            let height = fields[HEIGHT];
            if fields[WATER_LEVEL] < sea + 0.5
                && (height > sea - 1.0 && height < sea + LOW_BLOCKS)
                && crate::as_f32(tops[k] + 1) < height - CUT_BLOCKS
                && coast_blocks(f64::from(fields[CONTINENTALNESS])) < COAST_BLOCKS
                && (fields[RIVER] <= 0.0 || !self.in_channel(chunk, k))
            {
                *rift = floor(f64::from(height).ceil()) - 1;
            }
        }
        for k in 0..COLUMNS {
            let top = rifts[k];
            if top == NONE {
                continue;
            }
            let (x, z) = (k % 16, k / 16);
            let soil = self.soil_beside(chunk, tops, &rifts, (x, z));
            let bottom = (surface - ROOF_BLOCKS + 1).max(tops[k] + 1);
            for y in bottom..=top {
                let depth = top - y;
                // Loose ground rests on rock.
                let block = usize::try_from(depth)
                    .ok()
                    .filter(|_| y > bottom)
                    .and_then(|d| soil.get(d))
                    .copied();
                chunk.set(x, y, z, block.unwrap_or(self.blocks.stone));
            }
            tops[k] = top;
            wet[k] = NONE;
        }
    }

    /// Whether column `k` of the chunk lies in a river's channel, however narrow: the lattice
    /// only hints at those, the model knows them exactly.
    fn in_channel(&self, chunk: &ChunkData<'_>, k: usize) -> bool {
        let at = [
            chunk.pos.x * 16 + to_i32(k % 16),
            chunk.pos.z * 16 + to_i32(k / 16),
        ];
        let mut column = [ColumnSample::default()];
        let fields = FieldSet::of(&[Field::Height, Field::River]);
        self.model.sample(&[at], fields, &mut column);
        column[0].river >= 1.0 || column[0].height <= crate::as_f32(self.sea_level - 1)
    }

    /// The top blocks of the nearest column of dry land beside `(x, z)` in the chunk, from its
    /// top down: grass on dirt without one.
    fn soil_beside(
        &self,
        chunk: &ChunkData<'_>,
        tops: &[i32; COLUMNS],
        rifts: &[i32; COLUMNS],
        (x, z): (usize, usize),
    ) -> [BlockId; SOIL_BLOCKS as usize] {
        let distance = |k: usize| {
            let (dx, dz) = (to_i32(k % 16) - to_i32(x), to_i32(k / 16) - to_i32(z));
            dx * dx + dz * dz
        };
        let beside = (0..COLUMNS)
            .filter(|&k| rifts[k] == NONE && tops[k] >= self.sea_level - 1)
            .min_by_key(|&k| distance(k));
        let mut soil = [self.blocks.dirt; SOIL_BLOCKS as usize];
        soil[0] = self.blocks.grass;
        let Some(k) = beside else {
            return soil;
        };
        for (d, block) in (0..).zip(&mut soil) {
            if let Some(b) = chunk.get(k % 16, tops[k] - d, k / 16)
                && b != self.blocks.air
                && b != self.blocks.water
            {
                *block = b;
            }
        }
        soil
    }
}
