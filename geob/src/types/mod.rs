mod coords;
pub(crate) mod encode;
mod geometry;
pub(crate) mod header;
pub(crate) mod layout;
mod line_string;
mod multi;
mod point;
mod polygon;
mod types;

use alloc::fmt;
use udled::bytes::Endian;

use crate::{Geob, SRID, wkt};

pub use self::{
    coords::{Coord, CoordRef},
    coords::{CoordSeq, CoordSeqRef, MultiCoordSeq, MultiCoordSeqRef},
    geometry::GeometryRef,
    header::Dims,
    line_string::LineStringRef,
    multi::{CollectionRef, MultiLineStringRef, MultiPointRef, MultiPolygonRef},
    point::{Point, PointRef},
    polygon::{Polygon, PolygonRef},
    types::*,
};

#[derive(Clone, Copy)]
pub struct GeobRef<'a> {
    pub bytes: &'a [u8],
}

impl<'a> GeobRef<'a> {
    pub(crate) const fn new(bytes: &'a [u8]) -> GeobRef<'a> {
        GeobRef { bytes }
    }

    pub fn to_owned(&self) -> Geob {
        unsafe { Geob::from_bytes_unchecked(self.bytes) }
    }

    /// Accepts EWKB, WKB and ISO WKB
    pub fn from_bytes(bytes: &'a [u8]) -> udled::Result<GeobRef<'a>> {
        layout::validate(bytes)?;
        Ok(GeobRef { bytes })
    }

    pub fn is(&self, ty: GeoType) -> bool {
        self.ty() == ty
    }

    pub fn ty(&self) -> GeoType {
        self.header().ty
    }

    pub fn dims(&self) -> Dims {
        self.header().dims
    }
}

impl<'a> GeobRef<'a> {
    fn header(&self) -> header::Header {
        header::Header::parse(self.bytes).unwrap()
    }

    pub fn geometry(&self) -> GeometryRef<'a> {
        GeometryRef::new(self.bytes).unwrap()
    }

    /// [`SRID::UNKNOWN`] if there is none
    pub fn srid(&self) -> SRID {
        self.header().srid.unwrap_or(SRID::UNKNOWN)
    }

    pub fn endian(&self) -> Endian {
        self.header().endian
    }
}

impl<'a> fmt::Debug for GeobRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("GeomB").field(&self.geometry()).finish()
    }
}

impl<'a> fmt::Display for GeobRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        wkt::display_geometry(*self, f)
    }
}

impl<'a> PartialEq for GeobRef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.srid() == other.srid() && self.geometry() == other.geometry()
    }
}
