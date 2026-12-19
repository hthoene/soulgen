//! Cliffs dressed in green: hanging gardens and lush cave mouths.
//!
//! - **Hanging gardens**: on cliffs in humid biomes and above water, in patches across the
//!   world, curtains of vines hang down the faces, moss grows over the rock, glow berries hang
//!   from overhangs and openings and azaleas stand on the ledges.
//! - **Lush cave mouths**: where a lush cave lies under a cliff or opens to the surface, the
//!   face and its foot turn to moss, with azaleas, dripleaves and glow berries.
//!
//! A cliff face is the side of a column rising at least `min_height` blocks above its
//! neighbour. Each chunk dresses the faces of its own columns from the ground it reads (passing
//! plants and trees, which do not change it), and keeps off the clearings of rock features, so
//! it meets trees and rocks the same way in any order: what it places are decorations and moss
//! by the canvas' layers.

use soulgen_core::Result;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::gradient2;
use soulgen_noise::hash::{self, mix64};

use super::palette::{Palettes, at3};
use crate::flora::blocks::{Decor, block};

soulgen_config::options! {
    /// Hanging gardens and lush cave mouths: cliff faces dressed with vines, moss, azaleas,
    /// dripleaves and glow berries.
    pub struct CliffsOptions {
        /// Whether cliffs get dressed at all.
        pub enabled: bool = true;
        /// Share of the cliffs in humid biomes or above water that grow a hanging garden,
        /// `0..=1`, in patches of a few hundred blocks.
        pub hanging_gardens: f64 = 0.35, 0.0..=1.0;
        /// Whether the faces and feet of cliffs over lush caves turn to moss, with azaleas,
        /// dripleaves and glow berries.
        pub lush_cave_mouths: bool = true;
        /// The lowest face that gets dressed, in blocks.
        pub min_height: i32 = 4, 2..=32;
    }
}

/// How far around a face's foot water makes it wet, in blocks.
const WET_REACH: i32 = 3;
/// Columns read beyond the chunk on each side: the neighbours of its columns and the water
/// around them.
const BORDER: i32 = WET_REACH + 1;
const SIDE: i32 = 16 + 2 * BORDER;
const COLUMNS: usize = (SIDE * SIDE) as usize;
/// How far faces keep from the clearings of rock features.
const CLEARING_MARGIN: i32 = 2;
/// Wavelength of the patches of hanging gardens, in blocks.
const PATCH_WAVE: f64 = 170.0;
/// The longest curtain of vines, in blocks.
const LONGEST_VINES: i32 = 24;
/// The index of grass in [`MOSSABLE`].
const GRASS: usize = 5;
/// The age of glow berry vines that stopped growing.
const GROWN: &str = "25";

/// The four sides of a column, in X and Z, with the index of [`Decor::vine`] of a vine on that
/// side of a face (attached to the block on its opposite side).
const SIDES: [([i32; 2], usize); 4] = [([1, 0], 3), ([-1, 0], 1), ([0, 1], 0), ([0, -1], 2)];

/// What a column's top is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Top {
    /// Ground or rock at this height.
    Ground(i32),
    /// Water with its surface at this height.
    Water(i32),
    /// Nothing usable (a structure, the void, outside the area).
    None,
}

impl Top {
    const fn y(self) -> Option<i32> {
        match self {
            Self::Ground(y) | Self::Water(y) => Some(y),
            Self::None => None,
        }
    }
}

/// How a face is dressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Garden,
    Lush,
}

/// The blocks of dressed cliffs.
#[derive(Debug)]
struct Blocks {
    air: BlockId,
    vine: [BlockId; 4],
    moss: BlockId,
    moss_carpet: BlockId,
    azalea: [BlockId; 2],
    /// Glow berry vines without and with berries: tips and the plant above them.
    berries_tip: [BlockId; 2],
    berries_plant: [BlockId; 2],
    dripleaf: BlockId,
    /// Rock and soil of faces moss may grow over.
    mossable: Vec<BlockId>,
}

/// Dresses the cliffs of a world.
#[derive(Debug)]
pub(super) struct Cliffs {
    seed: u64,
    /// The level of the patch noise above which cliffs grow hanging gardens; above 1 none.
    threshold: f64,
    lush: Option<u32>,
    min_height: i32,
    blocks: Blocks,
}

/// Rock and soil moss grows over on faces: never ores, the rock of structures or the soil trees
/// make (which they would make again over moss, in any order).
const MOSSABLE: [&str; 7] = [
    "stone",
    "andesite",
    "diorite",
    "granite",
    "tuff",
    "grass_block[snowy=false]",
    "deepslate[axis=y]",
];

impl Cliffs {
    /// The dressing of `options`, `None` if nothing is dressed.
    pub(super) fn new(
        options: &CliffsOptions,
        resolver: &dyn Resolver,
        seed: u64,
    ) -> Result<Option<Self>> {
        let gardens = options.hanging_gardens > 0.0;
        if !options.enabled || (!gardens && !options.lush_cave_mouths) {
            return Ok(None);
        }
        let decor = Decor::new(resolver)?;
        let berries = |name: &str, age: &str| -> Result<[BlockId; 2]> {
            let age = if age.is_empty() {
                String::new()
            } else {
                format!("age={age},")
            };
            Ok([
                block(resolver, name, &format!("{age}berries=false"))?,
                block(resolver, name, &format!("{age}berries=true"))?,
            ])
        };
        let blocks = Blocks {
            air: block(resolver, "air", "")?,
            vine: decor.vine,
            moss: block(resolver, "moss_block", "")?,
            moss_carpet: decor.moss_carpet,
            azalea: [
                block(resolver, "azalea", "")?,
                block(resolver, "flowering_azalea", "")?,
            ],
            berries_tip: berries("cave_vines", GROWN)?,
            berries_plant: berries("cave_vines_plant", "")?,
            dripleaf: block(
                resolver,
                "big_dripleaf",
                "facing=north,tilt=none,waterlogged=false",
            )?,
            mossable: MOSSABLE
                .iter()
                .map(|name| {
                    let (name, properties) = name
                        .strip_suffix(']')
                        .and_then(|n| n.split_once('['))
                        .unwrap_or((name, ""));
                    block(resolver, name, properties)
                })
                .collect::<Result<_>>()?,
        };
        let lush = if options.lush_cave_mouths {
            Some(resolver.biome("minecraft:lush_caves")?.0)
        } else {
            None
        };
        Ok(Some(Self {
            seed,
            // The patch noise lies mostly within ±0.5: this covers about the share asked for.
            threshold: if gardens {
                0.45 - 0.9 * options.hanging_gardens
            } else {
                2.0
            },
            lush,
            min_height: options.min_height,
            blocks,
        }))
    }

    /// The level of the patch noise of hanging gardens at `(x, z)`.
    fn patch(&self, x: i32, z: i32) -> f64 {
        gradient2(
            self.seed ^ 0x6a2d,
            f64::from(x) / PATCH_WAVE,
            f64::from(z) / PATCH_WAVE,
        )
    }

    /// Whether chunk `(cx, cz)` has lush caves anywhere in it, sampled every 4 blocks.
    fn lush_in(&self, c: &Canvas<'_, '_>, cx: i32, cz: i32) -> bool {
        let Some(lush) = self.lush else {
            return false;
        };
        let (min_y, max_y) = c.y_range();
        (min_y..=max_y).step_by(4).any(|y| {
            (0..16).any(|i| c.biome(cx * 16 + i % 4 * 4, y, cz * 16 + i / 4 * 4) == Some(lush))
        })
    }

    /// Dresses the cliffs of chunk `(cx, cz)`.
    pub(super) fn grow(&self, c: &mut Canvas<'_, '_>, palettes: &Palettes, cx: i32, cz: i32) {
        // The patch noise changes little across a chunk: chunks far below it hold no garden.
        let gardens = [[0, 0], [16, 0], [0, 16], [16, 16], [8, 8]]
            .iter()
            .any(|&[dx, dz]| self.patch(cx * 16 + dx, cz * 16 + dz) > self.threshold - 0.1);
        let lush = self.lush_in(c, cx, cz);
        if !gardens && !lush {
            return;
        }
        let (x0, z0) = (cx * 16 - BORDER, cz * 16 - BORDER);
        let mut tops = [Top::None; COLUMNS];
        for (i, top) in tops.iter_mut().enumerate() {
            let i = i32::try_from(i).unwrap_or(0);
            *top = read_top(c, x0 + i % SIDE, z0 + i / SIDE);
        }
        let at = |x: i32, z: i32| -> Top {
            let (dx, dz) = (x - x0, z - z0);
            if !(0..SIDE).contains(&dx) || !(0..SIDE).contains(&dz) {
                return Top::None;
            }
            usize::try_from(dz * SIDE + dx)
                .ok()
                .and_then(|i| tops.get(i).copied())
                .unwrap_or(Top::None)
        };
        for lz in 0..16 {
            for lx in 0..16 {
                let (x, z) = (cx * 16 + lx, cz * 16 + lz);
                let Top::Ground(h) = at(x, z) else {
                    continue;
                };
                if c.cleared(x, z, CLEARING_MARGIN) {
                    continue;
                }
                for (d, vine) in SIDES {
                    let (nx, nz) = (x + d[0], z + d[1]);
                    let Some(low) = at(nx, nz).y() else {
                        continue;
                    };
                    if h - low < self.min_height {
                        continue;
                    }
                    let look = if lush && self.lush_below(c, [x, z], low, h) {
                        Look::Lush
                    } else if gardens
                        && self.patch(x, z) > self.threshold
                        && wet_or_humid(c, palettes, &at, [x, h, z], [nx, nz])
                    {
                        Look::Garden
                    } else {
                        continue;
                    };
                    self.face(c, look, [x, z], (d, vine), (low, h));
                    if look == Look::Lush {
                        self.foot(c, [nx, nz], at(nx, nz));
                    }
                }
            }
        }
    }

    /// Whether a lush cave lies behind or below the face of column `(x, z)` from `low` to `h`.
    fn lush_below(&self, c: &Canvas<'_, '_>, [x, z]: [i32; 2], low: i32, h: i32) -> bool {
        let Some(lush) = self.lush else {
            return false;
        };
        [low - 8, low, low.midpoint(h)]
            .iter()
            .any(|&y| c.biome(x, y, z) == Some(lush))
    }

    /// Dresses the face of column `(x, z)` on side `d` from above `low` up to `h`.
    fn face(
        &self,
        c: &mut Canvas<'_, '_>,
        look: Look,
        [x, z]: [i32; 2],
        (d, vine): ([i32; 2], usize),
        (low, h): (i32, i32),
    ) {
        let b = &self.blocks;
        let (ax, az) = (x + d[0], z + d[1]);
        let h64 = mix64(hash::at2(self.seed, x, z) ^ (vine as u64 + 1));
        let draw = hash::unit(h64);
        let (moss_level, curtain, berries, ledge) = match look {
            Look::Garden => (0.1, 0.6, 0.3, 0.3),
            Look::Lush => (-0.25, 0.4, 0.8, 0.45),
        };
        // What is decided here reads the terrain alone (open spots count as air, whatever
        // trees grew there); what is placed meets trees by the canvas' layers.
        let solid = |c: &Canvas<'_, '_>, y: i32| {
            let s = c.spot(x, y, z);
            s.is_ground() || s == Spot::Rock
        };
        for y in low + 1..=h {
            // Moss over the face, in patches.
            let wave = gradient2(
                self.seed ^ 0x4055,
                f64::from(x + z) / 5.0,
                f64::from(y) / 5.0,
            );
            if wave > moss_level
                && c.spot(ax, y, az).is_open()
                && c.get(x, y, z)
                    .is_some_and(|b| self.blocks.mossable.contains(&b))
            {
                c.place(x, y, z, b.moss, Layer::Rock);
            }
            // An opening into the rock: glow berries hang from its roof.
            if c.spot(x, y, z).is_open()
                && solid(c, y + 1)
                && hash::unit(at3(h64, x, y, z)) < berries
            {
                self.glow_berries(c, [x, y, z], at3(h64, x, y, z));
            }
        }
        if draw < curtain {
            // A curtain of vines hanging from the top, as far as the face is solid.
            let longest = (h - low).min(LONGEST_VINES);
            let len =
                2 + i32::try_from(mix64(h64) % u64::try_from(longest.max(2) - 1).unwrap_or(1))
                    .unwrap_or(0);
            let side = b.vine.get(vine).copied().unwrap_or(b.air);
            for y in (h - len + 1..=h).rev() {
                if !solid(c, y) {
                    break;
                }
                decor(c, [ax, y, az], side);
            }
        }
        // Azaleas and moss on the ledge above: azaleas, being plants, only where nothing lies
        // (a decoration would take their place in any order).
        let roll = hash::unit(mix64(h64 ^ 0x1ed6));
        if roll < ledge && c.spot(x, h, z) == Spot::Soil && c.spot(x, h + 2, z) != Spot::Plant {
            if roll < ledge * 0.3 {
                if free(c, [x, h + 1, z])
                    && let Some(&azalea) = b.azalea.get(usize::from(roll < ledge * 0.1))
                {
                    c.place(x, h + 1, z, azalea, Layer::Decor);
                }
            } else {
                decor(c, [x, h + 1, z], b.moss_carpet);
            }
        }
    }

    /// Glow berries hanging down from `(x, y, z)` while there is room above the floor, berries
    /// on some.
    fn glow_berries(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], seed: u64) {
        let b = &self.blocks;
        let len = 1 + i32::try_from(mix64(seed ^ 0xbe) % 5).unwrap_or(0);
        let mut last = None;
        for k in 0..len {
            if !c.spot(x, y - k, z).is_open() || !c.spot(x, y - k - 1, z).is_open() {
                break;
            }
            last = Some(y - k);
        }
        let Some(end) = last else {
            return;
        };
        for yy in (end..=y).rev() {
            let ripe = usize::from(hash::unit(at3(seed, x, yy, z)) < 0.4);
            let pick = if yy == end {
                b.berries_tip
            } else {
                b.berries_plant
            };
            if let Some(&block) = pick.get(ripe) {
                decor(c, [x, yy, z], block);
            }
        }
    }

    /// The foot of a face over a lush cave: moss, with azaleas and dripleaves on it.
    fn foot(&self, c: &mut Canvas<'_, '_>, [x, z]: [i32; 2], top: Top) {
        let Top::Ground(y) = top else {
            return;
        };
        let b = &self.blocks;
        if c.spot(x, y, z) != Spot::Soil {
            return;
        }
        // Moss only over grass: soil trees make stays theirs, in any order.
        if c.get(x, y, z) == b.mossable.get(GRASS).copied() {
            c.place(x, y, z, b.moss, Layer::Ground);
        }
        if c.spot(x, y + 2, z) == Spot::Plant {
            return;
        }
        let roll = hash::unit(hash::at2(self.seed ^ 0xf007, x, z));
        if roll < 0.12 {
            decor(c, [x, y + 1, z], b.dripleaf);
        } else if roll < 0.2 {
            if free(c, [x, y + 1, z])
                && let Some(&azalea) = b.azalea.get(usize::from(roll < 0.15))
            {
                c.place(x, y + 1, z, azalea, Layer::Decor);
            }
        } else if roll < 0.5 {
            decor(c, [x, y + 1, z], b.moss_carpet);
        }
    }
}

/// Whether the face of the column at `[x, h, z]` towards `[nx, nz]` is wet or humid: its biome
/// is a humid one, or water lies near its foot in a biome where vines grow.
fn wet_or_humid(
    c: &Canvas<'_, '_>,
    palettes: &Palettes,
    at: &dyn Fn(i32, i32) -> Top,
    [x, h, z]: [i32; 3],
    [nx, nz]: [i32; 2],
) -> bool {
    let Some(biome) = c.biome(x, h + 1, z) else {
        return false;
    };
    match palettes.humid(biome) {
        Some(true) => true,
        Some(false) => (-WET_REACH..=WET_REACH).any(|dz| {
            (-WET_REACH..=WET_REACH).any(|dx| matches!(at(nx + dx, nz + dz), Top::Water(_)))
        }),
        None => false,
    }
}

/// The top of column `(x, z)`: the first block from the sky that is neither open (air, plants,
/// trees) nor decoration.
fn read_top(c: &Canvas<'_, '_>, x: i32, z: i32) -> Top {
    let (min_y, max_y) = c.y_range();
    let mut y = max_y;
    while y - 4 > min_y && c.spot(x, y - 4, z) == Spot::Air {
        y -= 4;
    }
    while y > min_y {
        match c.spot(x, y, z) {
            s if s.is_open() => y -= 1,
            s if s.is_ground() || s == Spot::Rock => return Top::Ground(y),
            Spot::Water => return Top::Water(y),
            _ => return Top::None,
        }
    }
    Top::None
}

/// Places decoration `block` at `(x, y, z)` unless a plant stands there: plants of other hooks
/// (bamboo) may count as more than a plant to them, and would take the place back.
fn decor(c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], block: BlockId) {
    if c.spot(x, y, z) != Spot::Plant {
        c.place(x, y, z, block, Layer::Decor);
    }
}

/// Whether a plant may be placed at `(x, y, z)`: air, or a low plant that is not the lower half
/// of a tall one.
fn free(c: &Canvas<'_, '_>, [x, y, z]: [i32; 3]) -> bool {
    match c.spot(x, y, z) {
        Spot::Air => true,
        Spot::Plant => c.spot(x, y + 1, z) != Spot::Plant,
        _ => false,
    }
}
