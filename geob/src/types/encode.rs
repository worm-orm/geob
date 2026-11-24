use alloc::vec::Vec;
use udled::bytes::Endian;

use crate::{
    SRID,
    types::{
        CoordSeqRef, GeometryRef, MultiCoordSeqRef,
        coords::CoordRef,
        header::{Flavor, Header},
    },
    writer::{BinaryWriter, ToBytes},
};

/// Encode in canonical form: One endianness, and no SRID on nested geometries
pub(crate) fn encode(
    geometry: &GeometryRef<'_>,
    srid: SRID,
    endian: Endian,
    flavor: Flavor,
) -> Vec<u8> {
    let mut out = Vec::new();
    let Ok(()) = write(geometry, srid, endian, flavor, &mut out);
    out
}

fn write<W: BinaryWriter>(
    geometry: &GeometryRef<'_>,
    srid: SRID,
    endian: Endian,
    flavor: Flavor,
    out: &mut W,
) -> Result<(), W::Error> {
    Header {
        endian,
        ty: geometry.ty(),
        dims: geometry.dims(),
        srid: (srid != SRID::UNKNOWN).then_some(srid),
    }
    .write(out, flavor)?;

    match geometry {
        GeometryRef::Point(m) => coord(m.coord(), endian, out),
        GeometryRef::LineString(m) => coords(m.0, endian, out),
        GeometryRef::Polygon(m) => rings(m.0, endian, out),
        GeometryRef::MultiPoint(m) => list(
            m.len(),
            m.iter().map(GeometryRef::Point),
            endian,
            flavor,
            out,
        ),
        GeometryRef::MultiLineString(m) => list(
            m.len(),
            m.iter().map(GeometryRef::LineString),
            endian,
            flavor,
            out,
        ),
        GeometryRef::MultiPolygon(m) => list(
            m.len(),
            m.iter().map(GeometryRef::Polygon),
            endian,
            flavor,
            out,
        ),
        GeometryRef::Collection(m) => list(m.len(), m.iter(), endian, flavor, out),
    }
}

fn list<'a, W: BinaryWriter>(
    len: usize,
    items: impl Iterator<Item = GeometryRef<'a>>,
    endian: Endian,
    flavor: Flavor,
    out: &mut W,
) -> Result<(), W::Error> {
    (len as u32).write(out, endian)?;
    for item in items {
        write(&item, SRID::UNKNOWN, endian, flavor, out)?;
    }
    Ok(())
}

fn rings<W: BinaryWriter>(
    rings: MultiCoordSeqRef<'_>,
    endian: Endian,
    out: &mut W,
) -> Result<(), W::Error> {
    (rings.len() as u32).write(out, endian)?;
    rings.iter().try_for_each(|m| coords(m, endian, out))
}

fn coords<W: BinaryWriter>(
    coords: CoordSeqRef<'_>,
    endian: Endian,
    out: &mut W,
) -> Result<(), W::Error> {
    (coords.len() as u32).write(out, endian)?;
    coords.iter().try_for_each(|m| coord(m, endian, out))
}

fn coord<W: BinaryWriter>(
    coord: CoordRef<'_>,
    endian: Endian,
    out: &mut W,
) -> Result<(), W::Error> {
    coord.ordinates().try_for_each(|m| m.write(out, endian))
}
