use crate::{
    GeoType, SRID,
    types::{
        Dims, GeobRef, GeometryRef, LineStringRef, PointRef, PolygonRef,
        encode::encode,
        header::{Flavor, Header},
        layout,
    },
    wkt,
    writer::{BinaryWriter, ToBytes},
};
use alloc::{string::String, sync::Arc, vec::Vec};
use core::fmt::{self, Write as _};
use udled::bytes::Endian;

/// A geometry encoded as EWKB
#[derive(Clone)]
pub struct Geob(Arc<[u8]>);

impl fmt::Debug for Geob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("GeomB").field(&self.geometry()).finish()
    }
}

impl fmt::Display for Geob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        wkt::display_geometry(self.as_ref(), f)
    }
}

impl PartialEq for Geob {
    fn eq(&self, other: &Self) -> bool {
        self.srid() == other.srid() && self.geometry() == other.geometry()
    }
}

impl Geob {
    pub fn new_point(srid: SRID, x: f64, y: f64) -> Result<Geob, <Vec<u8> as BinaryWriter>::Error> {
        let endian = Endian::native();
        let mut output = Vec::new();

        Header {
            endian,
            ty: GeoType::Point,
            dims: Dims::Xy,
            srid: (srid != SRID::UNKNOWN).then_some(srid),
        }
        .write(&mut output, Flavor::Extended)?;

        x.write(&mut output, endian)?;
        y.write(&mut output, endian)?;

        Ok(Geob::new(output))
    }

    pub fn from_text(input: &str) -> udled::Result<Geob> {
        wkt::parse(input, Endian::native())
    }

    /// Accepts EWKB, WKB and ISO WKB. The bytes are kept as they are
    pub fn from_bytes<T: Into<Vec<u8>> + AsRef<[u8]>>(bytes: T) -> Result<Geob, udled::Error> {
        layout::validate(bytes.as_ref())?;

        let bytes: Vec<u8> = bytes.into();

        Ok(Self(Arc::from(bytes)))
    }

    pub fn as_ref(&self) -> GeobRef<'_> {
        GeobRef::new(&self.0)
    }

    pub fn is(&self, ty: GeoType) -> bool {
        self.as_ref().is(ty)
    }

    pub unsafe fn from_bytes_unchecked<T: Into<Vec<u8>> + AsRef<[u8]>>(bytes: T) -> Geob {
        let bytes: Vec<u8> = bytes.into();
        Self(Arc::from(bytes))
    }

    /// Accepts the same as [`Geob::from_bytes`], as hexadecimal
    pub fn from_hex(hex: &str) -> Result<Geob, udled::Error> {
        fn digit(ch: u8) -> Option<u8> {
            (ch as char).to_digit(16).map(|m| m as u8)
        }

        let error = |idx: usize| udled::Error::new(idx, "Invalid hexadecimal");

        let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
        if !rest.is_empty() {
            return Err(error(hex.len()));
        }

        let bytes = pairs
            .iter()
            .enumerate()
            .map(|(i, [a, b])| match (digit(*a), digit(*b)) {
                (Some(a), Some(b)) => Ok(a << 4 | b),
                _ => Err(error(i * 2)),
            })
            .collect::<Result<Vec<u8>, _>>()?;

        Geob::from_bytes(bytes)
    }

    /// The EWKB bytes
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// EWKB as uppercase hexadecimal
    pub fn to_hex(&self) -> String {
        let mut output = String::with_capacity(self.0.len() * 2);
        for byte in self.0.iter() {
            let _ = write!(output, "{byte:02X}");
        }
        output
    }

    /// ISO WKB, which does not have a SRID
    pub fn to_wkb(&self) -> Vec<u8> {
        encode(&self.geometry(), SRID::UNKNOWN, self.endian(), Flavor::Iso)
    }

    /// [`SRID::UNKNOWN`] if there is none
    pub fn srid(&self) -> SRID {
        self.as_ref().srid()
    }

    pub fn endian(&self) -> Endian {
        self.as_ref().endian()
    }

    /// Set the SRID, without changing the coordinates. [`SRID::UNKNOWN`] removes it.
    pub fn set_srid(&mut self, srid: SRID) {
        // Also removes it from nested geometries, as they would no longer agree
        let bytes = encode(&self.geometry(), srid, self.endian(), Flavor::Extended);
        *self = Geob::new(bytes);
    }

    pub fn kind(&self) -> GeoType {
        self.as_ref().ty()
    }

    pub fn dims(&self) -> Dims {
        self.as_ref().dims()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn geometry(&self) -> GeometryRef<'_> {
        GeobRef::new(&self.0).geometry()
    }

    pub fn as_point(&self) -> Option<PointRef<'_>> {
        match self.geometry() {
            GeometryRef::Point(line) => Some(line),
            _ => None,
        }
    }

    pub fn as_line_string(&self) -> Option<LineStringRef<'_>> {
        match self.geometry() {
            GeometryRef::LineString(line) => Some(line),
            _ => None,
        }
    }

    pub fn as_polygon(&self) -> Option<PolygonRef<'_>> {
        match self.geometry() {
            GeometryRef::Polygon(line) => Some(line),
            _ => None,
        }
    }
}

impl Geob {
    #[allow(unused)]
    pub(crate) fn slice_mut(&mut self) -> &mut [u8] {
        Arc::make_mut(&mut self.0)
    }

    pub(crate) fn new(bytes: Vec<u8>) -> Geob {
        Geob(bytes.into())
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Geob {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use geo_traits::to_geo::ToGeoGeometry;

        self.geometry().to_geometry().serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Geob {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let geo = geo_types::Geometry::deserialize(deserializer)?;
        Ok(Geob::from_geo_type(&geo, SRID::UNKNOWN))
    }
}
