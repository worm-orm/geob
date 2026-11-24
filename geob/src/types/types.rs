use core::{fmt, mem::transmute};

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum GeoType {
    Point = 1,
    LineString,
    Polygon,
    MultiPoint,
    MultiLineString,
    MultiPolygon,
    Collection,
}

impl fmt::Display for GeoType {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let s = match self {
            GeoType::Point => "POINT",
            GeoType::LineString => "LINESTRING",
            GeoType::Polygon => "POLYGON",
            GeoType::MultiPoint => "MULTIPOINT",
            GeoType::MultiLineString => "MULTILINESTRING",
            GeoType::MultiPolygon => "MULTIPOLYGON",
            GeoType::Collection => "GEOMETRYCOLLECTION",
        };
        f.write_str(s)
    }
}

impl GeoType {
    pub fn from_u8(i: u8) -> Option<GeoType> {
        if i > 0 && i <= 7 {
            let ty = unsafe { transmute::<u8, GeoType>(i) };
            Some(ty)
        } else {
            None
        }
    }
}
