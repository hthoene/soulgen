//! What a block column looks like from above: its colour (covers, water and the ground
//! blended), the height of the ground and of the bare terrain, and its surface biome.

use soulgen_anvil::{Chunk, SECTION_BLOCKS};

use crate::material::{self, Kind, Material, Rgb, as_f32, mix, scale, to_u8};
use crate::world::{Id, Resolver};

/// One column seen from above.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Column {
    pub(crate) color: Rgb,
    /// Top of the first opaque block (trees included).
    pub(crate) ground: i32,
    /// Top of the first solid block that is not part of a tree.
    pub(crate) terrain: i32,
    /// How much water covers the ground, 0 (none) to 1.
    pub(crate) water: f32,
    pub(crate) biome: Id,
}

/// The default water colour, for water plants at the very top of a column.
const PLAIN_WATER: Rgb = [63, 118, 228];

/// Opacity of water `depth` blocks deep.
fn water_alpha(depth: i32) -> f32 {
    (0.4 + 0.045 * as_f32(depth)).clamp(0.4, 0.92)
}

/// The scan of one column, top down.
#[derive(Debug, Clone, Copy)]
struct Scan {
    /// Premultiplied colour of the covers above the water (or the ground).
    acc: [f32; 3],
    /// What the covers above still let through.
    through: f32,
    water_top: Option<(i32, Rgb)>,
    /// Covers and water plants under the water surface.
    wacc: [f32; 3],
    wthrough: f32,
    ground: Option<(i32, Rgb, f32)>,
    biome: Option<Id>,
    done: bool,
}

impl Scan {
    const NEW: Self = Self {
        acc: [0.0; 3],
        through: 1.0,
        water_top: None,
        wacc: [0.0; 3],
        wthrough: 1.0,
        ground: None,
        biome: None,
        done: false,
    };

    /// Takes in the block at `y`; `biome` is asked for at the first visible block only.
    fn feed(&mut self, m: Material, y: i32, biome: impl FnOnce() -> Id) -> Option<Column> {
        if m.kind == Kind::Air {
            return None;
        }
        if self.biome.is_none() {
            self.biome = Some(biome());
        }
        if let Some((ground_y, color, water)) = self.ground {
            // Only the bare terrain is still missing.
            return (m.kind == Kind::Solid).then(|| self.column(color, ground_y, y + 1, water));
        }
        match m.kind {
            Kind::Air => None,
            Kind::Cover => {
                let a = f32::from(m.cover) / 255.0;
                let (acc, through) = if self.water_top.is_some() {
                    (&mut self.wacc, &mut self.wthrough)
                } else {
                    (&mut self.acc, &mut self.through)
                };
                add(acc, *through * a, m.top);
                *through *= 1.0 - a;
                None
            }
            Kind::Water | Kind::WaterPlant => {
                let color = if m.kind == Kind::Water {
                    m.top
                } else {
                    PLAIN_WATER
                };
                self.water_top.get_or_insert((y, color));
                if m.kind == Kind::WaterPlant {
                    add(&mut self.wacc, self.wthrough * 0.35, m.top);
                    self.wthrough *= 0.65;
                }
                None
            }
            Kind::Solid | Kind::Trunk | Kind::Foliage => {
                let (color, water) = self.compose(m.top, y);
                self.ground = Some((y + 1, color, water));
                (m.kind == Kind::Solid).then(|| self.column(color, y + 1, y + 1, water))
            }
        }
    }

    /// The colour of ground `ground` at `y` under the covers and water seen so far.
    fn compose(&self, ground: Rgb, y: i32) -> (Rgb, f32) {
        let (seen, water) = match self.water_top {
            Some((top, water)) => {
                let depth = top - y;
                let under = over(self.wacc, self.wthrough, ground);
                let deep = scale(water, 1.0 - 0.45 * (as_f32(depth) / 30.0).min(1.0));
                let a = water_alpha(depth);
                (mix(under, deep, a), a)
            }
            None => (ground, 0.0),
        };
        (over(self.acc, self.through, seen), water)
    }

    fn column(&mut self, color: Rgb, ground: i32, terrain: i32, water: f32) -> Column {
        self.done = true;
        Column {
            color,
            ground,
            terrain,
            water,
            biome: self.biome.unwrap_or(0),
        }
    }

    /// The column at the bottom of the world without solid ground.
    fn bottom(&mut self, y: i32) -> Option<Column> {
        if let Some((ground_y, color, water)) = self.ground {
            return Some(self.column(color, ground_y, ground_y, water));
        }
        let (color, water) = self.compose([0, 0, 0], y);
        self.biome?;
        Some(self.column(color, y, y, water))
    }
}

fn add(acc: &mut [f32; 3], weight: f32, c: Rgb) {
    for (a, v) in acc.iter_mut().zip(c) {
        *a += weight * f32::from(v);
    }
}

/// Premultiplied `acc` with transmittance `through` over `below`.
fn over(acc: [f32; 3], through: f32, below: Rgb) -> Rgb {
    std::array::from_fn(|i| to_u8(acc[i] + through * f32::from(below[i])))
}

/// Calls `out(local x, local z, column)` for every column of the chunk that has any block.
pub(crate) fn scan_chunk(
    chunk: &Chunk<'_>,
    resolver: &mut Resolver<'_>,
    ids: &mut [Id; SECTION_BLOCKS],
    mut out: impl FnMut(u8, u8, Column),
) {
    let mut scans = vec![Scan::NEW; 256];
    let mut open = 256;
    let mut lowest = 0;
    for section in chunk.sections.iter().rev() {
        if section.blocks.is_uniform()
            && material::material(section.blocks.palette[0].name).kind == Kind::Air
        {
            continue;
        }
        resolver.section(section, ids);
        let biomes = resolver.section_biomes(section);
        let base_y = i32::from(section.y) * 16;
        lowest = base_y;
        for (i, scan) in (0..=u8::MAX).zip(scans.iter_mut()) {
            if scan.done {
                continue;
            }
            let (x, z) = (usize::from(i & 15), usize::from(i >> 4));
            for (y, world_y) in (0..16).rev().zip((base_y..base_y + 16).rev()) {
                let m = resolver.material(ids[y * 256 + z * 16 + x]);
                let biome = || biomes[section.biomes.index(section.biome_index(x, y, z))];
                if let Some(column) = scan.feed(m, world_y, biome) {
                    out(i & 15, i >> 4, column);
                    open -= 1;
                    break;
                }
            }
        }
        if open == 0 {
            return;
        }
    }
    for (i, scan) in (0..=u8::MAX).zip(scans.iter_mut()) {
        if !scan.done
            && let Some(column) = scan.bottom(lowest)
        {
            out(i & 15, i >> 4, column);
        }
    }
}
