//! Anvil region files (`r.<x>.<z>.mca`): 32 × 32 chunks, each a compressed NBT record.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use flate2::read::{GzDecoder, ZlibDecoder};

use crate::Error;
use crate::chunk::Chunk;

const SECTOR: u64 = 4096;
/// Largest uncompressed chunk accepted; Vanilla refuses to write bigger ones.
const MAX_CHUNK_BYTES: u64 = 256 * 1024 * 1024;

/// A region's position in region coordinates (block coordinate divided by 512).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RegionPos {
    /// Region x.
    pub x: i32,
    /// Region z.
    pub z: i32,
}

/// The region folder of a dimension.
#[derive(Debug, Clone)]
pub struct RegionDir {
    path: PathBuf,
}

impl RegionDir {
    /// Opens the overworld of a world folder (`dimensions/minecraft/overworld/region/` since
    /// Minecraft 26.1, `region/` before), a dimension folder or a region folder itself.
    ///
    /// # Errors
    /// The folder does not exist.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let path = [
            path.join("dimensions/minecraft/overworld/region"),
            path.join("region"),
        ]
        .into_iter()
        .find(|p| p.is_dir())
        .unwrap_or_else(|| path.to_path_buf());
        if !path.is_dir() {
            return Err(Error::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("no region folder at {}", path.display()),
            )));
        }
        Ok(Self { path })
    }

    /// The folder holding the region files.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The path of a region's file (which may not exist).
    #[must_use]
    pub fn file(&self, pos: RegionPos) -> PathBuf {
        self.path.join(format!("r.{}.{}.mca", pos.x, pos.z))
    }

    /// Every region that has a file, sorted by z, then x.
    ///
    /// # Errors
    /// The folder cannot be read.
    pub fn regions(&self) -> Result<Vec<RegionPos>, Error> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&self.path)? {
            let name = entry?.file_name();
            let Some(name) = name.to_str() else { continue };
            let mut parts = name.split('.');
            if let (Some("r"), Some(x), Some(z), Some("mca"), None) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            ) && let (Ok(x), Ok(z)) = (x.parse(), z.parse())
            {
                out.push(RegionPos { x, z });
            }
        }
        out.sort_by_key(|p| (p.z, p.x));
        Ok(out)
    }
}

/// An open region file with its chunk table.
#[derive(Debug)]
pub struct RegionFile {
    file: File,
    path: PathBuf,
    locations: Box<[u32; 1024]>,
}

impl RegionFile {
    /// Opens a region file and reads its chunk table.
    ///
    /// # Errors
    /// The file cannot be opened or is shorter than its header.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref().to_path_buf();
        let mut file = File::open(&path)?;
        let mut header = vec![0u8; 4096];
        let mut locations = Box::new([0u32; 1024]);
        // An empty file is a region without chunks (Vanilla leaves those behind).
        if file.metadata()?.len() >= SECTOR {
            file.read_exact(&mut header)?;
            for (slot, bytes) in locations.iter_mut().zip(header.as_chunks::<4>().0) {
                *slot = u32::from_be_bytes(*bytes);
            }
        }
        Ok(Self {
            file,
            path,
            locations,
        })
    }

    fn slot(lx: u32, lz: u32) -> usize {
        ((lx & 31) + (lz & 31) * 32) as usize
    }

    /// Whether the chunk at local position (0..32) is stored.
    #[must_use]
    pub fn has_chunk(&self, lx: u32, lz: u32) -> bool {
        self.locations[Self::slot(lx, lz)] >> 8 != 0
    }

    /// Local positions of every stored chunk, row by row.
    pub fn chunks(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        (0..32)
            .flat_map(|lz| (0..32).map(move |lx| (lx, lz)))
            .filter(|&(lx, lz)| self.has_chunk(lx, lz))
    }
}

/// Reads chunks with reusable buffers; keep one per thread.
#[derive(Debug, Default)]
pub struct ChunkReader {
    compressed: Vec<u8>,
    raw: Vec<u8>,
}

impl ChunkReader {
    /// A reader with empty buffers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads and decodes the chunk at local position (0..32) of a region, `None` if absent.
    ///
    /// # Errors
    /// I/O errors, unsupported compression (LZ4, custom) and corrupt chunk data.
    pub fn read(
        &mut self,
        region: &mut RegionFile,
        lx: u32,
        lz: u32,
    ) -> Result<Option<Chunk<'_>>, Error> {
        if !self.read_raw(region, lx, lz)? {
            return Ok(None);
        }
        Chunk::parse(&self.raw).map(Some)
    }

    /// Reads the uncompressed NBT of a chunk into the reader, returns whether it exists.
    fn read_raw(&mut self, region: &mut RegionFile, lx: u32, lz: u32) -> Result<bool, Error> {
        let location = region.locations[RegionFile::slot(lx, lz)];
        let (offset, sectors) = (u64::from(location >> 8), u64::from(location & 0xff));
        if offset == 0 {
            return Ok(false);
        }
        let file = &mut region.file;
        file.seek(SeekFrom::Start(offset * SECTOR))?;
        let mut head = [0u8; 5];
        file.read_exact(&mut head)?;
        let len = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
        let compression = head[4];
        if len == 0 || (compression & 0x80 == 0 && len + 4 > sectors.max(1) * SECTOR) {
            return Err(Error::Chunk("chunk length exceeds its sectors"));
        }
        self.compressed.clear();
        if compression & 0x80 != 0 {
            // Oversized chunk: the data lives in c.<x>.<z>.mcc next to the region file.
            let external = external_path(&region.path, lx, lz)?;
            File::open(external)?.read_to_end(&mut self.compressed)?;
        } else {
            file.take(len - 1).read_to_end(&mut self.compressed)?;
        }
        self.raw.clear();
        let input = self.compressed.as_slice();
        match compression & 0x7f {
            1 => GzDecoder::new(input)
                .take(MAX_CHUNK_BYTES)
                .read_to_end(&mut self.raw)?,
            2 => ZlibDecoder::new(input)
                .take(MAX_CHUNK_BYTES)
                .read_to_end(&mut self.raw)?,
            3 => {
                self.raw.extend_from_slice(input);
                input.len()
            }
            4 => return Err(Error::Chunk("LZ4 chunk compression is not supported")),
            _ => return Err(Error::Chunk("unknown chunk compression")),
        };
        Ok(true)
    }
}

/// `c.<x>.<z>.mcc` for a chunk of the region file at `path`.
fn external_path(path: &Path, lx: u32, lz: u32) -> Result<PathBuf, Error> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let mut parts = name.split('.').skip(1);
    let (Some(Ok(rx)), Some(Ok(rz))) = (
        parts.next().map(str::parse::<i32>),
        parts.next().map(str::parse::<i32>),
    ) else {
        return Err(Error::Chunk("region file name without position"));
    };
    let (cx, cz) = (rx * 32 + lx.cast_signed(), rz * 32 + lz.cast_signed());
    Ok(path.with_file_name(format!("c.{cx}.{cz}.mcc")))
}
