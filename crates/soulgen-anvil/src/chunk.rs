//! Chunks of the modern format (Minecraft 1.18 and later): sections with block state and
//! biome palettes, decoded without copying names or packed data.

use crate::Error;
use crate::nbt::{Reader, tag};

/// Blocks per section: 16 × 16 × 16, indexed `y * 256 + z * 16 + x`.
pub const SECTION_BLOCKS: usize = 4096;
/// Biome cells per section before Minecraft 26.1: 4 × 4 × 4 cells of 4³ blocks, indexed
/// `y * 16 + z * 4 + x`. Since 26.1 biomes are stored per block, like block states.
pub const SECTION_BIOMES: usize = 64;

/// One block state: its namespaced name and properties, borrowed from the chunk data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockState<'a> {
    /// Namespaced name such as `minecraft:oak_log`.
    pub name: &'a str,
    /// Property names and values in stored order, such as `("axis", "z")`. Since Minecraft
    /// 26.1 a state whose properties all have their default value is stored as its bare name,
    /// so properties missing here have their default value.
    pub properties: Vec<(&'a str, &'a str)>,
}

impl<'a> BlockState<'a> {
    /// The value of a property, if stored (see [`Self::properties`] for defaults).
    #[must_use]
    pub fn property(&self, key: &str) -> Option<&'a str> {
        self.properties
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
    }
}

/// Palette indices packed into big-endian 64-bit words, values never spanning two words
/// (the layout since Minecraft 1.16).
#[derive(Debug, Clone, Copy)]
struct Packed<'a> {
    words: &'a [u8],
    bits: u32,
}

impl Packed<'_> {
    fn per_word(self) -> usize {
        (64 / self.bits) as usize
    }

    fn word(self, i: usize) -> u64 {
        let start = i * 8;
        self.words.get(start..start + 8).map_or(0, |w| {
            let mut b = [0; 8];
            b.copy_from_slice(w);
            u64::from_be_bytes(b)
        })
    }
}

/// A paletted container: either one value for every entry or packed indices into a palette.
#[derive(Debug, Clone)]
pub struct Paletted<'a, T> {
    /// The distinct values; indices refer to it.
    pub palette: Vec<T>,
    packed: Option<Packed<'a>>,
    len: usize,
}

impl<'a, T> Paletted<'a, T> {
    fn new(
        palette: Vec<T>,
        data: Option<&'a [u8]>,
        len: usize,
        min_bits: u32,
    ) -> Result<Self, Error> {
        if palette.is_empty() {
            return Err(Error::Chunk("empty palette"));
        }
        let packed = match data {
            Some(words) if palette.len() > 1 => {
                // Vanilla sizes the indices from the palette; data written with another width
                // (seen from other tools) is read with the width its length implies.
                let word_count = words.len() / 8;
                let words_for = |bits: u32| len.div_ceil((64 / bits) as usize);
                let from_palette = (palette.len() - 1).bit_width().max(min_bits);
                let bits = if words_for(from_palette) == word_count {
                    from_palette
                } else {
                    (min_bits..=32)
                        .find(|b| words_for(*b) == word_count)
                        .ok_or(Error::Chunk("packed data does not match its palette"))?
                };
                Some(Packed { words, bits })
            }
            _ => None,
        };
        Ok(Self {
            palette,
            packed,
            len,
        })
    }

    /// Number of entries (4096 blocks or 64 biome cells).
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Always false: a container has at least one entry.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether every entry has the same value (`palette[0]`).
    #[must_use]
    pub fn is_uniform(&self) -> bool {
        self.packed.is_none()
    }

    /// The palette index of entry `i`. Out-of-palette indices of corrupt data become 0.
    #[must_use]
    pub fn index(&self, i: usize) -> usize {
        let Some(p) = self.packed else { return 0 };
        let per_word = p.per_word();
        let shift = (i % per_word) * p.bits as usize;
        let value = (p.word(i / per_word) >> shift) & ((1 << p.bits) - 1);
        usize::try_from(value)
            .ok()
            .filter(|v| *v < self.palette.len())
            .unwrap_or(0)
    }

    /// The value of entry `i`.
    #[must_use]
    pub fn get(&self, i: usize) -> &T {
        &self.palette[self.index(i)]
    }

    /// Writes the palette index of every entry into `out` (at most [`Self::len`] entries).
    pub fn unpack(&self, out: &mut [u16]) {
        let n = self.len.min(out.len());
        let out = &mut out[..n];
        let Some(p) = self.packed else {
            out.fill(0);
            return;
        };
        let mask = (1u64 << p.bits) - 1;
        let palette_len = self.palette.len();
        for (w, chunk) in out.chunks_mut(p.per_word()).enumerate() {
            let mut word = p.word(w);
            for slot in chunk {
                *slot = u16::try_from(word & mask)
                    .ok()
                    .filter(|v| usize::from(*v) < palette_len)
                    .unwrap_or(0);
                word >>= p.bits;
            }
        }
    }
}

/// One 16 × 16 × 16 section of a chunk.
#[derive(Debug, Clone)]
pub struct Section<'a> {
    /// Section y (block y divided by 16).
    pub y: i8,
    /// Block states, indexed `y * 256 + z * 16 + x`.
    pub blocks: Paletted<'a, BlockState<'a>>,
    /// Biome names, per block like [`Self::blocks`] (26.1 and later, `len() == 4096`) or per
    /// 4³ cell (`len() == 64`, indexed `y * 16 + z * 4 + x`); [`Self::biome_index`] hides it.
    pub biomes: Paletted<'a, &'a str>,
}

impl Section<'_> {
    /// The index into [`Self::biomes`] of the block at section-local `x`, `y`, `z` (0..16).
    #[must_use]
    pub fn biome_index(&self, x: usize, y: usize, z: usize) -> usize {
        if self.biomes.len() == SECTION_BLOCKS {
            y * 256 + z * 16 + x
        } else {
            (y / 4) * 16 + (z / 4) * 4 + x / 4
        }
    }
}

/// A chunk with its sections sorted by y.
#[derive(Debug, Clone)]
pub struct Chunk<'a> {
    /// Chunk x (block x divided by 16).
    pub x: i32,
    /// Chunk z (block z divided by 16).
    pub z: i32,
    /// Data version of the Minecraft version that wrote it.
    pub data_version: i32,
    /// Generation status, such as `minecraft:full`.
    pub status: &'a str,
    /// Sections that have block data, sorted by y, lowest first.
    pub sections: Vec<Section<'a>>,
    /// The pieces of the structures whose start is this chunk.
    pub pieces: Vec<Piece<'a>>,
}

/// One piece of a structure, as its start chunk stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece<'a> {
    /// The structure, such as `minecraft:pillager_outpost`.
    pub structure: &'a str,
    /// Its lowest block X, Y and Z.
    pub min: [i32; 3],
    /// Its highest block X, Y and Z.
    pub max: [i32; 3],
}

impl<'a> Chunk<'a> {
    /// Decodes a chunk from its uncompressed NBT.
    ///
    /// # Errors
    /// Corrupt NBT, the pre-1.18 format, or palettes that do not match their data.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader::new(bytes);
        r.root()?;
        let mut chunk = Chunk {
            x: 0,
            z: 0,
            data_version: 0,
            status: "",
            sections: Vec::new(),
            pieces: Vec::new(),
        };
        let mut seen_pos = (false, false);
        while let Some((id, name)) = r.next_field()? {
            match (id, name) {
                (tag::INT, "DataVersion") => chunk.data_version = r.i32()?,
                (tag::INT, "xPos") => (chunk.x, seen_pos.0) = (r.i32()?, true),
                (tag::INT, "zPos") => (chunk.z, seen_pos.1) = (r.i32()?, true),
                (tag::STRING, "Status" | "status") => chunk.status = r.string()?,
                (tag::LIST, "sections") => chunk.sections = parse_sections(&mut r)?,
                (tag::COMPOUND, "structures") => chunk.pieces = parse_structures(&mut r)?,
                (tag::COMPOUND, "Level") => {
                    return Err(Error::Chunk("pre-1.18 chunk format is not supported"));
                }
                _ => r.skip(id)?,
            }
        }
        if !(seen_pos.0 && seen_pos.1) {
            return Err(Error::Chunk("chunk without position"));
        }
        chunk.sections.sort_by_key(|s| s.y);
        Ok(chunk)
    }

    /// The section at section y, if stored.
    #[must_use]
    pub fn section(&self, y: i8) -> Option<&Section<'a>> {
        self.sections
            .binary_search_by_key(&y, |s| s.y)
            .ok()
            .map(|i| &self.sections[i])
    }
}

/// The pieces of the starts in a chunk's `structures` compound.
fn parse_structures<'a>(r: &mut Reader<'a>) -> Result<Vec<Piece<'a>>, Error> {
    let mut pieces = Vec::new();
    while let Some((id, name)) = r.next_field()? {
        if (id, name) != (tag::COMPOUND, "starts") {
            r.skip(id)?;
            continue;
        }
        while let Some((id, structure)) = r.next_field()? {
            if id != tag::COMPOUND {
                r.skip(id)?;
                continue;
            }
            while let Some((id, name)) = r.next_field()? {
                if (id, name) != (tag::LIST, "Children") {
                    r.skip(id)?;
                    continue;
                }
                let (id, len) = r.list_header()?;
                for _ in 0..len {
                    if id != tag::COMPOUND {
                        return Err(Error::Chunk("structure children are not compounds"));
                    }
                    while let Some((id, name)) = r.next_field()? {
                        match (id, name) {
                            (tag::INT_ARRAY, "BB") => {
                                if let [x0, y0, z0, x1, y1, z1] = r.int_array()?[..] {
                                    pieces.push(Piece {
                                        structure,
                                        min: [x0, y0, z0],
                                        max: [x1, y1, z1],
                                    });
                                }
                            }
                            _ => r.skip(id)?,
                        }
                    }
                }
            }
        }
    }
    Ok(pieces)
}

fn parse_sections<'a>(r: &mut Reader<'a>) -> Result<Vec<Section<'a>>, Error> {
    let (id, len) = r.list_header()?;
    let mut sections = Vec::with_capacity(len.min(64));
    for _ in 0..len {
        if id != tag::COMPOUND {
            return Err(Error::Chunk("sections is not a list of compounds"));
        }
        let mut y = None;
        let mut blocks = None;
        let mut biomes = None;
        while let Some((id, name)) = r.next_field()? {
            match (id, name) {
                (tag::BYTE | tag::INT, "Y") => {
                    y = i8::try_from(r.int_of(id)?).ok();
                }
                (tag::COMPOUND, "block_states") => blocks = Some(parse_blocks(r)?),
                (tag::COMPOUND, "biomes") => biomes = Some(parse_biomes(r)?),
                _ => r.skip(id)?,
            }
        }
        // Sections with only light data (above and below the world) have no blocks.
        if let (Some(y), Some(blocks)) = (y, blocks) {
            let biomes = match biomes {
                Some(b) => b,
                None => Paletted::new(vec!["minecraft:plains"], None, SECTION_BIOMES, 1)?,
            };
            sections.push(Section { y, blocks, biomes });
        }
    }
    Ok(sections)
}

fn parse_blocks<'a>(r: &mut Reader<'a>) -> Result<Paletted<'a, BlockState<'a>>, Error> {
    let mut palette = Vec::new();
    let mut data = None;
    while let Some((id, name)) = r.next_field()? {
        match (id, name) {
            (tag::LIST, "palette") => {
                let (inner, len) = r.list_header()?;
                palette.reserve(len.min(SECTION_BLOCKS));
                for _ in 0..len {
                    palette.push(match inner {
                        tag::STRING => BlockState {
                            name: r.string()?,
                            properties: Vec::new(),
                        },
                        tag::COMPOUND => parse_state(r)?,
                        _ => return Err(Error::Chunk("block palette entry is not a state")),
                    });
                }
            }
            (tag::LONG_ARRAY, "data") => data = Some(r.long_array()?),
            _ => r.skip(id)?,
        }
    }
    Paletted::new(palette, data, SECTION_BLOCKS, 4)
}

fn parse_state<'a>(r: &mut Reader<'a>) -> Result<BlockState<'a>, Error> {
    let mut state = BlockState {
        name: "",
        properties: Vec::new(),
    };
    while let Some((id, name)) = r.next_field()? {
        match (id, name) {
            // `Name` before 26.1; `id` or, wrapping a bare name in a mixed list, `` since.
            (tag::STRING, "Name" | "id" | "") => state.name = r.string()?,
            (tag::COMPOUND, "Properties" | "properties") => {
                while let Some((id, key)) = r.next_field()? {
                    if id == tag::STRING {
                        state.properties.push((key, r.string()?));
                    } else {
                        r.skip(id)?;
                    }
                }
            }
            _ => r.skip(id)?,
        }
    }
    if state.name.is_empty() {
        return Err(Error::Chunk("block state without name"));
    }
    Ok(state)
}

fn parse_biomes<'a>(r: &mut Reader<'a>) -> Result<Paletted<'a, &'a str>, Error> {
    let mut palette = Vec::new();
    let mut data = None;
    while let Some((id, name)) = r.next_field()? {
        match (id, name) {
            (tag::LIST, "palette") => {
                let (inner, len) = r.list_header()?;
                palette.reserve(len.min(SECTION_BIOMES));
                for _ in 0..len {
                    palette.push(match inner {
                        tag::STRING => r.string()?,
                        tag::COMPOUND => parse_state(r)?.name,
                        _ => return Err(Error::Chunk("biome palette entry is not a name")),
                    });
                }
            }
            (tag::LONG_ARRAY, "data") => data = Some(r.long_array()?),
            _ => r.skip(id)?,
        }
    }
    // Before 26.1 one biome per 4³ cell; since, one per block. The data length tells which.
    let len = match data {
        Some(words) if palette.len() > 1 => {
            let bits = (palette.len() - 1).bit_width();
            if words.len() / 8 == SECTION_BLOCKS.div_ceil((64 / bits) as usize) {
                SECTION_BLOCKS
            } else {
                SECTION_BIOMES
            }
        }
        _ => SECTION_BIOMES,
    };
    Paletted::new(palette, data, len, 1)
}

#[cfg(test)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    reason = "small test values"
)]
mod tests {
    use super::*;

    fn words(values: &[u64], bits: u32) -> Vec<u8> {
        let per_word = (64 / bits) as usize;
        values
            .chunks(per_word)
            .flat_map(|c| {
                let w = c
                    .iter()
                    .enumerate()
                    .fold(0u64, |w, (i, v)| w | (v << (i as u32 * bits)));
                w.to_be_bytes()
            })
            .collect()
    }

    #[test]
    fn unpacks_like_index() {
        let values: Vec<u64> = (0..4096).map(|i| (i * 7 % 17) as u64).collect();
        let data = words(&values, 5);
        let palette: Vec<u32> = (0..17).collect();
        let p = Paletted::new(palette, Some(&data), SECTION_BLOCKS, 4).unwrap();
        let mut out = vec![0u16; 4096];
        p.unpack(&mut out);
        for (i, v) in values.iter().enumerate() {
            assert_eq!(u64::from(out[i]), *v);
            assert_eq!(p.index(i) as u64, *v);
        }
    }

    #[test]
    fn single_entry_palette_is_uniform() {
        let p = Paletted::new(vec!["minecraft:air"], None, SECTION_BLOCKS, 4).unwrap();
        assert!(p.is_uniform());
        assert_eq!(*p.get(1234), "minecraft:air");
    }

    /// NBT bytes: a tag header (id and name) followed by the payload.
    fn field(out: &mut Vec<u8>, id: u8, name: &str) {
        out.push(id);
        out.extend_from_slice(&(name.len() as u16).to_be_bytes());
        out.extend_from_slice(name.as_bytes());
    }

    fn string(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as u16).to_be_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn reads_the_26_1_format() {
        // status in lower case, a block palette of a bare name and an `id`/`properties` state
        // in a mixed list, per-block biomes.
        let mut b = vec![tag::COMPOUND, 0, 0];
        field(&mut b, tag::INT, "xPos");
        b.extend_from_slice(&3i32.to_be_bytes());
        field(&mut b, tag::INT, "zPos");
        b.extend_from_slice(&(-2i32).to_be_bytes());
        field(&mut b, tag::STRING, "status");
        string(&mut b, "minecraft:full");
        field(&mut b, tag::LIST, "sections");
        b.push(tag::COMPOUND);
        b.extend_from_slice(&1i32.to_be_bytes());
        field(&mut b, tag::BYTE, "Y");
        b.push(4);
        field(&mut b, tag::COMPOUND, "block_states");
        field(&mut b, tag::LIST, "palette");
        b.push(tag::COMPOUND);
        b.extend_from_slice(&2i32.to_be_bytes());
        field(&mut b, tag::STRING, "");
        string(&mut b, "minecraft:stone");
        b.push(tag::END);
        field(&mut b, tag::STRING, "id");
        string(&mut b, "minecraft:oak_log");
        field(&mut b, tag::COMPOUND, "properties");
        field(&mut b, tag::STRING, "axis");
        string(&mut b, "z");
        b.extend_from_slice(&[tag::END, tag::END]);
        let mut blocks = vec![0u64; 4096];
        blocks[5] = 1;
        let data = words(&blocks, 4);
        field(&mut b, tag::LONG_ARRAY, "data");
        b.extend_from_slice(&((data.len() / 8) as i32).to_be_bytes());
        b.extend_from_slice(&data);
        b.push(tag::END);
        field(&mut b, tag::COMPOUND, "biomes");
        field(&mut b, tag::LIST, "palette");
        b.push(tag::STRING);
        b.extend_from_slice(&2i32.to_be_bytes());
        string(&mut b, "minecraft:forest");
        string(&mut b, "minecraft:river");
        let mut biomes = vec![0u64; 4096];
        biomes[300] = 1;
        let data = words(&biomes, 1);
        field(&mut b, tag::LONG_ARRAY, "data");
        b.extend_from_slice(&((data.len() / 8) as i32).to_be_bytes());
        b.extend_from_slice(&data);
        b.extend_from_slice(&[tag::END, tag::END, tag::END]);

        let chunk = Chunk::parse(&b).unwrap();
        assert_eq!((chunk.x, chunk.z, chunk.status), (3, -2, "minecraft:full"));
        let section = chunk.section(4).unwrap();
        assert_eq!(section.blocks.get(0).name, "minecraft:stone");
        assert_eq!(section.blocks.get(5).property("axis"), Some("z"));
        assert_eq!(section.biomes.len(), SECTION_BLOCKS);
        assert_eq!(
            *section.biomes.get(section.biome_index(12, 1, 2)),
            "minecraft:river"
        );
        assert_eq!(
            *section.biomes.get(section.biome_index(0, 0, 0)),
            "minecraft:forest"
        );
    }
}
