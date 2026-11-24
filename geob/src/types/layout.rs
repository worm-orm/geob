//! Bounds-checked measuring of encoded geometries.
//!
//! All functions return the encoded length in bytes, or `None` if `bytes` is
//! too short or otherwise malformed. Trailing bytes are ignored.

use udled::bytes::Endian;

use crate::{
    GeoType, SRID,
    types::header::{Dims, Header},
    util::read_u32,
};

/// Max nesting of collections. Bounds recursion on untrusted input.
pub(crate) const MAX_DEPTH: usize = 64;

pub(crate) const LEN: usize = size_of::<u32>();

pub(crate) fn count(bytes: &[u8], endian: Endian) -> Option<usize> {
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

pub(crate) fn coord_seq(bytes: &[u8], endian: Endian, dims: Dims) -> Option<usize> {
    let size = count(bytes, endian)?
        .checked_mul(dims.size())?
        .checked_add(LEN)?;
    check(bytes, size)
}

fn multi_coord_seq(bytes: &[u8], endian: Endian, dims: Dims) -> Option<usize> {
    sequence(bytes, endian, |b| coord_seq(b, endian, dims))
}

/// A complete geometry, including the header
pub(crate) fn geometry(bytes: &[u8]) -> Option<usize> {
    let header = Header::parse(bytes)?;
    let srid = header.srid.unwrap_or(SRID::UNKNOWN);
    body(bytes, &header, Some(srid), 0)
}

/// A geometry inside another. The SRID is expected to be checked already
pub(crate) fn nested(bytes: &[u8]) -> Option<usize> {
    body(bytes, &Header::parse(bytes)?, None, 0)
}

fn body(bytes: &[u8], header: &Header, srid: Option<SRID>, depth: usize) -> Option<usize> {
    let &Header {
        endian, ty, dims, ..
    } = header;
    let payload = &bytes[header.len()..];

    let list = |item: Option<GeoType>| {
        if depth >= MAX_DEPTH {
            return None;
        }
        sequence(payload, endian, |b| {
            let header = Header::parse(b)?;
            let same_srid = match (header.srid, srid) {
                (Some(a), Some(b)) => a == SRID::UNKNOWN || a == b,
                _ => true,
            };
            if header.dims != dims || !same_srid || item.is_some_and(|ty| ty != header.ty) {
                return None;
            }
            body(b, &header, srid, depth + 1)
        })
    };

    let size = match ty {
        GeoType::Point => check(payload, dims.size()),
        GeoType::LineString => coord_seq(payload, endian, dims),
        GeoType::Polygon => multi_coord_seq(payload, endian, dims),
        GeoType::MultiPoint => list(Some(GeoType::Point)),
        GeoType::MultiLineString => list(Some(GeoType::LineString)),
        GeoType::MultiPolygon => list(Some(GeoType::Polygon)),
        GeoType::Collection => list(None),
    }?;

    Some(header.len() + size)
}

/// Like [`geometry`], but does not allow trailing bytes
pub(crate) fn validate(bytes: &[u8]) -> udled::Result<()> {
    match geometry(bytes) {
        Some(size) if size == bytes.len() => Ok(()),
        Some(size) => Err(udled::Error::new(size, "Trailing bytes after geometry")),
        None => Err(udled::Error::new(0, "Invalid EWKB geometry")),
    }
}
