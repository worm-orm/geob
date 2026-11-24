use crate::{
    GeoType,
    types::{
        CollectionRef, CoordRef, CoordSeqRef, LineStringRef, MultiCoordSeqRef, MultiLineStringRef,
        MultiPointRef, MultiPolygonRef, Point, PointRef, PolygonRef,
        header::{Dims, Header},
        layout,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GeometryRef<'a> {
    Point(PointRef<'a>),
    LineString(LineStringRef<'a>),
    MultiPoint(MultiPointRef<'a>),
    MultiLineString(MultiLineStringRef<'a>),
    Polygon(PolygonRef<'a>),
    MultiPolygon(MultiPolygonRef<'a>),
    Collection(CollectionRef<'a>),
}

impl<'a> GeometryRef<'a> {
    /// `bytes` must be measured
    pub(crate) fn new(bytes: &'a [u8]) -> Option<GeometryRef<'a>> {
        let header = Header::parse(bytes)?;
        let data = bytes.get(header.len()..)?;
        let Header {
            endian, ty, dims, ..
        } = header;

        Some(match ty {
            GeoType::Point => GeometryRef::Point(PointRef(CoordRef::new(data, endian, dims))),
            GeoType::LineString => {
                GeometryRef::LineString(LineStringRef(CoordSeqRef::new(data, endian, dims)))
            }
            GeoType::Polygon => {
                GeometryRef::Polygon(PolygonRef(MultiCoordSeqRef::new(data, endian, dims)))
            }
            GeoType::MultiPoint => GeometryRef::MultiPoint(MultiPointRef::new(data, &header)),
            GeoType::MultiLineString => {
                GeometryRef::MultiLineString(MultiLineStringRef::new(data, &header))
            }
            GeoType::MultiPolygon => GeometryRef::MultiPolygon(MultiPolygonRef::new(data, &header)),
            GeoType::Collection => GeometryRef::Collection(CollectionRef::new(data, &header)),
        })
    }

    /// Check that bytes is a valid EWKB, WKB or ISO WKB geometry
    pub fn validate(bytes: &[u8]) -> Result<(), udled::Error> {
        layout::validate(bytes)
    }

    pub fn dims(&self) -> Dims {
        match self {
            GeometryRef::Point(m) => m.dims(),
            GeometryRef::LineString(m) => m.dims(),
            GeometryRef::MultiPoint(m) => m.dims(),
            GeometryRef::MultiLineString(m) => m.dims(),
            GeometryRef::Polygon(m) => m.dims(),
            GeometryRef::MultiPolygon(m) => m.dims(),
            GeometryRef::Collection(m) => m.dims(),
        }
    }

    /// True if there are no coordinates
    pub fn is_empty(&self) -> bool {
        match self {
            GeometryRef::Point(m) => m.is_empty(),
            GeometryRef::LineString(m) => m.len() == 0,
            GeometryRef::MultiPoint(m) => m.iter().all(|m| m.is_empty()),
            GeometryRef::MultiLineString(m) => m.iter().all(|m| m.len() == 0),
            GeometryRef::Polygon(m) => m.iter().all(|m| m.len() == 0),
            GeometryRef::MultiPolygon(m) => m.iter().all(|m| m.iter().all(|m| m.len() == 0)),
            GeometryRef::Collection(m) => m.iter().all(|m| m.is_empty()),
        }
    }

    pub fn is(&self, ty: GeoType) -> bool {
        match (self, ty) {
            (GeometryRef::Point(_), GeoType::Point) => true,
            (GeometryRef::LineString(_), GeoType::LineString) => true,
            (GeometryRef::MultiPoint(_), GeoType::MultiPoint) => true,
            (GeometryRef::MultiLineString(_), GeoType::MultiLineString) => true,
            (GeometryRef::Polygon(_), GeoType::Polygon) => true,
            (GeometryRef::MultiPolygon(_), GeoType::MultiPolygon) => true,
            (GeometryRef::Collection(_), GeoType::Collection) => true,
            _ => false,
        }
    }

    pub fn ty(&self) -> GeoType {
        match self {
            GeometryRef::Point(_) => GeoType::Point,
            GeometryRef::LineString(_) => GeoType::LineString,
            GeometryRef::MultiPoint(_) => GeoType::MultiPoint,
            GeometryRef::MultiLineString(_) => GeoType::MultiLineString,
            GeometryRef::Polygon(_) => GeoType::Polygon,
            GeometryRef::MultiPolygon(_) => GeoType::MultiPolygon,
            GeometryRef::Collection(_) => GeoType::Collection,
        }
    }
}

#[derive(Clone)]
pub enum Geometry {
    Point(Point),
}
