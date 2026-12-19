//! The blocks of the shaped wonders ([`super::shaped`]), right after the built-in surface rules
//! and the surface's own materials.
//!
//! - Volcanoes with a lava crater: still lava fills the crater's bowl up to its level, column by
//!   column from the blocks the terrain left, so it lies only where the bowl holds it; a few
//!   obsidian blocks crust its edge; blackstone and basalt cover the crater and 8 blocks beyond
//!   its rim, so nothing that burns grows within 8 blocks of the lava. The lava is not marked
//!   for post-processing: it never flows.
//! - Cenotes: moss in patches on the shaft's walls, vines hanging down from the rim, azaleas on
//!   it and a few sea pickles on the pool's floor.
//! - Sea karst: grass and dirt on the towers' tops, ferns, grass and leaf bushes on them.

use std::sync::Arc;

use soulgen_core::Result;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::hook::{Hook, Step};
use soulgen_noise::hash::{self, mix64};

use super::shaped::{Cenote, Form, Nearby, Shape, Volcano};
use crate::model::Model;

/// Blocks beyond a crater's rim the cover of rock reaches: more than the 8 blocks lava keeps
/// from anything that burns.
const COVER_BLOCKS: f64 = 9.0;
/// Blocks of rock cover under the crater's surface.
const COVER_DEPTH: i32 = 3;
/// How far above a cenote's pool its walls are looked at, blocks.
const WALL_BLOCKS: i32 = 40;
/// How high above the sea sea karst towers are looked for, blocks.
const TOWER_BLOCKS: i32 = 48;
/// The four sides `(dx, dz)` in the order of the vines' states: north, east, south, west.
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
/// Salts of the draws.
const CRUST: u64 = 0xc705;
const COVER: u64 = 0xc0fe;
const MOSS: u64 = 0x3055;
const VINES: u64 = 0x7135;
const RIM: u64 = 0x7130;
const PICKLES: u64 = 0x91c1;
const TOPS: u64 = 0x7095;

/// Places the blocks of the shaped wonders.
#[derive(Debug)]
pub(crate) struct ShapedBlocks {
    model: Arc<Model>,
    b: Blocks,
}

#[derive(Debug)]
struct Blocks {
    air: BlockId,
    water: BlockId,
    lava: BlockId,
    obsidian: BlockId,
    blackstone: BlockId,
    basalt: BlockId,
    smooth_basalt: BlockId,
    moss: BlockId,
    /// Vines held by a wall to the north, east, south, west.
    vine: [BlockId; 4],
    azalea: [BlockId; 2],
    pickles: [BlockId; 3],
    grass_block: BlockId,
    dirt: BlockId,
    plants: [BlockId; 3],
}

impl ShapedBlocks {
    /// The hook of `model`'s shaped wonders; `None` if it has none.
    pub(crate) fn new(model: &Arc<Model>, resolver: &dyn Resolver) -> Result<Option<Self>> {
        if model.shaped().is_none() {
            return Ok(None);
        }
        let one = |name: &str| resolver.block(&format!("minecraft:{name}"));
        let vine = |side: &str| {
            let on = |s: &str| if s == side { "true" } else { "false" };
            resolver.block(&format!(
                "minecraft:vine[east={},north={},south={},up=false,west={}]",
                on("east"),
                on("north"),
                on("south"),
                on("west")
            ))
        };
        let pickles = |n: u8| {
            resolver.block(&format!(
                "minecraft:sea_pickle[pickles={n},waterlogged=true]"
            ))
        };
        Ok(Some(Self {
            model: Arc::clone(model),
            b: Blocks {
                air: one("air")?,
                water: one("water")?,
                lava: one("lava")?,
                obsidian: one("obsidian")?,
                blackstone: one("blackstone")?,
                basalt: resolver.block("minecraft:basalt[axis=y]")?,
                smooth_basalt: one("smooth_basalt")?,
                moss: one("moss_block")?,
                vine: [vine("north")?, vine("east")?, vine("south")?, vine("west")?],
                azalea: [one("azalea")?, one("flowering_azalea")?],
                pickles: [pickles(1)?, pickles(2)?, pickles(3)?],
                grass_block: resolver.block("minecraft:grass_block[snowy=false]")?,
                dirt: one("dirt")?,
                plants: [
                    one("fern")?,
                    one("short_grass")?,
                    resolver.block(
                        "minecraft:jungle_leaves[distance=7,persistent=true,waterlogged=false]",
                    )?,
                ],
            },
        }))
    }

    /// Whether `block` is ground: neither air nor a fluid.
    fn solid(&self, block: Option<BlockId>) -> bool {
        block.is_some_and(|b| b != self.b.air && b != self.b.water && b != self.b.lava)
    }

    /// The lava, crust and rock cover of a volcano's crater.
    fn crater(&self, chunk: &mut ChunkData<'_>, s: &Shape, v: &Volcano) {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let level = whole(v.level);
        let top = whole(v.top) + 4;
        let bottom = whole(v.floor) - 4;
        let floor = whole(v.floor) - 1;
        let reach = f64::from(v.crater) * 1.08 + COVER_BLOCKS;
        for lz in 0..16 {
            for lx in 0..16 {
                let Some(col) = s.volcano_column(x0 + lx, z0 + lz) else {
                    continue;
                };
                if f64::from(col.dist) > reach {
                    continue;
                }
                let (ux, uz) = (to_usize(lx), to_usize(lz));
                if col.crater {
                    let mut y = level;
                    while y >= floor && chunk.get(ux, y, uz) == Some(self.b.air) {
                        chunk.set(ux, y, uz, self.b.lava);
                        y -= 1;
                    }
                }
                let mut y = top;
                while y > bottom && !self.solid(chunk.get(ux, y, uz)) {
                    y -= 1;
                }
                for depth in 0..COVER_DEPTH {
                    let y = y - depth;
                    if !self.solid(chunk.get(ux, y, uz)) {
                        break;
                    }
                    let draw = unit3(s.seed ^ COVER, x0 + lx, y, z0 + lz);
                    let rock = match (col.crater, draw) {
                        (true, d) if d < 0.7 => self.b.blackstone,
                        (true, _) => self.b.basalt,
                        (false, d) if d < 0.45 => self.b.basalt,
                        (false, d) if d < 0.8 => self.b.smooth_basalt,
                        (false, _) => self.b.blackstone,
                    };
                    chunk.set(ux, y, uz, rock);
                }
            }
        }
        // Where a cave cut into the bowl, rock closes the lava: it never flows.
        for y in floor..=level {
            for lz in 0..16 {
                for lx in 0..16 {
                    let (ux, uz) = (to_usize(lx), to_usize(lz));
                    if chunk.get(ux, y, uz) != Some(self.b.lava) {
                        continue;
                    }
                    let open = chunk.get(ux, y - 1, uz) == Some(self.b.air)
                        || SIDES.iter().any(|&(dx, dz)| {
                            let (nx, nz) = (lx + dx, lz + dz);
                            (0..16).contains(&nx)
                                && (0..16).contains(&nz)
                                && chunk.get(to_usize(nx), y, to_usize(nz)) == Some(self.b.air)
                        });
                    if open {
                        chunk.set(ux, y, uz, self.b.basalt);
                    }
                }
            }
        }
        // A thin crust where the lava meets the crater's wall.
        for lz in 0..16 {
            for lx in 0..16 {
                let (ux, uz) = (to_usize(lx), to_usize(lz));
                if chunk.get(ux, level, uz) != Some(self.b.lava) {
                    continue;
                }
                let shore = SIDES.iter().any(|&(dx, dz)| {
                    let (nx, nz) = (lx + dx, lz + dz);
                    (0..16).contains(&nx)
                        && (0..16).contains(&nz)
                        && self.solid(chunk.get(to_usize(nx), level, to_usize(nz)))
                });
                if shore && unit3(s.seed ^ CRUST, x0 + lx, level, z0 + lz) < 0.25 {
                    chunk.set(ux, level, uz, self.b.obsidian);
                }
            }
        }
    }

    /// The moss, vines, azaleas and sea pickles of a cenote.
    fn cenote(&self, chunk: &mut ChunkData<'_>, s: &Shape, c: &Cenote) {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let level = whole(c.level);
        let top = level + WALL_BLOCKS;
        for lz in 0..16 {
            for lx in 0..16 {
                let (x, z) = (x0 + lx, z0 + lz);
                let (d, edge) = s.cenote_edge(c, x, z);
                let (ux, uz) = (to_usize(lx), to_usize(lz));
                if d < edge + 1.0 {
                    self.walls(chunk, s, [lx, lz], level, top);
                    self.pool(chunk, s, [lx, lz], level);
                } else if d < edge + 4.0 {
                    let mut y = top;
                    while y > level && chunk.get(ux, y, uz) == Some(self.b.air) {
                        y -= 1;
                    }
                    let ground = chunk.get(ux, y, uz);
                    if ground != Some(self.b.grass_block) && ground != Some(self.b.dirt) {
                        continue;
                    }
                    let draw = unit3(s.seed ^ RIM, x, y, z);
                    if draw < 0.35 {
                        chunk.set(ux, y, uz, self.b.moss);
                    }
                    if draw < 0.12 {
                        let flowering = usize::from(draw < 0.04);
                        chunk.set(ux, y + 1, uz, self.b.azalea[flowering]);
                    }
                }
            }
        }
    }

    /// Moss on the walls around the shaft's column `[lx, lz]` and vines hanging down them.
    fn walls(
        &self,
        chunk: &mut ChunkData<'_>,
        s: &Shape,
        [lx, lz]: [i32; 2],
        level: i32,
        top: i32,
    ) {
        let (x, z) = (chunk.pos.x * 16 + lx, chunk.pos.z * 16 + lz);
        let (ux, uz) = (to_usize(lx), to_usize(lz));
        for (side, &(dx, dz)) in SIDES.iter().enumerate() {
            let (nx, nz) = (lx + dx, lz + dz);
            if !(0..16).contains(&nx) || !(0..16).contains(&nz) {
                continue;
            }
            let (vx, vz) = (to_usize(nx), to_usize(nz));
            let strand = hash::unit(mix64(hash::at2(s.seed ^ VINES, x, z) ^ side as u64));
            // A third of the walls' columns hang a strand of 3 to 13 vines.
            let length = if strand < 0.35 {
                3 + whole(crate::to_f32(strand * 30.0))
            } else {
                0
            };
            let mut face_top = None;
            for y in (level + 1..=top).rev() {
                if chunk.get(ux, y, uz) != Some(self.b.air) || !self.solid(chunk.get(vx, y, vz)) {
                    continue;
                }
                let face_top = *face_top.get_or_insert(y);
                if unit3(s.seed ^ MOSS ^ side as u64, x, y, z) < 0.4 {
                    chunk.set(vx, y, vz, self.b.moss);
                }
                if y > face_top - length
                    && let Some(&vine) = self.b.vine.get(side)
                {
                    chunk.set(ux, y, uz, vine);
                }
            }
        }
    }

    /// A few sea pickles on the pool's floor under the shaft's column `[lx, lz]`.
    fn pool(&self, chunk: &mut ChunkData<'_>, s: &Shape, [lx, lz]: [i32; 2], level: i32) {
        let (ux, uz) = (to_usize(lx), to_usize(lz));
        let mut y = level;
        while chunk.get(ux, y, uz) == Some(self.b.water) {
            y -= 1;
        }
        if y == level || !self.solid(chunk.get(ux, y, uz)) {
            return;
        }
        let draw = unit3(
            s.seed ^ PICKLES,
            chunk.pos.x * 16 + lx,
            y,
            chunk.pos.z * 16 + lz,
        );
        if draw < 0.045 {
            let count = usize::from(draw >= 0.015) + usize::from(draw >= 0.03);
            if let Some(&pickle) = self.b.pickles.get(count) {
                chunk.set(ux, y + 1, uz, pickle);
            }
        }
    }

    /// Green tops of the towers of sea karst.
    fn tops(&self, chunk: &mut ChunkData<'_>, s: &Shape, radius: f32) {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let sea = self.model.sea_level();
        for lz in 0..16 {
            for lx in 0..16 {
                let (x, z) = (x0 + lx, z0 + lz);
                let (dx, dz) = (f64::from(x - s.x), f64::from(z - s.z));
                if dx.hypot(dz) > f64::from(radius) {
                    continue;
                }
                let (ux, uz) = (to_usize(lx), to_usize(lz));
                let mut y = sea + TOWER_BLOCKS;
                while y > sea + 2 && !self.solid(chunk.get(ux, y, uz)) {
                    y -= 1;
                }
                // Only towers: the land around keeps its own ground.
                if y <= sea + 2
                    || chunk.get(ux, y + 1, uz) != Some(self.b.air)
                    || self.model_land(x, z)
                {
                    continue;
                }
                chunk.set(ux, y, uz, self.b.grass_block);
                for depth in 1..=2 {
                    if self.solid(chunk.get(ux, y - depth, uz)) {
                        chunk.set(ux, y - depth, uz, self.b.dirt);
                    }
                }
                let draw = unit3(s.seed ^ TOPS, x, y, z);
                let plant = match draw {
                    d if d < 0.18 => self.b.plants.first(),
                    d if d < 0.3 => self.b.plants.get(1),
                    d if d < 0.42 => self.b.plants.get(2),
                    _ => None,
                };
                if let Some(&plant) = plant {
                    chunk.set(ux, y + 1, uz, plant);
                }
            }
        }
    }

    /// Whether `(x, z)` was land before the wonders (not a tower in the sea).
    fn model_land(&self, x: i32, z: i32) -> bool {
        let mut out = [ColumnSample::default()];
        self.model
            .sample(&[[x, z]], FieldSet::of(&[Field::Ground]), &mut out);
        out[0].ground >= crate::as_f32(self.model.sea_level())
    }
}

impl Hook for ShapedBlocks {
    fn step(&self) -> Step {
        Step::Surface
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        if chunk.radius != 0 {
            return;
        }
        let Some(shaped) = self.model.shaped() else {
            return;
        };
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let mut nearby = Nearby::EMPTY;
        shaped.near(&*self.model, [x0, z0, x0 + 15, z0 + 15], &mut nearby);
        for s in nearby.iter() {
            match &s.form {
                Form::Volcano(v) if v.lava => self.crater(chunk, s, v),
                Form::Cenote(c) => self.cenote(chunk, s, c),
                Form::SeaKarst(k) => self.tops(chunk, s, k.radius),
                Form::Volcano(_) => {}
            }
        }
    }
}

/// A random number `0..1` of the block `(x, y, z)`.
fn unit3(seed: u64, x: i32, y: i32, z: i32) -> f64 {
    hash::unit(mix64(hash::at2(seed, x, z) ^ u64::from(y.cast_unsigned())))
}

/// The block Y holding the fractional Y `v`.
fn whole(v: f32) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "a Y inside the world")]
    let y = v.floor() as i32;
    y
}

fn to_usize(v: i32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}
