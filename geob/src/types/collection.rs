use alloc::fmt;
use udled::{
    Input,
    bytes::{Endian, FromBytes, FromBytesExt},
};

use crate::{
    types::{geometry::GeometryRef, layout},
    util::read_u32,
};

// Bytecode: len(u32) 0..len(geometry)
#[derive(Clone, Copy)]
pub struct CollectionRef<'a> {
    bytes: &'a [u8],
    endian: Endian,
}

impl<'a> CollectionRef<'a> {
    pub fn len(&self) -> usize {
        read_u32(self.bytes, self.endian) as _
    }

    pub fn get(&self, idx: usize) -> Option<GeometryRef<'a>> {
        let bytes = layout::nth(self.bytes, self.endian, idx, layout::geometry)?;
        Input::new(bytes)
            .parse(GeometryRef::byteorder(self.endian))
            .map(|m| m.value)
            .ok()
    }

    pub fn iter(&self) -> impl Iterator<Item = GeometryRef<'a>> + '_ {
        let len = self.len();
        (0..len).filter_map(move |i| self.get(i))
    }
}

impl<'a> fmt::Debug for CollectionRef<'a> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'a> PartialEq for CollectionRef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl<'a> FromBytes<'a, &'a [u8]> for CollectionRef<'a> {
    fn parse(
        reader: &mut udled::Reader<'_, 'a, &'a [u8]>,
        byteorder: Endian,
    ) -> udled::Result<Self> {
        let bytes = layout::take(reader, byteorder, layout::collection)?;

        Ok(CollectionRef {
            bytes,
            endian: byteorder,
        })
    }
}
