//! Bounds-checked measuring of encoded geometries.
//!
//! All functions return the encoded length in bytes, or `None` if `bytes` is
//! too short or otherwise malformed. Trailing bytes are ignored.

use udled::{Reader, bytes::Endian};

use crate::{GeoType, util::read_u32};

/// Max nesting of collections. Bounds recursion on untrusted input.
pub(crate) const MAX_DEPTH: usize = 64;

const LEN: usize = size_of::<u32>();
const COORD: usize = 2 * size_of::<f64>();

pub(crate) type Measure = fn(&[u8], Endian) -> Option<usize>;

fn count(bytes: &[u8], endian: Endian) -> Option<usize> {
    bytes.get(..LEN).map(|m| read_u32(m, endian) as usize)
}

fn sequence(bytes: &[u8], endian: Endian, item: impl Fn(&[u8]) -> Option<usize>) -> Option<usize> {
    let mut size = LEN;
    for _ in 0..count(bytes, endian)? {
        size += item(&bytes[size..])?;
    }
    Some(size)
}

fn check(bytes: &[u8], size: usize) -> Option<usize> {
    (bytes.len() >= size).then_some(size)
}

pub(crate) fn coord(bytes: &[u8], _endian: Endian) -> Option<usize> {
    check(bytes, COORD)
}

pub(crate) fn coord_seq(bytes: &[u8], endian: Endian) -> Option<usize> {
    let size = count(bytes, endian)?.checked_mul(COORD)?.checked_add(LEN)?;
    check(bytes, size)
}

pub(crate) fn multi_coord_seq(bytes: &[u8], endian: Endian) -> Option<usize> {
    sequence(bytes, endian, |b| coord_seq(b, endian))
}

pub(crate) fn multi_polygon(bytes: &[u8], endian: Endian) -> Option<usize> {
    sequence(bytes, endian, |b| multi_coord_seq(b, endian))
}

pub(crate) fn collection(bytes: &[u8], endian: Endian) -> Option<usize> {
    collection_inner(bytes, endian, 1)
}

/// A geometry, including the leading type byte
pub(crate) fn geometry(bytes: &[u8], endian: Endian) -> Option<usize> {
    geometry_inner(bytes, endian, 0)
}

fn collection_inner(bytes: &[u8], endian: Endian, depth: usize) -> Option<usize> {
    if depth > MAX_DEPTH {
        return None;
    }
    sequence(bytes, endian, |b| geometry_inner(b, endian, depth))
}

fn geometry_inner(bytes: &[u8], endian: Endian, depth: usize) -> Option<usize> {
    let (ty, bytes) = bytes.split_first()?;
    let size = match GeoType::from_u8(*ty)? {
        GeoType::Point => coord(bytes, endian),
        GeoType::LineString | GeoType::MultiPoint => coord_seq(bytes, endian),
        GeoType::Polygon | GeoType::MultiLineString => multi_coord_seq(bytes, endian),
        GeoType::MultiPolygon => multi_polygon(bytes, endian),
        GeoType::Collection => collection_inner(bytes, endian, depth + 1),
    }?;
    Some(1 + size)
}

/// Get the bytes of the `idx`'th item in a length-prefixed sequence
pub(crate) fn nth(bytes: &[u8], endian: Endian, idx: usize, item: Measure) -> Option<&[u8]> {
    if idx >= count(bytes, endian)? {
        return None;
    }
    let mut rest = &bytes[LEN..];
    for _ in 0..idx {
        rest = &rest[item(rest, endian)?..];
    }
    let size = item(rest, endian)?;
    Some(&rest[..size])
}

/// Consume a measured item from the reader
pub(crate) fn take<'a>(
    reader: &mut Reader<'_, 'a, &'a [u8]>,
    endian: Endian,
    item: Measure,
) -> udled::Result<&'a [u8]> {
    let buffer: &'a [u8] = reader.buffer();
    let rest = &buffer[reader.position()..];
    let size = item(rest, endian).ok_or_else(|| reader.error("Invalid geometry"))?;
    for _ in 0..size {
        reader.read()?;
    }
    Ok(&rest[..size])
}
