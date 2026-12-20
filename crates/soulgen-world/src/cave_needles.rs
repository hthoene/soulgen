//! [`CaveNeedles`]: no rock needles in caves. Where a cave's air is deep around a corner of the
//! host's density cells and the rock reaches that corner alone (a Vanilla pillar inside a
//! province's hall, a cavern's air), the interpolation leaves a free-standing column one to three
//! blocks wide and dozens high. Such a column is taken out where it stands free for
//! [`MIN_HEIGHT`] blocks or more, replaced by the air, water or lava around it; its foot and its
//! top stay as short stubs on the floor and the ceiling, natural columns of pointed dripstone and
//! anything not natural rock stay.
//!
//! It runs before the other cave hooks (no needle is lined, dressed or watered), on the 3×3
//! chunks around a chunk: it reads the columns around each cell corner whose rock reaches the
//! chunk, writes only the chunk's own blocks, and leaves structure pieces alone.

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::hook::{Hook, Step};

use crate::flora::blocks::block;

/// Blocks between the corners of the host's density cells along X and Z (Vanilla's
/// `size_horizontal` 1): every rock the interpolation leaves standing alone holds one.
const CELL: usize = 4;
/// Layers a column must stand free to be a needle rather than a stalagmite or a stub.
const MIN_HEIGHT: i32 = 8;
/// Natural rock a needle is made of: the stones, the ores and the linings' materials.
const ROCK: [&str; 49] = [
    "stone",
    "deepslate",
    "granite",
    "diorite",
    "andesite",
    "tuff",
    "calcite",
    "dripstone_block",
    "gravel",
    "dirt",
    "coarse_dirt",
    "clay",
    "sand",
    "sandstone",
    "smooth_sandstone",
    "red_sand",
    "red_sandstone",
    "terracotta",
    "orange_terracotta",
    "red_terracotta",
    "yellow_terracotta",
    "white_terracotta",
    "brown_terracotta",
    "light_gray_terracotta",
    "basalt",
    "smooth_basalt",
    "blackstone",
    "magma_block",
    "moss_block",
    "mud",
    "infested_stone",
    "infested_deepslate",
    "raw_iron_block",
    "raw_copper_block",
    "coal_ore",
    "iron_ore",
    "copper_ore",
    "gold_ore",
    "redstone_ore",
    "lapis_ore",
    "diamond_ore",
    "emerald_ore",
    "deepslate_coal_ore",
    "deepslate_iron_ore",
    "deepslate_copper_ore",
    "deepslate_gold_ore",
    "deepslate_redstone_ore",
    "deepslate_lapis_ore",
    "deepslate_diamond_ore",
];
/// The sides of glow lichen, which features hang on a needle's faces.
const LICHEN_SIDES: [&str; 6] = ["down", "east", "north", "south", "up", "west"];

/// Takes out the rock needles of a chunk's caves.
#[derive(Debug)]
pub(crate) struct CaveNeedles {
    air: BlockId,
    cave_air: BlockId,
    water: BlockId,
    lava: BlockId,
    /// [`ROCK`], sorted.
    rock: Vec<u32>,
    /// Every state of glow lichen, sorted: what features hang on a needle.
    lichen: Vec<u32>,
}

impl CaveNeedles {
    /// The hook, with its blocks from `resolver`.
    pub(crate) fn new(resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| block(resolver, name, properties);
        let mut rock = ROCK
            .iter()
            .map(|name| b(name, "").map(|id| id.0))
            .collect::<soulgen_core::Result<Vec<_>>>()?;
        rock.sort_unstable();
        let mut lichen = Vec::new();
        for bits in 0..1u32 << (LICHEN_SIDES.len() + 1) {
            let mut properties: Vec<String> = LICHEN_SIDES
                .iter()
                .enumerate()
                .map(|(i, side)| format!("{side}={}", (bits >> i) & 1 == 1))
                .collect();
            properties.insert(
                5,
                format!("waterlogged={}", (bits >> LICHEN_SIDES.len()) & 1 == 1),
            );
            lichen.push(b("glow_lichen", &properties.join(","))?.0);
        }
        lichen.sort_unstable();
        Ok(Self {
            air: b("air", "")?,
            cave_air: b("cave_air", "")?,
            water: b("water", "level=0")?,
            lava: b("lava", "level=0")?,
            rock,
            lichen,
        })
    }

    fn is(set: &[u32], b: Option<BlockId>) -> bool {
        b.is_some_and(|b| set.binary_search(&b.0).is_ok())
    }

    /// Whether layer `y` of the column of cell corner `(x, z)` (area indices, at least 2 from
    /// its sides) holds rock standing free: rock only within one block of the corner (the
    /// corner itself may be gone already, taken out from a neighbouring chunk), none of it
    /// touching rock farther out.
    fn free(&self, chunk: &ChunkData<'_>, x: usize, y: i32, z: usize) -> bool {
        let mut rock = false;
        for (dx, dz) in CORE {
            let (cx, cz) = (x.wrapping_add_signed(dx), z.wrapping_add_signed(dz));
            if !Self::is(&self.rock, chunk.get(cx, y, cz)) {
                continue;
            }
            rock = true;
            // The core block's neighbours outside the core.
            for (ox, oz) in [(dx, 0), (0, dz)] {
                if ox == 0 && oz == 0 {
                    continue;
                }
                let out = chunk.get(cx.wrapping_add_signed(ox), y, cz.wrapping_add_signed(oz));
                if Self::is(&self.rock, out) {
                    return false;
                }
            }
        }
        rock
    }

    /// What fills layer `y` around corner `(x, z)`, judged two blocks off: water or lava
    /// where a needle stands in a lake, else its air (cave air where none is open to the sky).
    fn around(&self, chunk: &ChunkData<'_>, x: usize, y: i32, z: usize) -> BlockId {
        let ring = [(2, 0), (-2, 0), (0, 2), (0, -2)]
            .map(|(dx, dz)| chunk.get(x.wrapping_add_signed(dx), y, z.wrapping_add_signed(dz)));
        [self.water, self.lava, self.air]
            .into_iter()
            .find(|b| ring.contains(&Some(*b)))
            .unwrap_or(self.cave_air)
    }

    /// Takes out the needle of layers `y0..y1` at corner `(x, z)`: its rock and the lichen on
    /// it, where they lie in the chunk's columns `lo..hi`, unless a structure piece reaches it.
    fn clear(&self, chunk: &mut ChunkData<'_>, (x, z): (usize, usize), (y0, y1): (i32, i32)) {
        let w = chunk.width();
        let (lo, hi) = (w / 2 - 8, w / 2 + 8);
        let r = i32::try_from(chunk.radius).unwrap_or(0);
        let corner = |v: usize, origin: i32| origin + i32::try_from(v).unwrap_or(0);
        let (ax, az) = (
            corner(x, (chunk.pos.x - r) * 16),
            corner(z, (chunk.pos.z - r) * 16),
        );
        let built = chunk.structures.iter().any(|b| {
            b.min[0] <= ax + 1
                && b.max[0] >= ax - 1
                && b.min[2] <= az + 1
                && b.max[2] >= az - 1
                && b.min[1] < y1
                && b.max[1] >= y0
        });
        if built {
            return;
        }
        for y in y0..y1 {
            let fill = self.around(chunk, x, y, z);
            for (dx, dz) in CORE {
                let (cx, cz) = (x.wrapping_add_signed(dx), z.wrapping_add_signed(dz));
                if !((lo..hi).contains(&cx) && (lo..hi).contains(&cz)) {
                    continue;
                }
                let here = chunk.get(cx, y, cz);
                if Self::is(&self.rock, here) || Self::is(&self.lichen, here) {
                    chunk.set(cx, y, cz, fill);
                }
            }
        }
    }
}

/// A corner and the eight blocks around it.
const CORE: [(isize, isize); 9] = [
    (0, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

impl Hook for CaveNeedles {
    fn step(&self) -> Step {
        Step::Populate
    }

    /// Walks the columns of the cell corners whose core reaches the chunk (its own and those
    /// one block beyond its east and south sides) and takes out each run of free layers
    /// [`MIN_HEIGHT`] or more high.
    fn run(&self, chunk: &mut ChunkData<'_>) {
        let w = chunk.width();
        if w < 48 {
            return;
        }
        let lo = w / 2 - 8;
        let top = chunk.min_y + i32::try_from(chunk.height).unwrap_or(0);
        for z in (lo..=lo + 16).step_by(CELL) {
            for x in (lo..=lo + 16).step_by(CELL) {
                let mut start = None;
                for y in chunk.min_y..=top {
                    let free = y < top && self.free(chunk, x, y, z);
                    match (free, start) {
                        (true, None) => start = Some(y),
                        (false, Some(y0)) => {
                            if y - y0 >= MIN_HEIGHT {
                                self.clear(chunk, (x, z), (y0, y));
                            }
                            start = None;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use soulgen_core::headless::{Names, OwnedChunk, populate};
    use soulgen_core::pipeline::Pipeline;
    use soulgen_core::pos::ChunkPos;

    use super::*;

    #[test]
    fn needles_go_wide_columns_and_stubs_stay() {
        let names = Names::default();
        let stone = names.block_id("minecraft:stone").0;
        let air = names.block_id("minecraft:air").0;
        let mut pipeline = Pipeline::default();
        pipeline.add_hook(Box::new(CaveNeedles::new(&names).unwrap()));
        let mut chunks = BTreeMap::new();
        for cz in -1..=1 {
            for cx in -1..=1 {
                let pos = ChunkPos { x: cx, z: cz };
                let mut chunk = OwnedChunk::new(pos, 0, 64, air, 0);
                // Floor below Y 8, ceiling from Y 56.
                for (i, b) in chunk.blocks.iter_mut().enumerate() {
                    let y = i / 256;
                    if !(8..56).contains(&y) {
                        *b = stone;
                    }
                }
                chunks.insert(pos, chunk);
            }
        }
        let centre = ChunkPos { x: 0, z: 0 };
        let at = |x: usize, y: usize, z: usize| (y * 16 + z) * 16 + x;
        {
            let chunk = chunks.get_mut(&centre).unwrap();
            for y in 8..56 {
                // A needle one block wide at corner (4, 4), on the chunk's side at (0, 8) and
                // a column 5 wide around (12, 12).
                chunk.blocks[at(4, y, 4)] = stone;
                chunk.blocks[at(0, y, 8)] = stone;
                // The rest of a needle whose corner (16, 4) the east chunk took out already.
                chunk.blocks[at(15, y, 4)] = stone;
                for z in 10..15 {
                    for x in 10..15 {
                        chunk.blocks[at(x, y, z)] = stone;
                    }
                }
            }
        }
        // The needle's other half in the west chunk.
        for y in 8..56 {
            chunks.get_mut(&ChunkPos { x: -1, z: 0 }).unwrap().blocks[at(15, y, 8)] = stone;
        }
        populate(&pipeline, &mut chunks, centre, &[]);
        let chunk = &chunks[&centre];
        // Gone where they stand free; the floor, the ceiling and the wide column stay.
        assert!((8..56).all(|y| chunk.blocks[at(4, y, 4)] == air));
        assert!((8..56).all(|y| chunk.blocks[at(0, y, 8)] == air));
        assert!((8..56).all(|y| chunk.blocks[at(15, y, 4)] == air));
        assert!((8..56).all(|y| chunk.blocks[at(12, y, 12)] == stone));
        assert_eq!(chunk.blocks[at(4, 7, 4)], stone);
        assert_eq!(chunk.blocks[at(4, 56, 4)], stone);
    }
}
