use alloc::{borrow::Cow, fmt};

use crate::writer::ToBytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
pub enum Unit {
    Meter,
    Degree,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
pub enum CRS {
    Geodetic,
    Projected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
pub enum CoordinateSystem {
    Spherical,
    Ellipsoidal,
    Cart2d,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
pub enum Datum {
    WGS84,
    ETRS89,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EPSG {
    id: u32,
    name: Cow<'static, str>,
    unit: Unit,
    datum: Datum,
    crs: CRS,
    cs: CoordinateSystem,
}

impl EPSG {
    pub const WEB_MERCATOR: EPSG = EPSG {
        id: 3857,
        name: Cow::Borrowed("Web Mercator"),
        unit: Unit::Meter,
        datum: Datum::WGS84,
        crs: CRS::Projected,
        cs: CoordinateSystem::Cart2d,
    };

    pub const WGS84: EPSG = EPSG {
        id: 4326,
        name: Cow::Borrowed("WGS84"),
        unit: Unit::Degree,
        datum: Datum::WGS84,
        crs: CRS::Geodetic,
        cs: CoordinateSystem::Ellipsoidal,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct SRID(u32);

impl From<SRID> for u32 {
    fn from(value: SRID) -> Self {
        value.0
    }
}

impl From<u32> for SRID {
    fn from(value: u32) -> Self {
        SRID(value)
    }
}

impl SRID {
    pub const UNKNOWN: SRID = SRID(0);
    pub const WEB_MERCATOR: SRID = SRID(EPSG::WEB_MERCATOR.id);
    pub const WGS84: SRID = SRID(EPSG::WGS84.id);

    /// Whether coordinates are geodetic longitude and latitude, in degrees.
    ///
    /// Distances, areas and perimeters in a geographic SRID are measured on
    /// the earth, in meters. Any other SRID, [`UNKNOWN`](Self::UNKNOWN)
    /// included, is planar, in its own units.
    ///
    /// Geographic: 4326 (WGS 84), 4258 (ETRS89), 4269 (NAD83), 4267 (NAD27),
    /// 4019 (GRS 1980) and 4030 (WGS 84 ellipsoid).
    pub const fn is_geographic(self) -> bool {
        matches!(self.0, 4326 | 4258 | 4269 | 4267 | 4019 | 4030)
    }
}

impl fmt::Display for SRID {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl ToBytes for SRID {
    fn write<W: crate::writer::BinaryWriter>(
        &self,
        output: &mut W,
        endian: udled::bytes::Endian,
    ) -> Result<(), W::Error> {
        self.0.write(output, endian)
    }
}

#[cfg(test)]
mod tests {
    use super::SRID;

    #[test]
    fn geographic() {
        assert!(SRID::WGS84.is_geographic());
        assert!(SRID::from(4258).is_geographic());
        assert!(!SRID::WEB_MERCATOR.is_geographic());
        assert!(!SRID::UNKNOWN.is_geographic());
    }
}
