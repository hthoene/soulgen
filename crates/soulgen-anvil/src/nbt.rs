//! A minimal zero-copy reader for big-endian (Java edition) NBT.
//!
//! It only walks the tree: callers read the tags they need and skip the rest. Strings are
//! borrowed from the input; Modified UTF-8 that is not plain UTF-8 (NUL or surrogate pairs) is
//! rejected, which never happens in block, biome or status names.

use crate::Error;

/// NBT tag ids.
pub(crate) mod tag {
    pub(crate) const END: u8 = 0;
    pub(crate) const BYTE: u8 = 1;
    pub(crate) const SHORT: u8 = 2;
    pub(crate) const INT: u8 = 3;
    pub(crate) const LONG: u8 = 4;
    pub(crate) const FLOAT: u8 = 5;
    pub(crate) const DOUBLE: u8 = 6;
    pub(crate) const BYTE_ARRAY: u8 = 7;
    pub(crate) const STRING: u8 = 8;
    pub(crate) const LIST: u8 = 9;
    pub(crate) const COMPOUND: u8 = 10;
    pub(crate) const INT_ARRAY: u8 = 11;
    pub(crate) const LONG_ARRAY: u8 = 12;
}

/// Deepest nesting the reader follows; deeper data is treated as corrupt.
const MAX_DEPTH: u32 = 64;

/// A cursor over NBT bytes.
#[derive(Debug, Clone)]
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(Error::Nbt("unexpected end of data"))?;
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0])
    }

    pub(crate) fn i8(&mut self) -> Result<i8, Error> {
        Ok(i8::from_be_bytes(self.array()?))
    }

    pub(crate) fn i32(&mut self) -> Result<i32, Error> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn len(&mut self) -> Result<usize, Error> {
        usize::try_from(self.i32()?).map_err(|_| Error::Nbt("negative length"))
    }

    pub(crate) fn string(&mut self) -> Result<&'a str, Error> {
        let len = usize::from(self.u16()?);
        std::str::from_utf8(self.take(len)?).map_err(|_| Error::Nbt("string is not UTF-8"))
    }

    /// Reads the root tag header: a compound with a (usually empty) name.
    pub(crate) fn root(&mut self) -> Result<(), Error> {
        if self.u8()? != tag::COMPOUND {
            return Err(Error::Nbt("root is not a compound"));
        }
        self.string()?;
        Ok(())
    }

    /// The next entry of a compound: its tag id and name, or `None` at its end.
    pub(crate) fn next_field(&mut self) -> Result<Option<(u8, &'a str)>, Error> {
        let id = self.u8()?;
        if id == tag::END {
            return Ok(None);
        }
        Ok(Some((id, self.string()?)))
    }

    /// Reads a list header: element tag id and length.
    pub(crate) fn list_header(&mut self) -> Result<(u8, usize), Error> {
        let id = self.u8()?;
        let len = self.len()?;
        Ok((id, len))
    }

    /// Reads a long array as its raw big-endian bytes (8 per value).
    pub(crate) fn long_array(&mut self) -> Result<&'a [u8], Error> {
        let len = self.len()?;
        self.take(len.checked_mul(8).ok_or(Error::Nbt("array too long"))?)
    }

    /// Reads an int array.
    pub(crate) fn int_array(&mut self) -> Result<Vec<i32>, Error> {
        let len = self.len()?;
        let bytes = self.take(len.checked_mul(4).ok_or(Error::Nbt("array too long"))?)?;
        Ok(bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| i32::from_be_bytes(b))
            .collect())
    }

    /// Reads an integer of any integral tag, for fields whose width changed between versions.
    pub(crate) fn int_of(&mut self, id: u8) -> Result<i64, Error> {
        match id {
            tag::BYTE => Ok(i64::from(self.i8()?)),
            tag::SHORT => Ok(i64::from(i16::from_be_bytes(self.array()?))),
            tag::INT => Ok(i64::from(self.i32()?)),
            tag::LONG => Ok(i64::from_be_bytes(self.array()?)),
            _ => Err(Error::Nbt("expected an integer")),
        }
    }

    /// Skips the payload of a tag.
    pub(crate) fn skip(&mut self, id: u8) -> Result<(), Error> {
        self.skip_depth(id, 0)
    }

    fn skip_depth(&mut self, id: u8, depth: u32) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(Error::Nbt("nesting too deep"));
        }
        match id {
            tag::BYTE => self.take(1).map(drop),
            tag::SHORT => self.take(2).map(drop),
            tag::INT | tag::FLOAT => self.take(4).map(drop),
            tag::LONG | tag::DOUBLE => self.take(8).map(drop),
            tag::BYTE_ARRAY => {
                let len = self.len()?;
                self.take(len).map(drop)
            }
            tag::INT_ARRAY => {
                let len = self.len()?;
                self.take(len.checked_mul(4).ok_or(Error::Nbt("array too long"))?)
                    .map(drop)
            }
            tag::LONG_ARRAY => self.long_array().map(drop),
            tag::STRING => self.string().map(drop),
            tag::LIST => {
                let (inner, len) = self.list_header()?;
                if len > 0 && inner == tag::END {
                    return Err(Error::Nbt("list of end tags"));
                }
                for _ in 0..len {
                    self.skip_depth(inner, depth + 1)?;
                }
                Ok(())
            }
            tag::COMPOUND => {
                while let Some((inner, _)) = self.next_field()? {
                    self.skip_depth(inner, depth + 1)?;
                }
                Ok(())
            }
            _ => Err(Error::Nbt("unknown tag id")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_nested_and_reads_fields() {
        // { "a": [ {"x": 1b} ], "s": "hi" }
        let bytes = [
            10, 0, 0, // root
            9, 0, 1, b'a', 10, 0, 0, 0, 1, // list "a" of 1 compound
            1, 0, 1, b'x', 1, 0, // byte x = 1, end of compound
            8, 0, 1, b's', 0, 2, b'h', b'i', // string s
            0,
        ];
        let mut r = Reader::new(&bytes);
        r.root().unwrap();
        let (id, name) = r.next_field().unwrap().unwrap();
        assert_eq!((id, name), (tag::LIST, "a"));
        r.skip(id).unwrap();
        let (id, name) = r.next_field().unwrap().unwrap();
        assert_eq!((id, name), (tag::STRING, "s"));
        assert_eq!(r.string().unwrap(), "hi");
        assert!(r.next_field().unwrap().is_none());
    }

    #[test]
    fn truncated_data_is_an_error() {
        let mut r = Reader::new(&[10, 0, 0, 8, 0, 1, b's', 0, 5, b'a']);
        r.root().unwrap();
        let (id, _) = r.next_field().unwrap().unwrap();
        assert!(r.skip(id).is_err());
    }
}
