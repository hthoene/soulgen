//! The voxel grid of a cave census: every block of an area as one byte (what it is, whether it
//! lies above the ground, how open it is, two marks for flood fills) and the ground of every
//! column, plus what the loading pass counts on the way: blocks and biomes below ground, ores,
//! cave dressing, structure starts and the blocks of the plan-view slices.

use std::sync::{Mutex, PoisonError};

use rustc_hash::FxHashMap;
use soulgen_anvil::SECTION_BLOCKS;

use crate::material::{self, Kind};
use crate::world::{Area, Loader, World, parallel};

/// What a block is, the low two bits of a cell.
pub(crate) const SOLID: u8 = 0;
pub(crate) const AIR: u8 = 1;
pub(crate) const WATER: u8 = 2;
pub(crate) const LAVA: u8 = 3;
pub(crate) const CLASS: u8 = 3;
/// Above the column's ground (open sky, surface water, trees) or outside the loaded chunks.
pub(crate) const SKY: u8 = 4;
/// Openness class + 1 (0: not open), see [`openness`](super::measure::openness).
pub(crate) const OPEN_SHIFT: u8 = 3;
pub(crate) const OPEN: u8 = 7 << OPEN_SHIFT;
/// Flood fill marks.
pub(crate) const MARK_A: u8 = 0x40;
pub(crate) const MARK_B: u8 = 0x80;
/// A cell of a column outside the loaded chunks: above ground and not open.
const MISSING: u8 = SKY | SOLID;
/// The bit of a worker's block id that marks a waterlogged state.
const WATERLOGGED: u16 = 0x8000;
/// The bit of a worker's block id that marks flowing or falling water (not a source).
const FLOWING: u16 = 0x4000;

/// Edge of the cubes cave dressing is counted in.
pub(crate) const CUBE: usize = 8;
/// Groups of cave dressing blocks.
pub(crate) const DRESSING: [&str; 6] = ["moss", "lichen", "dripstone", "clay", "sculk", "crystal"];

/// The dressing group of a block, if it is one.
fn dressing(name: &str) -> Option<u8> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    let group = match n {
        "moss_block" | "moss_carpet" | "azalea" | "flowering_azalea" | "cave_vines"
        | "cave_vines_plant" | "big_dripleaf" | "big_dripleaf_stem" | "small_dripleaf"
        | "spore_blossom" | "hanging_roots" | "rooted_dirt" => 0,
        "glow_lichen" => 1,
        "pointed_dripstone" | "dripstone_block" => 2,
        "clay" => 3,
        "sculk" | "sculk_vein" | "sculk_sensor" | "sculk_shrieker" | "sculk_catalyst" => 4,
        "amethyst_block"
        | "budding_amethyst"
        | "amethyst_cluster"
        | "large_amethyst_bud"
        | "medium_amethyst_bud"
        | "small_amethyst_bud" => 5,
        _ => return None,
    };
    Some(group)
}

/// What the census needs to know of a block name.
#[derive(Debug, Clone, Copy)]
struct Info {
    class: u8,
    /// Counts as the ground of its column (solid, not a tree, not a fluid).
    terrain: bool,
    ore: bool,
    /// Burns or catches fire from lava: what grows in caves ([`Burns::Plant`]) or what
    /// structures are built of ([`Burns::Wood`]).
    burns: Option<Burns>,
    dressing: Option<u8>,
    /// A plant, snow layer or other cover block: air to the census, but water cannot enter it.
    cover: bool,
}

/// What kind of burning block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Burns {
    /// Cave plants, moss and lichen.
    Plant,
    /// Wood and wool, as structures place them.
    Wood,
}

/// Whether a block (name without namespace) burns, and as what.
fn burns(n: &str) -> Option<Burns> {
    const PLANTS: [&str; 12] = [
        "glow_lichen",
        "moss_block",
        "moss_carpet",
        "cave_vines",
        "cave_vines_plant",
        "vine",
        "spore_blossom",
        "azalea",
        "flowering_azalea",
        "hanging_roots",
        "small_dripleaf",
        "big_dripleaf",
    ];
    const WOOD: [&str; 6] = ["_planks", "_log", "_wood", "_fence", "_wool", "_carpet"];
    if PLANTS.contains(&n) || n == "big_dripleaf_stem" {
        Some(Burns::Plant)
    } else if WOOD.iter().any(|w| n.ends_with(w)) && n != "moss_carpet" {
        Some(Burns::Wood)
    } else {
        None
    }
}

fn info(name: &str) -> Info {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    let kind = material::material(name).kind;
    let class = match kind {
        _ if n == "lava" => LAVA,
        Kind::Air | Kind::Cover => AIR,
        Kind::Water | Kind::WaterPlant => WATER,
        Kind::Solid | Kind::Trunk | Kind::Foliage => SOLID,
    };
    Info {
        class,
        terrain: class == SOLID && kind == Kind::Solid,
        ore: n.ends_with("_ore"),
        burns: burns(n),
        dressing: dressing(n),
        cover: kind == Kind::Cover,
    }
}

/// Names (blocks or biomes) to shared ids, for every thread.
#[derive(Debug, Default)]
pub(crate) struct Names {
    table: Mutex<(Vec<String>, FxHashMap<String, u16>)>,
}

impl Names {
    fn id(&self, name: &str) -> u16 {
        let mut t = self.table.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(id) = t.1.get(name) {
            return *id;
        }
        let id = u16::try_from(t.0.len()).unwrap_or(u16::MAX);
        t.0.push(name.to_owned());
        t.1.insert(name.to_owned(), id);
        id
    }

    /// Every name so far, indexed by id.
    pub(crate) fn all(&self) -> Vec<String> {
        self.table
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .clone()
    }
}

/// A worker's scratch and its caches of the shared names.
#[derive(Debug, Default)]
struct Worker {
    loader: Loader,
    unpacked: Vec<u16>,
    ids: Vec<u16>,
    blocks: FxHashMap<String, (u16, Info)>,
    biomes: FxHashMap<String, u16>,
    /// Info by block id for the chunk at hand.
    infos: Vec<Info>,
}

/// The loaded area.
#[derive(Debug)]
pub(crate) struct Grid {
    pub(crate) x0: i32,
    pub(crate) z0: i32,
    pub(crate) w: usize,
    pub(crate) d: usize,
    pub(crate) h: usize,
    /// Block y of the lowest layer.
    pub(crate) ymin: i32,
    /// One byte per block, indexed `(y * d + z) * w + x`.
    pub(crate) cells: Vec<u8>,
    /// Layer of each column's ground (its highest terrain block), -1 if none or not loaded.
    pub(crate) ground: Vec<i16>,
    /// Columns of loaded chunks.
    pub(crate) columns: u64,
}

impl Grid {
    pub(crate) fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        (y * self.d + z) * self.w + x
    }

    pub(crate) fn xyz(&self, i: usize) -> (usize, usize, usize) {
        (i % self.w, i / (self.w * self.d), (i / self.w) % self.d)
    }

    pub(crate) fn class(&self, i: usize) -> u8 {
        self.cells[i] & CLASS
    }

    /// Below ground and of class `class`.
    pub(crate) fn under(&self, i: usize, class: u8) -> bool {
        self.cells[i] & (SKY | CLASS) == class
    }

    /// The 6 neighbours of cell `i` inside the grid.
    pub(crate) fn neighbours(&self, i: usize) -> impl Iterator<Item = usize> + use<> {
        let (x, y, z) = self.xyz(i);
        let (w, layer) = (self.w, self.w * self.d);
        [
            (x > 0).then(|| i - 1),
            (x + 1 < self.w).then(|| i + 1),
            (z > 0).then(|| i - w),
            (z + 1 < self.d).then(|| i + w),
            (y > 0).then(|| i - layer),
            (y + 1 < self.h).then(|| i + layer),
        ]
        .into_iter()
        .flatten()
    }

    /// Area in km² of the loaded columns.
    #[expect(
        clippy::cast_precision_loss,
        reason = "column counts stay far below 2^52"
    )]
    pub(crate) fn km2(&self) -> f64 {
        self.columns as f64 / 1e6
    }

    /// Block coordinates of a cell.
    pub(crate) fn block(&self, i: usize) -> [i32; 3] {
        let (x, y, z) = self.xyz(i);
        [
            self.x0 + to_i32(x),
            self.ymin + to_i32(y),
            self.z0 + to_i32(z),
        ]
    }
}

pub(crate) fn to_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// What loading counts besides the grid.
#[derive(Debug, Default)]
pub(crate) struct Tally {
    /// Blocks below ground, by block id.
    pub(crate) blocks: FxHashMap<u16, u64>,
    /// Volume and cave air at least 16 blocks below ground, by biome id.
    pub(crate) biomes: FxHashMap<u16, (u64, u64)>,
    /// Ore blocks below ground: cell and block id.
    pub(crate) ores: Vec<(u32, u16)>,
    /// Burning blocks below ground: cell and what burns.
    pub(crate) burning: Vec<(u32, Burns)>,
    /// Cells of flowing or falling water (falls), anywhere.
    pub(crate) flowing: Vec<u32>,
    /// Cells of cover blocks that are not waterlogged (plants, snow layers), anywhere.
    pub(crate) cover: Vec<u32>,
    /// Structure pieces whose start lies in the area: structure, lowest and highest block.
    pub(crate) pieces: Vec<(String, [i32; 3], [i32; 3])>,
    /// Dressing blocks at least 8 below ground per cube (key `cube_key`) and group.
    pub(crate) dressing: FxHashMap<u32, [u16; DRESSING.len()]>,
    /// Structure starts by name.
    pub(crate) starts: FxHashMap<String, u64>,
    /// Block ids of each slice layer (`u16::MAX` outside the loaded chunks).
    pub(crate) slices: Vec<Vec<u16>>,
    pub(crate) block_names: Vec<String>,
    pub(crate) biome_names: Vec<String>,
}

/// Key of the dressing cube of a cell.
pub(crate) fn cube_key(g: &Grid, x: usize, y: usize, z: usize) -> u32 {
    let (cw, cd) = (g.w.div_ceil(CUBE), g.d.div_ceil(CUBE));
    u32::try_from(((y / CUBE) * cd + z / CUBE) * cw + x / CUBE).unwrap_or(u32::MAX)
}

/// One chunk as loaded by a worker: columns `(lz, lx)` inside the area only.
struct Part {
    pos: (i32, i32),
    /// Cells, indexed `(y * 16 + lz) * 16 + lx`.
    cells: Vec<u8>,
    ground: [i16; 256],
    inside: [bool; 256],
    /// Blocks below ground by block id.
    blocks: Vec<u32>,
    biomes: FxHashMap<u16, (u32, u32)>,
    ores: Vec<(u32, u16)>,
    burning: Vec<(u32, Burns)>,
    flowing: Vec<u32>,
    cover: Vec<u32>,
    pieces: Vec<(String, [i32; 3], [i32; 3])>,
    /// Dressing: column of the cube's corner, its lowest layer, count, group.
    dressing: Vec<(usize, usize, usize, u8)>,
    starts: Vec<String>,
    slices: Vec<[u16; 256]>,
}

/// The layer range `(ymin, h)` of the world's chunks, from the first stored chunk in the area.
fn layers(world: &World, area: Area) -> Option<(i32, usize)> {
    let mut loader = Loader::default();
    area.chunks().find_map(|(cx, cz)| {
        let chunk = loader.chunk(world, cx, cz)?;
        let lo = i32::from(chunk.sections.first()?.y) * 16;
        let hi = i32::from(chunk.sections.last()?.y) * 16 + 16;
        Some((lo, usize::try_from(hi - lo).ok()?))
    })
}

/// Loads `area` of `world` on `threads` threads; `slices` are block y of plan views to keep.
pub(crate) fn load(
    world: &World,
    area: Area,
    slices: &[i32],
    threads: usize,
) -> Result<(Grid, Tally), Box<dyn std::error::Error>> {
    let (ymin, h) = layers(world, area).ok_or("no generated chunks in the area")?;
    let (w, d) = (area.width as usize, area.depth as usize);
    if w * d * h > u32::MAX as usize {
        return Err(format!("area too large for one census: {w} × {d} × {h} blocks").into());
    }
    let mut grid = Grid {
        x0: area.x0,
        z0: area.z0,
        w,
        d,
        h,
        ymin,
        cells: vec![MISSING; w * d * h],
        ground: vec![-1; w * d],
        columns: 0,
    };
    let keep: Vec<usize> = slices
        .iter()
        .filter_map(|y| usize::try_from(y - ymin).ok().filter(|l| *l < h))
        .collect();
    let mut tally = Tally {
        slices: vec![vec![u16::MAX; w * d]; keep.len()],
        ..Tally::default()
    };
    let ctx = Ctx {
        world,
        area,
        ymin,
        h,
        blocks: Names::default(),
        biomes: Names::default(),
        keep,
    };
    let chunks: Vec<(i32, i32)> = area.chunks().collect();
    let work = |worker: &mut Worker, job: usize| ctx.part(worker, chunks[job]);
    parallel(chunks.len(), threads, Worker::default, work, |_, part| {
        if let Some(part) = part {
            merge(&mut grid, &mut tally, &part);
        }
    });
    tally.block_names = ctx.blocks.all();
    tally.biome_names = ctx.biomes.all();
    Ok((grid, tally))
}

fn merge(grid: &mut Grid, tally: &mut Tally, part: &Part) {
    let bx = part.pos.0 * 16 - grid.x0;
    let bz = part.pos.1 * 16 - grid.z0;
    let column = |c: usize| {
        (
            usize::try_from(bx + to_i32(c & 15)).unwrap_or(0),
            usize::try_from(bz + to_i32(c >> 4)).unwrap_or(0),
        )
    };
    for c in (0..256).filter(|c| part.inside[*c]) {
        let (x, z) = column(c);
        grid.columns += 1;
        grid.ground[z * grid.w + x] = part.ground[c];
        for y in 0..grid.h {
            let i = grid.idx(x, y, z);
            grid.cells[i] = part.cells[y * 256 + c];
        }
        for (slice, ids) in tally.slices.iter_mut().zip(&part.slices) {
            slice[z * grid.w + x] = ids[c];
        }
    }
    for (id, n) in part.blocks.iter().enumerate().filter(|(_, n)| **n > 0) {
        *tally
            .blocks
            .entry(u16::try_from(id).unwrap_or(u16::MAX))
            .or_default() += u64::from(*n);
    }
    for (id, (v, a)) in &part.biomes {
        let e = tally.biomes.entry(*id).or_default();
        e.0 += u64::from(*v);
        e.1 += u64::from(*a);
    }
    for &(local, id) in &part.ores {
        let local = local as usize;
        let (x, z) = column(local & 255);
        let i = grid.idx(x, local >> 8, z);
        tally.ores.push((u32::try_from(i).unwrap_or(0), id));
    }
    for &(local, burns) in &part.burning {
        let local = local as usize;
        let (x, z) = column(local & 255);
        let i = grid.idx(x, local >> 8, z);
        tally.burning.push((u32::try_from(i).unwrap_or(0), burns));
    }
    for &local in &part.flowing {
        let local = local as usize;
        let (x, z) = column(local & 255);
        let i = grid.idx(x, local >> 8, z);
        tally.flowing.push(u32::try_from(i).unwrap_or(0));
    }
    for &local in &part.cover {
        let local = local as usize;
        let (x, z) = column(local & 255);
        let i = grid.idx(x, local >> 8, z);
        tally.cover.push(u32::try_from(i).unwrap_or(0));
    }
    tally.pieces.extend(part.pieces.iter().cloned());
    for &(c, y, n, group) in &part.dressing {
        let (x, z) = column(c);
        let counts = tally.dressing.entry(cube_key(grid, x, y, z)).or_default();
        let slot = &mut counts[usize::from(group)];
        *slot = slot.saturating_add(u16::try_from(n).unwrap_or(u16::MAX));
    }
    for name in &part.starts {
        *tally.starts.entry(name.clone()).or_default() += 1;
    }
}

/// What every worker shares.
struct Ctx<'a> {
    world: &'a World,
    area: Area,
    ymin: i32,
    h: usize,
    blocks: Names,
    biomes: Names,
    /// Layers of the slices.
    keep: Vec<usize>,
}

impl Ctx<'_> {
    /// Fills the worker's block ids of the chunk (layer by layer) and the biome id of each
    /// 4 × 4 × 4 cell (`(layer / 4) * 16 + (lz / 4) * 4 + lx / 4`).
    fn read(&self, worker: &mut Worker, chunk: &soulgen_anvil::Chunk<'_>) -> Vec<u16> {
        let h = self.h;
        let air = self.block(worker, "minecraft:air");
        worker.ids.clear();
        worker.ids.resize(h * 256, air);
        worker.unpacked.resize(SECTION_BLOCKS, 0);
        let mut cell_biomes = vec![u16::MAX; h.div_ceil(4) * 16];
        for s in &chunk.sections {
            let Ok(base) = usize::try_from(i32::from(s.y) * 16 - self.ymin) else {
                continue;
            };
            if base >= h {
                continue;
            }
            let palette: Vec<u16> = s
                .blocks
                .palette
                .iter()
                .map(|b| {
                    let wet = b.property("waterlogged") == Some("true");
                    let flowing = b.name == "minecraft:water"
                        && b.property("level").is_some_and(|l| l != "0");
                    self.block(worker, b.name)
                        | if wet { WATERLOGGED } else { 0 }
                        | if flowing { FLOWING } else { 0 }
                })
                .collect();
            if s.blocks.is_uniform() {
                worker.unpacked.fill(0);
            } else {
                s.blocks.unpack(&mut worker.unpacked);
            }
            let end = ((h - base) * 256).min(SECTION_BLOCKS);
            for (out, p) in worker.ids[base * 256..base * 256 + end]
                .iter_mut()
                .zip(&worker.unpacked)
            {
                *out = palette[usize::from(*p)];
            }
            for cell in 0..64 {
                let (bx, bz, by) = (cell & 3, (cell >> 2) & 3, cell >> 4);
                let b = s.biomes.index(s.biome_index(bx * 4, by * 4, bz * 4));
                let Some(name) = s.biomes.palette.get(b) else {
                    continue;
                };
                let id = if let Some(id) = worker.biomes.get(*name) {
                    *id
                } else {
                    let id = self.biomes.id(name);
                    worker.biomes.insert((*name).to_owned(), id);
                    id
                };
                if let Some(slot) = cell_biomes.get_mut((base / 4 + by) * 16 + bz * 4 + bx) {
                    *slot = id;
                }
            }
        }
        cell_biomes
    }

    /// The id of a block name; notes its info in the worker.
    fn block(&self, worker: &mut Worker, name: &str) -> u16 {
        let (id, info) = if let Some(known) = worker.blocks.get(name) {
            *known
        } else {
            let known = (self.blocks.id(name), info(name));
            worker.blocks.insert(name.to_owned(), known);
            known
        };
        let i = usize::from(id);
        if worker.infos.len() <= i {
            worker.infos.resize(i + 1, AIR_INFO);
        }
        worker.infos[i] = info;
        id
    }

    /// Loads and classifies one chunk; `None` if it is missing or not fully generated.
    fn part(&self, worker: &mut Worker, (cx, cz): (i32, i32)) -> Option<Part> {
        let mut loader = std::mem::take(&mut worker.loader);
        let read = loader.chunk(self.world, cx, cz).and_then(|chunk| {
            chunk.status.ends_with("full").then(|| {
                let pieces: Vec<(String, [i32; 3], [i32; 3])> = chunk
                    .pieces
                    .iter()
                    .map(|p| (p.structure.to_owned(), p.min, p.max))
                    .collect();
                let mut starts: Vec<String> = pieces.iter().map(|p| p.0.clone()).collect();
                starts.sort_unstable();
                starts.dedup();
                (self.read(worker, &chunk), starts, pieces)
            })
        });
        worker.loader = loader;
        let (cell_biomes, starts, pieces) = read?;
        let h = self.h;
        let mut part = Part {
            pos: (cx, cz),
            cells: vec![MISSING; h * 256],
            ground: [-1; 256],
            inside: [false; 256],
            blocks: vec![0; worker.infos.len()],
            biomes: FxHashMap::default(),
            ores: Vec::new(),
            burning: Vec::new(),
            flowing: Vec::new(),
            cover: Vec::new(),
            pieces,
            dressing: Vec::new(),
            starts,
            slices: vec![[u16::MAX; 256]; self.keep.len()],
        };
        let infos = &worker.infos;
        let ids = &worker.ids;
        let info = |id: u16| {
            let f = infos
                .get(usize::from(id & !(WATERLOGGED | FLOWING)))
                .copied()
                .unwrap_or(AIR_INFO);
            if id & WATERLOGGED == 0 || f.class == SOLID && f.terrain {
                f
            } else {
                Info { class: WATER, ..f }
            }
        };
        let mut dressing: FxHashMap<(usize, usize, u8), usize> = FxHashMap::default();
        for c in 0..256 {
            let (x, z) = (cx * 16 + to_i32(c & 15), cz * 16 + to_i32(c >> 4));
            if x < self.area.x0 || x >= self.area.x1() || z < self.area.z0 || z >= self.area.z1() {
                continue;
            }
            part.inside[c] = true;
            let ground = (0..h).rev().find(|y| info(ids[y * 256 + c]).terrain);
            part.ground[c] = ground.map_or(-1, |g| i16::try_from(g).unwrap_or(i16::MAX));
            for y in 0..h {
                let wet_id = ids[y * 256 + c];
                let (id, f) = (wet_id & !(WATERLOGGED | FLOWING), info(wet_id));
                if wet_id & FLOWING != 0 {
                    part.flowing.push(u32::try_from(y * 256 + c).unwrap_or(0));
                }
                if f.class == AIR && f.cover {
                    part.cover.push(u32::try_from(y * 256 + c).unwrap_or(0));
                }
                let Some(depth) = ground.and_then(|g| g.checked_sub(y)) else {
                    part.cells[y * 256 + c] = f.class | SKY;
                    continue;
                };
                part.cells[y * 256 + c] = f.class;
                part.blocks[usize::from(id)] += 1;
                if depth >= 16 {
                    let b = cell_biomes[(y / 4) * 16 + ((c >> 4) / 4) * 4 + (c & 15) / 4];
                    let e = part.biomes.entry(b).or_default();
                    e.0 += 1;
                    e.1 += u32::from(f.class == AIR);
                }
                if f.ore {
                    part.ores
                        .push((u32::try_from(y * 256 + c).unwrap_or(0), id));
                }
                if let Some(b) = f.burns {
                    part.burning
                        .push((u32::try_from(y * 256 + c).unwrap_or(0), b));
                }
                if let Some(group) = f.dressing.filter(|_| depth >= 8) {
                    let corner = ((c >> 4) / CUBE * CUBE) * 16 + (c & 15) / CUBE * CUBE;
                    *dressing
                        .entry((corner, y / CUBE * CUBE, group))
                        .or_default() += 1;
                }
            }
            for (slice, &layer) in part.slices.iter_mut().zip(&self.keep) {
                slice[c] = ids[layer * 256 + c] & !(WATERLOGGED | FLOWING);
            }
        }
        part.dressing = dressing
            .into_iter()
            .map(|((c, y, group), n)| (c, y, n, group))
            .collect();
        Some(part)
    }
}

const AIR_INFO: Info = Info {
    class: AIR,
    terrain: false,
    ore: false,
    burns: None,
    dressing: None,
    cover: false,
};
