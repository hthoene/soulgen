//! The forest floor: stumps of the forest's own wood, with moss or a mushroom on top, and
//! patches of moss in old and wet forests. Placed like tree parts (logs and decorations by the
//! canvas' layers), so they meet trees the same way in any order, and kept off the clearings of
//! rock features.

use soulgen_core::Result;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::Lobes;
use soulgen_noise::hash::{self, mix64};

use super::ForestFloorOptions;
use crate::flora::blocks::block;
use crate::flora::shape::{PATCH_SWING, Rng, f, round};

/// How far a chunk's forest floor reaches beyond the chunk.
pub(super) const REACH: i32 = 4;
/// How far stumps and moss keep from a clearing.
const MARGIN: i32 = 2;

/// Stump wood by biome.
const WOODS: [(&str, &[&str]); 9] = [
    ("oak", &["forest", "flower_forest", "swamp"]),
    ("birch", &["birch_forest", "old_growth_birch_forest"]),
    (
        "spruce",
        &[
            "taiga",
            "snowy_taiga",
            "old_growth_pine_taiga",
            "old_growth_spruce_taiga",
            "grove",
            "windswept_forest",
        ],
    ),
    ("dark_oak", &["dark_forest"]),
    ("jungle", &["jungle", "sparse_jungle", "bamboo_jungle"]),
    ("acacia", &["savanna", "savanna_plateau"]),
    ("cherry", &["cherry_grove"]),
    ("pale_oak", &["pale_garden"]),
    ("poplar", &["dappled_forest"]),
];

/// Biomes with mossy patches; the pale garden's moss is pale.
const MOSSY: [&str; 6] = [
    "old_growth_pine_taiga",
    "old_growth_spruce_taiga",
    "dark_forest",
    "jungle",
    "bamboo_jungle",
    "pale_garden",
];

const NONE: u8 = u8::MAX;
/// Salts of the two kinds of draws.
const STUMP: u64 = 0x57;
const MOSS: u64 = 0x4d;
/// [`Floor::moss_of`]: green or pale moss.
const GREEN: u8 = 1;
const PALE: u8 = 2;

/// The forest floor of a world.
#[derive(Debug)]
pub(super) struct Floor {
    seed: u64,
    stumps: f64,
    moss: f64,
    /// Logs along X, Y and Z of each wood in [`WOODS`].
    logs: Vec<[BlockId; 3]>,
    /// Per biome id: index into `logs`, or [`NONE`].
    wood_of: Vec<u8>,
    /// Per biome id: [`GREEN`], [`PALE`] or 0.
    moss_of: Vec<u8>,
    moss_carpet: BlockId,
    pale_moss_carpet: BlockId,
    mushrooms: [BlockId; 2],
}

/// Sets `table[id] = value`, growing the table.
fn set(table: &mut Vec<u8>, id: u32, value: u8, empty: u8) {
    let i = id as usize;
    if table.len() <= i {
        table.resize(i + 1, empty);
    }
    if let Some(slot) = table.get_mut(i) {
        *slot = value;
    }
}

impl Floor {
    pub(super) fn new(
        options: &ForestFloorOptions,
        resolver: &dyn Resolver,
        seed: u64,
    ) -> Result<Self> {
        let biome = |name: &str| resolver.biome(&format!("minecraft:{name}")).map(|b| b.0);
        let mut logs = Vec::new();
        let mut wood_of = Vec::new();
        for (i, (wood, biomes)) in WOODS.iter().enumerate() {
            let name = format!("{wood}_log");
            logs.push([
                block(resolver, &name, "axis=x")?,
                block(resolver, &name, "axis=y")?,
                block(resolver, &name, "axis=z")?,
            ]);
            for b in *biomes {
                set(
                    &mut wood_of,
                    biome(b)?,
                    u8::try_from(i).unwrap_or(NONE),
                    NONE,
                );
            }
        }
        let mut moss_of = Vec::new();
        for name in MOSSY {
            let kind = if name == "pale_garden" { PALE } else { GREEN };
            set(&mut moss_of, biome(name)?, kind, 0);
        }
        Ok(Self {
            seed,
            stumps: options.stumps,
            moss: options.moss,
            logs,
            wood_of,
            moss_of,
            moss_carpet: block(resolver, "moss_carpet", "")?,
            pale_moss_carpet: block(resolver, "pale_moss_carpet", "")?,
            mushrooms: [
                block(resolver, "red_mushroom", "")?,
                block(resolver, "brown_mushroom", "")?,
            ],
        })
    }

    /// Grows the forest floor of chunk `(cx, cz)`.
    pub(super) fn grow(&self, c: &mut Canvas<'_, '_>, cx: i32, cz: i32) {
        let base = hash::at2(self.seed, cx, cz);
        for (count, salt) in [(self.stumps, STUMP), (self.moss, MOSS)] {
            // `count` per chunk: whole draws, and one more with the fraction as its chance.
            for i in 0..4_u32 {
                let chance = count - f64::from(i);
                let h = mix64(base ^ (salt << 8) ^ u64::from(i));
                if chance <= 0.0 || hash::unit(mix64(h ^ 0xc4a)) >= chance {
                    continue;
                }
                let x = cx * 16 + i32::try_from(h % 16).unwrap_or(0);
                let z = cz * 16 + i32::try_from((h >> 8) % 16).unwrap_or(0);
                if c.cleared(x, z, MARGIN + REACH) {
                    continue;
                }
                let Some((y, Spot::Soil)) = top(c, x, z) else {
                    continue;
                };
                let Some(biome) = c.biome(x, y + 1, z) else {
                    continue;
                };
                let mut rng = Rng::new(h);
                if salt == STUMP {
                    self.stump(c, [x, y, z], biome, &mut rng);
                } else {
                    self.patch(c, [x, y, z], biome, &mut rng);
                }
            }
        }
    }

    fn stump(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], biome: u32, rng: &mut Rng) {
        let Some(wood) = self
            .wood_of
            .get(biome as usize)
            .and_then(|&i| self.logs.get(usize::from(i)))
        else {
            return;
        };
        let height = if rng.chance(0.6) { 1 } else { rng.int(2, 3) };
        for dy in 1..=height {
            c.place(x, y + dy, z, wood[1], Layer::Log);
        }
        // Roots spreading at the foot of taller stumps.
        if height > 1 {
            for (dx, dz, axis) in [(1, 0, 0), (-1, 0, 0), (0, 1, 2), (0, -1, 2)] {
                if rng.chance(0.45) && c.spot(x + dx, y, z + dz).is_ground() {
                    c.place(x + dx, y + 1, z + dz, wood[axis], Layer::Log);
                }
            }
        }
        let pale = self.moss_of.get(biome as usize) == Some(&PALE);
        let roll = rng.unit();
        let on_top = if roll < 0.4 {
            Some(if pale {
                self.pale_moss_carpet
            } else {
                self.moss_carpet
            })
        } else if roll < 0.6 {
            Some(self.mushrooms[rng.below(2)])
        } else {
            None
        };
        if let Some(block) = on_top {
            c.place(x, y + height + 1, z, block, Layer::Decor);
        }
    }

    fn patch(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], biome: u32, rng: &mut Rng) {
        let carpet = match self.moss_of.get(biome as usize) {
            Some(&GREEN) => self.moss_carpet,
            Some(&PALE) => self.pale_moss_carpet,
            _ => return,
        };
        let radius = rng.range(1.5, f(REACH) - 0.5);
        let r = round(radius);
        let lobes = Lobes::new(hash::at2(self.seed ^ 0x10be, x, z), 2, 4);
        for dz in -r..=r {
            for dx in -r..=r {
                let (fx, fz) = (f(dx), f(dz));
                let shrink = 1.0 - PATCH_SWING * (0.5 + 0.5 * lobes.towards(fx, fz));
                let edge = fx.hypot(fz) / (radius * shrink);
                let draw = hash::unit(hash::at2(self.seed ^ 0x305, x + dx, z + dz));
                if edge > 1.0 || draw > 1.15 - edge {
                    continue;
                }
                if let Some((g, Spot::Soil)) = c.ground(x + dx, z + dz, y + 3, y - 3) {
                    c.place(x + dx, g + 1, z + dz, carpet, Layer::Decor);
                }
            }
        }
    }
}

/// The top ground of column `(x, z)` with its spot, passing air, plants and trees.
pub(super) fn top(c: &Canvas<'_, '_>, x: i32, z: i32) -> Option<(i32, Spot)> {
    let (min_y, max_y) = c.y_range();
    let mut y = max_y;
    while y - 4 > min_y && c.spot(x, y - 4, z) == Spot::Air {
        y -= 4;
    }
    c.ground(x, z, y, min_y)
}
