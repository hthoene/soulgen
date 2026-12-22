//! [`SpillSeal`]: the last word on water, after every feature and hook of a chunk: open air
//! beside or below still water turns to rock, whatever placed the water (the sea, a lake, an
//! aquifer, a cavern's pool) and whatever opened the air (a carver, a cavern, a feature). So
//! no water runs out of its body when the chunk first ticks: no water walls, no sheets.
//!
//! Kept as they are: a lone source with no water beside it (a Vanilla spring, meant to flow),
//! flowing and falling water (falls), the air of structures, water's open surface, and the air
//! beside that surface above lower water: where a river steps down over rapids or a waterfall,
//! its surface flows over the lip into the water below.

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::hook::{Hook, Step};

use crate::flora::blocks::block;

/// The four sides and above: where water would flow to from a block of air's view.
const FROM: [(i32, i32, i32); 5] = [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0)];
/// The six neighbours.
const AROUND: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 0, 1),
    (0, 0, -1),
    (0, 1, 0),
    (0, -1, 0),
];

/// Seals still water from the air beside and below it.
#[derive(Debug)]
pub(crate) struct SpillSeal {
    air: BlockId,
    cave_air: BlockId,
    water: BlockId,
    stone: BlockId,
    /// Still water and the plants that stand in it.
    wet: Vec<BlockId>,
    ice: BlockId,
    /// Rock the seal copies from a neighbour.
    rock: Vec<BlockId>,
}

impl SpillSeal {
    /// The seal, with its blocks from `resolver`.
    pub(crate) fn new(resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| block(resolver, name, properties);
        let mut rock = Vec::new();
        for (name, properties) in [
            ("stone", ""),
            ("deepslate", "axis=y"),
            ("tuff", ""),
            ("granite", ""),
            ("diorite", ""),
            ("andesite", ""),
            ("dirt", ""),
            ("sand", ""),
            ("gravel", ""),
            ("calcite", ""),
        ] {
            rock.push(b(name, properties)?);
        }
        let mut wet = vec![
            b("water", "level=0")?,
            b("seagrass", "")?,
            b("tall_seagrass", "half=lower")?,
            b("tall_seagrass", "half=upper")?,
            b("kelp_plant", "")?,
        ];
        for age in 0..=25 {
            wet.push(b("kelp", &format!("age={age}"))?);
        }
        Ok(Self {
            air: b("air", "")?,
            cave_air: b("cave_air", "")?,
            water: b("water", "level=0")?,
            stone: b("stone", "")?,
            wet,
            ice: b("ice", "")?,
            rock,
        })
    }

    fn open(&self, b: Option<BlockId>) -> bool {
        b == Some(self.air) || b == Some(self.cave_air)
    }

    /// Whether `(x, y, z)` of the area is still water with water beside, above or below it:
    /// part of a body, not a lone spring.
    fn body(&self, chunk: &ChunkData<'_>, x: i32, y: i32, z: i32) -> bool {
        let at = |x: i32, y: i32, z: i32| {
            let (Ok(x), Ok(z)) = (usize::try_from(x), usize::try_from(z)) else {
                return None;
            };
            chunk.get(x, y, z)
        };
        at(x, y, z) == Some(self.water)
            && AROUND
                .iter()
                .any(|&(dx, dy, dz)| at(x + dx, y + dy, z + dz) == Some(self.water))
    }

    /// Whether the air at `(x, y, z)` of the area lets the surface water beside it at `(wx, y,
    /// wz)` (no water above it, open or under a lily pad) flow over: the first block below the
    /// air that is not open is still water (or a plant in it), which the flow falls into, or ice on
    /// it: a frozen river's lower water freezes with its own chunk, maybe before the upper.
    fn falls_over(
        &self,
        chunk: &ChunkData<'_>,
        (x, y, z): (usize, i32, usize),
        wx: i32,
        wz: i32,
    ) -> bool {
        let surface = usize::try_from(wx)
            .ok()
            .zip(usize::try_from(wz).ok())
            .is_some_and(|(wx, wz)| !self.wet(chunk.get(wx, y + 1, wz)));
        if !surface {
            return false;
        }
        let mut below = y - 1;
        while self.open(chunk.get(x, below, z)) {
            below -= 1;
        }
        let below = chunk.get(x, below, z);
        self.wet(below) || below == Some(self.ice)
    }

    fn wet(&self, b: Option<BlockId>) -> bool {
        b.is_some_and(|b| self.wet.contains(&b))
    }

    /// The rock beside `(x, y, z)` of the area (below first), or stone.
    fn rock_near(&self, chunk: &ChunkData<'_>, x: usize, y: i32, z: usize) -> BlockId {
        [(0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)]
            .iter()
            .find_map(|&(dx, dy, dz)| {
                let nx = x.checked_add_signed(dx)?;
                let nz = z.checked_add_signed(dz)?;
                chunk.get(nx, y + dy, nz).filter(|b| self.rock.contains(b))
            })
            .unwrap_or(self.stone)
    }

    /// Whether `(x, y, z)` (absolute) lies in a structure piece.
    fn in_structure(chunk: &ChunkData<'_>, x: i32, y: i32, z: i32) -> bool {
        chunk.structures.iter().any(|b| {
            (b.min[0]..=b.max[0]).contains(&x)
                && (b.min[1]..=b.max[1]).contains(&y)
                && (b.min[2]..=b.max[2]).contains(&z)
        })
    }
}

impl Hook for SpillSeal {
    fn step(&self) -> Step {
        Step::Populate
    }

    /// Walks the layers that hold water in or next to the chunk: each block of air of the chunk
    /// with still water of a body beside or above it turns to rock, unless that water flows
    /// over into lower water ([`Self::falls_over`]).
    fn run(&self, chunk: &mut ChunkData<'_>) {
        let w = chunk.width();
        if w < 48 {
            return;
        }
        // The chunk's columns in the area, and the ring of one block around them.
        let (lo, hi) = (w / 2 - 8, w / 2 + 8);
        let r = i32::try_from(chunk.radius).unwrap_or(0);
        let (ax, az) = ((chunk.pos.x - r) * 16, (chunk.pos.z - r) * 16);
        let height = i32::try_from(chunk.height).unwrap_or(0);
        let water = self.water.0;
        let wet = |chunk: &ChunkData<'_>, y: i32| {
            let Ok(layer) = usize::try_from(y - chunk.min_y) else {
                return false;
            };
            (lo - 1..=hi).any(|z| {
                let row = (layer * w + z) * w;
                chunk
                    .blocks
                    .get(row + lo - 1..=row + hi)
                    .is_some_and(|r| r.contains(&water))
            })
        };
        let mut above = false;
        for y in (chunk.min_y..chunk.min_y + height).rev() {
            let here = wet(chunk, y);
            if !(here || above) {
                continue;
            }
            above = here;
            for z in lo..hi {
                for x in lo..hi {
                    if !self.open(chunk.get(x, y, z)) {
                        continue;
                    }
                    let (ix, iz) = (i32::try_from(x).unwrap_or(0), i32::try_from(z).unwrap_or(0));
                    let spills = FROM.iter().any(|&(dx, dy, dz)| {
                        let (wx, wz) = (ix + dx, iz + dz);
                        self.body(chunk, wx, y + dy, wz)
                            && (dy != 0 || !self.falls_over(chunk, (x, y, z), wx, wz))
                    });
                    if spills && !Self::in_structure(chunk, ax + ix, y, az + iz) {
                        let rock = self.rock_near(chunk, x, y, z);
                        chunk.set(x, y, z, rock);
                    }
                }
            }
        }
    }
}
