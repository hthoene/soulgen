//! SoulGen's trees in the built-in structures: a world compared with the same world generated
//! without SoulGen's populate step. Every block of a tree or huge mushroom (logs, wood, leaves,
//! mushroom blocks and stems) that differs from the baseline inside a structure
//! piece, or within `margin` blocks of one, is one SoulGen grew there (or one a piece placed
//! later left of it). Only these blocks count: SoulGen's worlds leave trees to SoulGen, so the
//! baseline's Vanilla features place none, while other features depend on the order chunks are
//! generated in, which differs from run to run. Pieces come from the start chunks of the world;
//! every region is compared on its own thread.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use rayon::prelude::*;
use soulgen_anvil::{BlockState, Chunk, ChunkReader, RegionDir, RegionFile, RegionPos};

use crate::error::{Error, Result};

/// The endings of the block names of trees and huge mushrooms.
const GROWN: [&str; 5] = [
    "_log",
    "_wood",
    "_leaves",
    "mushroom_stem",
    "_mushroom_block",
];

/// Examples of differing blocks a report keeps.
const KEPT_EXAMPLES: usize = 12;

/// One structure piece: its structure and box (inclusive), grown by the margin.
#[derive(Debug, Clone)]
struct Piece {
    structure: String,
    min: [i32; 3],
    max: [i32; 3],
}

/// What a comparison found.
#[derive(Debug, Default)]
pub(crate) struct Report {
    /// Pieces per structure.
    pub(crate) pieces: BTreeMap<String, u64>,
    /// Chunks compared (reached by a piece, full in both worlds).
    pub(crate) chunks: u64,
    /// Chunks reached by a piece but missing or unfinished in either world.
    pub(crate) skipped: u64,
    /// Differing blocks per structure.
    pub(crate) inside: BTreeMap<String, u64>,
    /// Differing blocks per block name in the world.
    pub(crate) blocks: BTreeMap<String, u64>,
    /// Some differing blocks: structure, position, block in the world and in the baseline.
    pub(crate) examples: Vec<(String, [i32; 3], String, String)>,
}

impl Report {
    /// Differing blocks in all.
    pub(crate) fn total(&self) -> u64 {
        self.inside.values().sum()
    }

    fn merge(mut self, other: Self) -> Self {
        self.chunks += other.chunks;
        self.skipped += other.skipped;
        for (k, v) in other.inside {
            *self.inside.entry(k).or_default() += v;
        }
        for (k, v) in other.blocks {
            *self.blocks.entry(k).or_default() += v;
        }
        let room = KEPT_EXAMPLES.saturating_sub(self.examples.len());
        self.examples.extend(other.examples.into_iter().take(room));
        self
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pieces: u64 = self.pieces.values().sum();
        writeln!(
            f,
            "{pieces} structure pieces, {} chunks compared ({} skipped)",
            self.chunks, self.skipped
        )?;
        for (structure, n) in &self.pieces {
            let inside = self.inside.get(structure).copied().unwrap_or(0);
            writeln!(
                f,
                "  {structure}: {n} pieces, {inside} blocks of SoulGen's trees"
            )?;
        }
        writeln!(
            f,
            "Blocks of SoulGen's trees in structures: {}",
            self.total()
        )?;
        let mut blocks: Vec<_> = self.blocks.iter().collect();
        blocks.sort_by(|a, b| b.1.cmp(a.1));
        for (name, n) in blocks.iter().take(10) {
            writeln!(f, "  {name}: {n}")?;
        }
        for (structure, [x, y, z], new, old) in &self.examples {
            writeln!(f, "  e.g. {structure} at {x} {y} {z}: {new} (was {old})")?;
        }
        Ok(())
    }
}

/// Compares `world` with `baseline` (the same seed without SoulGen's populate step) inside the
/// structure pieces of `world`, grown by `margin` blocks.
pub(crate) fn compare(world: &Path, baseline: &Path, margin: i32) -> Result<Report> {
    let dir = RegionDir::open(world).map_err(|e| Error::at(world, e))?;
    let base = RegionDir::open(baseline).map_err(|e| Error::at(baseline, e))?;
    let regions = dir.regions().map_err(|e| Error::at(world, e))?;
    let pieces: Vec<Piece> = regions
        .par_iter()
        .map(|&pos| region_pieces(&dir, pos, margin))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();
    let mut report = Report::default();
    for piece in &pieces {
        *report.pieces.entry(piece.structure.clone()).or_default() += 1;
    }
    let found = regions
        .par_iter()
        .map(|&pos| compare_region(&dir, &base, pos, &pieces))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .fold(Report::default(), Report::merge);
    report.chunks = found.chunks;
    report.skipped = found.skipped;
    report.inside = found.inside;
    report.blocks = found.blocks;
    report.examples = found.examples;
    Ok(report)
}

/// The pieces of the starts in one region, grown by `margin`.
fn region_pieces(dir: &RegionDir, pos: RegionPos, margin: i32) -> Result<Vec<Piece>> {
    let path = dir.file(pos);
    let mut region = RegionFile::open(&path).map_err(|e| Error::at(&path, e))?;
    let stored: Vec<_> = region.chunks().collect();
    let mut reader = ChunkReader::new();
    let mut pieces = Vec::new();
    for (lx, lz) in stored {
        let Some(chunk) = reader
            .read(&mut region, lx, lz)
            .map_err(|e| Error::at(&path, e))?
        else {
            continue;
        };
        pieces.extend(chunk.pieces.iter().map(|p| Piece {
            structure: p.structure.to_owned(),
            min: p.min.map(|v| v - margin),
            max: p.max.map(|v| v + margin),
        }));
    }
    Ok(pieces)
}

/// The differing blocks inside `pieces` in the chunks of one region.
fn compare_region(
    dir: &RegionDir,
    base: &RegionDir,
    pos: RegionPos,
    pieces: &[Piece],
) -> Result<Report> {
    let mut report = Report::default();
    let (x0, z0) = (pos.x * 512, pos.z * 512);
    let reaching: Vec<&Piece> = pieces
        .iter()
        .filter(|p| p.max[0] >= x0 && p.min[0] < x0 + 512 && p.max[2] >= z0 && p.min[2] < z0 + 512)
        .collect();
    if reaching.is_empty() {
        return Ok(report);
    }
    let (path, base_path) = (dir.file(pos), base.file(pos));
    let mut region = RegionFile::open(&path).map_err(|e| Error::at(&path, e))?;
    let mut base_region = RegionFile::open(&base_path).ok();
    let (mut reader, mut base_reader) = (ChunkReader::new(), ChunkReader::new());
    for lz in 0..32_u8 {
        for lx in 0..32_u8 {
            let (cx, cz) = (x0 + i32::from(lx) * 16, z0 + i32::from(lz) * 16);
            let here: Vec<&Piece> = reaching
                .iter()
                .copied()
                .filter(|p| {
                    p.max[0] >= cx && p.min[0] < cx + 16 && p.max[2] >= cz && p.min[2] < cz + 16
                })
                .collect();
            if here.is_empty() {
                continue;
            }
            let (lx, lz) = (u32::from(lx), u32::from(lz));
            let chunk = reader
                .read(&mut region, lx, lz)
                .map_err(|e| Error::at(&path, e))?;
            let old = match base_region.as_mut() {
                Some(r) => base_reader
                    .read(r, lx, lz)
                    .map_err(|e| Error::at(&base_path, e))?,
                None => None,
            };
            match (chunk, old) {
                (Some(new), Some(old)) if full(&new) && full(&old) => {
                    report.chunks += 1;
                    compare_chunk(&new, &old, (cx, cz), &here, &mut report);
                }
                _ => report.skipped += 1,
            }
        }
    }
    Ok(report)
}

/// Counts the blocks of chunk `(cx, cz)` (lowest block X and Z) inside `pieces` that differ
/// between `new` and `old`, each once.
fn compare_chunk(
    new: &Chunk<'_>,
    old: &Chunk<'_>,
    (cx, cz): (i32, i32),
    pieces: &[&Piece],
    report: &mut Report,
) {
    let Some(min_y) = new.sections.first().map(|s| i32::from(s.y) * 16) else {
        return;
    };
    let max_y = new
        .sections
        .last()
        .map_or(min_y, |s| i32::from(s.y) * 16 + 15);
    for y in min_y..=max_y {
        for z in cz..cz + 16 {
            for x in cx..cx + 16 {
                let Some(piece) = pieces.iter().find(|p| {
                    (p.min[0]..=p.max[0]).contains(&x)
                        && (p.min[1]..=p.max[1]).contains(&y)
                        && (p.min[2]..=p.max[2]).contains(&z)
                }) else {
                    continue;
                };
                let (a, b) = (block(new, x, y, z), block(old, x, y, z));
                if a == b || !a.is_some_and(|s| GROWN.iter().any(|g| s.name.ends_with(g))) {
                    continue;
                }
                let name = |s: Option<&BlockState<'_>>| s.map_or("none", |s| s.name).to_owned();
                *report.inside.entry(piece.structure.clone()).or_default() += 1;
                *report.blocks.entry(name(a)).or_default() += 1;
                if report.examples.len() < KEPT_EXAMPLES {
                    report
                        .examples
                        .push((piece.structure.clone(), [x, y, z], name(a), name(b)));
                }
            }
        }
    }
}

fn full(chunk: &Chunk<'_>) -> bool {
    chunk.status.ends_with("full")
}

/// The block at `(x, y, z)` of `chunk`, `None` where no section is stored.
fn block<'c, 'a>(chunk: &'c Chunk<'a>, x: i32, y: i32, z: i32) -> Option<&'c BlockState<'a>> {
    let section = chunk.section(i8::try_from(y >> 4).ok()?)?;
    let i = usize::try_from(((y & 15) << 8) | ((z & 15) << 4) | (x & 15)).ok()?;
    Some(section.blocks.get(i))
}
