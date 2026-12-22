//! The world being rendered: areas, loading chunks per thread, resolving block states and
//! biomes to shared ids, and spreading work over threads.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};

use rustc_hash::FxHashMap;
use soulgen_anvil::{
    Chunk, ChunkReader, RegionDir, RegionFile, RegionPos, SECTION_BLOCKS, Section,
};

use crate::biome;
use crate::material::{self, Kind, Material, Tint, multiply};

/// A rectangle of block columns: `x0..x0 + width`, `z0..z0 + depth`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) x0: i32,
    pub(crate) z0: i32,
    pub(crate) width: u32,
    pub(crate) depth: u32,
}

impl Area {
    /// The area of `width × depth` columns around `center`.
    pub(crate) fn centered(center: (i32, i32), (width, depth): (u32, u32)) -> Self {
        let half = |n: u32| i32::try_from(n / 2).unwrap_or(i32::MAX);
        Self {
            x0: center.0 - half(width),
            z0: center.1 - half(depth),
            width,
            depth,
        }
    }

    pub(crate) fn x1(self) -> i32 {
        self.x0 + self.width.cast_signed()
    }

    pub(crate) fn z1(self) -> i32 {
        self.z0 + self.depth.cast_signed()
    }

    /// The chunks overlapping the area, row by row.
    pub(crate) fn chunks(self) -> impl Iterator<Item = (i32, i32)> {
        let (cx0, cx1) = (self.x0 >> 4, (self.x1() - 1) >> 4);
        let (cz0, cz1) = (self.z0 >> 4, (self.z1() - 1) >> 4);
        (cz0..=cz1).flat_map(move |cz| (cx0..=cx1).map(move |cx| (cx, cz)))
    }
}

/// An opened world (its overworld region folder).
#[derive(Debug)]
pub(crate) struct World {
    dir: RegionDir,
}

impl World {
    pub(crate) fn open(path: &str) -> Result<Self, soulgen_anvil::Error> {
        Ok(Self {
            dir: RegionDir::open(path)?,
        })
    }

    /// The positions of every stored chunk.
    pub(crate) fn chunks(&self) -> Result<Vec<(i32, i32)>, soulgen_anvil::Error> {
        let mut out = Vec::new();
        for pos in self.dir.regions()? {
            let region = RegionFile::open(self.dir.file(pos))?;
            out.extend(
                region
                    .chunks()
                    .map(|(lx, lz)| (pos.x * 32 + lx.cast_signed(), pos.z * 32 + lz.cast_signed())),
            );
        }
        Ok(out)
    }

    /// The smallest area holding every stored chunk, `None` for an empty world.
    pub(crate) fn bounds(&self) -> Result<Option<Area>, soulgen_anvil::Error> {
        let mut bounds: Option<(i32, i32, i32, i32)> = None;
        for pos in self.dir.regions()? {
            let region = RegionFile::open(self.dir.file(pos))?;
            for (lx, lz) in region.chunks() {
                let (cx, cz) = (pos.x * 32 + lx.cast_signed(), pos.z * 32 + lz.cast_signed());
                let b = bounds.get_or_insert((cx, cz, cx, cz));
                *b = (b.0.min(cx), b.1.min(cz), b.2.max(cx), b.3.max(cz));
            }
        }
        Ok(bounds.map(|(x0, z0, x1, z1)| Area {
            x0: x0 * 16,
            z0: z0 * 16,
            width: ((x1 - x0 + 1) * 16).cast_unsigned(),
            depth: ((z1 - z0 + 1) * 16).cast_unsigned(),
        }))
    }
}

/// Loads chunks for one thread, keeping its last region file open.
#[derive(Debug, Default)]
pub(crate) struct Loader {
    reader: ChunkReader,
    region: Option<(RegionPos, Option<RegionFile>)>,
}

impl Loader {
    /// The chunk at chunk position `cx`, `cz`; `None` if not generated or unreadable (unreadable
    /// chunks are reported on standard error).
    pub(crate) fn chunk(&mut self, world: &World, cx: i32, cz: i32) -> Option<Chunk<'_>> {
        let pos = RegionPos {
            x: cx >> 5,
            z: cz >> 5,
        };
        if self.region.as_ref().is_none_or(|(p, _)| *p != pos) {
            let path = world.dir.file(pos);
            let file = if path.exists() {
                RegionFile::open(&path).map_err(|e| warn(cx, cz, &e)).ok()
            } else {
                None
            };
            self.region = Some((pos, file));
        }
        let region = self.region.as_mut()?.1.as_mut()?;
        let (lx, lz) = ((cx & 31).cast_unsigned(), (cz & 31).cast_unsigned());
        if !region.has_chunk(lx, lz) {
            return None;
        }
        self.reader
            .read(region, lx, lz)
            .map_err(|e| warn(cx, cz, &e))
            .ok()
            .flatten()
    }
}

fn warn(cx: i32, cz: i32, e: &soulgen_anvil::Error) {
    eprintln!("warning: chunk {cx} {cz} skipped: {e}");
}

/// Material ids of the columns of one chunk, resolved section by section.
#[derive(Debug)]
pub(crate) struct ChunkIds {
    pub(crate) pos: (i32, i32),
    /// Whether the chunk is generated to the end.
    pub(crate) full: bool,
    /// Lowest section y and the ids of each section from there up; `None` if not generated.
    pub(crate) sections: Option<(i32, Vec<Box<[Id; SECTION_BLOCKS]>>)>,
}

impl ChunkIds {
    pub(crate) fn load(
        world: &World,
        loader: &mut Loader,
        resolver: &mut Resolver<'_>,
        pos: (i32, i32),
    ) -> Self {
        let Some(chunk) = loader.chunk(world, pos.0, pos.1) else {
            return Self {
                pos,
                full: false,
                sections: None,
            };
        };
        let Some(first) = chunk.sections.first().map(|s| i32::from(s.y)) else {
            return Self {
                pos,
                full: false,
                sections: None,
            };
        };
        let full = chunk.status.ends_with("full");
        let last = chunk.sections.last().map_or(first, |s| i32::from(s.y));
        let air = resolver.air();
        let mut sections: Vec<Box<[Id; SECTION_BLOCKS]>> = (first..=last)
            .map(|_| Box::new([air; SECTION_BLOCKS]))
            .collect();
        for s in &chunk.sections {
            let i = usize::try_from(i32::from(s.y) - first).unwrap_or(0);
            resolver.section(s, &mut sections[i]);
        }
        Self {
            pos,
            full,
            sections: Some((first, sections)),
        }
    }

    /// The id at a column (`lx`, `lz` in 0..16) and block `y`, `None` outside the stored sections.
    pub(crate) fn at(&self, lx: usize, y: i32, lz: usize) -> Option<Id> {
        let (first, sections) = self.sections.as_ref()?;
        let section = sections.get(usize::try_from(y.div_euclid(16) - first).ok()?)?;
        let ly = usize::try_from(y.rem_euclid(16)).ok()?;
        Some(section[ly * 256 + lz * 16 + lx])
    }
}

/// A material or biome id shared by every thread.
pub(crate) type Id = u16;

/// The shared tables of resolved materials (block state with biome tint applied) and biomes.
#[derive(Debug, Default)]
pub(crate) struct Registry {
    tables: Mutex<Tables>,
}

#[derive(Debug, Default)]
struct Tables {
    materials: Vec<Material>,
    material_ids: FxHashMap<String, Id>,
    biomes: Vec<String>,
    biome_ids: FxHashMap<String, Id>,
}

impl Registry {
    /// Every material so far, indexed by id.
    pub(crate) fn materials(&self) -> Vec<Material> {
        self.tables
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .materials
            .clone()
    }

    /// Every biome name so far, indexed by id.
    pub(crate) fn biomes(&self) -> Vec<String> {
        self.tables
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .biomes
            .clone()
    }
}

/// Per-thread front of the [`Registry`]: resolves sections into material and biome ids.
#[derive(Debug)]
pub(crate) struct Resolver<'r> {
    registry: &'r Registry,
    materials: Vec<Material>,
    material_ids: FxHashMap<String, Id>,
    biome_ids: FxHashMap<String, Id>,
    key: String,
    /// Unpacked palette indices of the section being resolved (taken out while in use).
    blocks: Vec<u16>,
    biomes: Vec<u16>,
}

impl<'r> Resolver<'r> {
    pub(crate) fn new(registry: &'r Registry) -> Self {
        Self {
            registry,
            materials: Vec::new(),
            material_ids: FxHashMap::default(),
            biome_ids: FxHashMap::default(),
            key: String::new(),
            blocks: vec![0; SECTION_BLOCKS],
            biomes: vec![0; SECTION_BLOCKS],
        }
    }

    /// The material of an id this resolver handed out.
    pub(crate) fn material(&self, id: Id) -> Material {
        self.materials[usize::from(id)]
    }

    /// The id of a biome name.
    pub(crate) fn biome(&mut self, name: &str) -> Id {
        if let Some(id) = self.biome_ids.get(name) {
            return *id;
        }
        let mut t = self
            .registry
            .tables
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let next = t.biomes.len();
        let id = *t
            .biome_ids
            .entry(name.to_owned())
            .or_insert_with(|| Id::try_from(next).unwrap_or(Id::MAX));
        if usize::from(id) == next {
            t.biomes.push(name.to_owned());
        }
        drop(t);
        self.biome_ids.insert(name.to_owned(), id);
        id
    }

    /// The id of air.
    pub(crate) fn air(&mut self) -> Id {
        self.resolve("minecraft:air", false, "")
    }

    /// The id of block `name` (no properties) in `biome`.
    pub(crate) fn block(&mut self, name: &str, biome: &str) -> Id {
        self.resolve(name, false, biome)
    }

    /// The id of a block state in a biome.
    pub(crate) fn resolve(&mut self, name: &str, waterlogged: bool, biome: &str) -> Id {
        let base = material::material(name);
        self.key.clear();
        self.key.push_str(name);
        if waterlogged {
            self.key.push_str("~w");
        }
        if base.tint != Tint::None || (waterlogged && base.kind == Kind::Cover) {
            self.key.push('@');
            self.key.push_str(biome);
        }
        if let Some(id) = self.material_ids.get(&self.key) {
            return *id;
        }
        let mut t = self
            .registry
            .tables
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let id = if let Some(id) = t.material_ids.get(&self.key) {
            *id
        } else {
            let m = finish(base, waterlogged, biome);
            let id = Id::try_from(t.materials.len()).unwrap_or(Id::MAX);
            t.materials.push(m);
            t.material_ids.insert(self.key.clone(), id);
            id
        };
        if self.materials.len() < t.materials.len() {
            let have = self.materials.len();
            self.materials.extend_from_slice(&t.materials[have..]);
        }
        drop(t);
        self.material_ids.insert(self.key.clone(), id);
        id
    }

    /// Material ids of every block of a section, indexed `y * 256 + z * 16 + x`.
    pub(crate) fn section(&mut self, section: &Section<'_>, out: &mut [Id; SECTION_BLOCKS]) {
        let blocks = &section.blocks;
        let biomes = &section.biomes;
        if blocks.is_uniform() && biomes.is_uniform() {
            let state = &blocks.palette[0];
            let id = self.resolve(
                state.name,
                state.property("waterlogged") == Some("true"),
                biomes.palette[0],
            );
            out.fill(id);
            return;
        }
        let mut blocks_idx = std::mem::take(&mut self.blocks);
        let mut biomes_idx = std::mem::take(&mut self.biomes);
        blocks_idx.resize(SECTION_BLOCKS, 0);
        biomes_idx.resize(SECTION_BLOCKS, 0);
        blocks.unpack(&mut blocks_idx);
        biomes.unpack(&mut biomes_idx);
        let (np, nb) = (blocks.palette.len(), biomes.palette.len());
        let mut combos: Vec<Option<Id>> = vec![None; np * nb];
        for (i, slot) in out.iter_mut().enumerate() {
            let p = usize::from(blocks_idx[i]);
            let b = usize::from(biomes_idx[section.biome_index(i & 15, i >> 8, (i >> 4) & 15)]);
            *slot = if let Some(id) = combos[p * nb + b] {
                id
            } else {
                let state = &blocks.palette[p];
                let waterlogged = state.property("waterlogged") == Some("true");
                let id = self.resolve(state.name, waterlogged, biomes.palette[b]);
                combos[p * nb + b] = Some(id);
                id
            };
        }
        self.blocks = blocks_idx;
        self.biomes = biomes_idx;
    }

    /// Biome ids of a section's palette and the palette index per block.
    pub(crate) fn section_biomes(&mut self, section: &Section<'_>) -> Vec<Id> {
        section
            .biomes
            .palette
            .iter()
            .map(|name| self.biome(name))
            .collect()
    }
}

/// Applies the biome tint and waterlogging to a block's material.
fn finish(mut m: Material, waterlogged: bool, biome: &str) -> Material {
    let colors = biome::colors(biome);
    if waterlogged && m.kind == Kind::Cover {
        m = material::WATER;
    }
    let tint = match m.tint {
        Tint::None => return m,
        Tint::Grass => colors.grass,
        Tint::Foliage => colors.foliage,
        Tint::Water => colors.water,
    };
    m.top = multiply(m.top, tint);
    if m.kind != Kind::Solid {
        m.side = multiply(m.side, tint);
    }
    m
}

/// Runs `work` for jobs `0..jobs` on `threads` threads and hands each result to `sink` on
/// this thread as soon as it is done (in any order). At most a few results wait at once.
pub(crate) fn parallel<S, T>(
    jobs: usize,
    threads: usize,
    init: impl Fn() -> S + Sync,
    work: impl Fn(&mut S, usize) -> T + Sync,
    mut sink: impl FnMut(usize, T),
) where
    T: Send,
{
    let next = AtomicUsize::new(0);
    let threads = threads.clamp(1, jobs.max(1));
    let (tx, rx) = mpsc::sync_channel(threads * 2);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let tx = tx.clone();
            let (next, init, work) = (&next, &init, &work);
            scope.spawn(move || {
                let mut state = init();
                loop {
                    let job = next.fetch_add(1, Ordering::Relaxed);
                    if job >= jobs || tx.send((job, work(&mut state, job))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for (job, result) in rx {
            sink(job, result);
        }
    });
}
