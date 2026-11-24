use crate::{
    GeoType, Geob, SRID,
    types::{
        CollectionRef, CoordRef, Dims, GeometryRef, LineStringRef, MultiLineStringRef,
        MultiPointRef, MultiPolygonRef, PointRef, PolygonRef,
        header::{Flavor, Header},
    },
    writer::{BinaryWriter, ToBytes},
};
use alloc::vec::Vec;
use geo_traits::{
    CoordTrait, Dimensions, GeometryCollectionTrait, GeometryTrait, GeometryType, LineStringTrait,
    LineTrait, MultiLineStringTrait, MultiPointTrait, MultiPolygonTrait, PointTrait, PolygonTrait,
    RectTrait, TriangleTrait, UnimplementedLine, UnimplementedRect, UnimplementedTriangle,
};
use udled::bytes::Endian;

impl From<Dims> for Dimensions {
    fn from(value: Dims) -> Self {
        match value {
            Dims::Xy => Dimensions::Xy,
            Dims::Xyz => Dimensions::Xyz,
            Dims::Xym => Dimensions::Xym,
            Dims::Xyzm => Dimensions::Xyzm,
        }
    }
}

impl From<Dimensions> for Dims {
    fn from(value: Dimensions) -> Self {
        match value {
            Dimensions::Xyz | Dimensions::Unknown(3) => Dims::Xyz,
            Dimensions::Xym => Dims::Xym,
            Dimensions::Xyzm | Dimensions::Unknown(4) => Dims::Xyzm,
            Dimensions::Xy | Dimensions::Unknown(_) => Dims::Xy,
        }
    }
}

impl Geob {
    pub fn from_geo_type<T: GeometryTrait<T = f64>>(geo: &T, srid: SRID) -> Geob {
        let mut encoder = Encoder {
            out: Vec::<u8>::new(),
            endian: Endian::native(),
            dims: geo.dim().into(),
        };
        let srid = (srid != SRID::UNKNOWN).then_some(srid);
        let Ok(()) = encoder.geometry(geo, srid);
        Geob::new(encoder.out)
    }
}

struct Encoder<W> {
    out: W,
    endian: Endian,
    dims: Dims,
}

impl<W: BinaryWriter> Encoder<W> {
    fn header(&mut self, ty: GeoType, srid: Option<SRID>) -> Result<(), W::Error> {
        Header {
            endian: self.endian,
            ty,
            dims: self.dims,
            srid,
        }
        .write(&mut self.out, Flavor::Extended)
    }

    fn len(&mut self, len: usize) -> Result<(), W::Error> {
        (len as u32).write(&mut self.out, self.endian)
    }

    fn ordinate(&mut self, value: f64) -> Result<(), W::Error> {
        value.write(&mut self.out, self.endian)
    }

    fn coord(&mut self, coord: &impl CoordTrait<T = f64>) -> Result<(), W::Error> {
        for i in 0..self.dims.len() {
            self.ordinate(coord.nth(i).unwrap_or(f64::NAN))?;
        }
        Ok(())
    }

    fn line(&mut self, line: &impl LineStringTrait<T = f64>) -> Result<(), W::Error> {
        self.len(line.num_coords())?;
        line.coords().try_for_each(|m| self.coord(&m))
    }

    fn geometry<T: GeometryTrait<T = f64>>(
        &mut self,
        geo: &T,
        srid: Option<SRID>,
    ) -> Result<(), W::Error> {
        match geo.as_type() {
            GeometryType::Point(point) => {
                self.header(GeoType::Point, srid)?;
                match point.coord() {
                    Some(coord) => self.coord(&coord),
                    // An empty point is encoded as NaN
                    None => (0..self.dims.len()).try_for_each(|_| self.ordinate(f64::NAN)),
                }
            }
            GeometryType::LineString(line) => {
                self.header(GeoType::LineString, srid)?;
                self.line(line)
            }
            GeometryType::Polygon(polygon) => {
                self.header(GeoType::Polygon, srid)?;
                let exterior = polygon.exterior();
                self.len(exterior.is_some() as usize + polygon.num_interiors())?;
                if let Some(ring) = exterior {
                    self.line(&ring)?;
                }
                polygon.interiors().try_for_each(|m| self.line(&m))
            }
            GeometryType::MultiPoint(m) => {
                self.header(GeoType::MultiPoint, srid)?;
                self.len(m.num_points())?;
                m.points().try_for_each(|m| self.geometry(&m, None))
            }
            GeometryType::MultiLineString(m) => {
                self.header(GeoType::MultiLineString, srid)?;
                self.len(m.num_line_strings())?;
                m.line_strings().try_for_each(|m| self.geometry(&m, None))
            }
            GeometryType::MultiPolygon(m) => {
                self.header(GeoType::MultiPolygon, srid)?;
                self.len(m.num_polygons())?;
                m.polygons().try_for_each(|m| self.geometry(&m, None))
            }
            GeometryType::GeometryCollection(m) => {
                self.header(GeoType::Collection, srid)?;
                self.len(m.num_geometries())?;
                m.geometries().try_for_each(|m| self.geometry(&m, None))
            }
            GeometryType::Rect(rect) => {
                self.header(GeoType::Polygon, srid)?;
                let (x1, y1) = rect.min().x_y();
                let (x2, y2) = rect.max().x_y();
                self.len(1)?;
                self.len(5)?;
                for (x, y) in [(x2, y1), (x2, y2), (x1, y2), (x1, y1), (x2, y1)] {
                    self.ordinate(x)?;
                    self.ordinate(y)?;
                    // Not defined for the corners
                    for _ in 2..self.dims.len() {
                        self.ordinate(f64::NAN)?;
                    }
                }
                Ok(())
            }
            GeometryType::Triangle(triangle) => {
                self.header(GeoType::Polygon, srid)?;
                self.len(1)?;
                self.len(4)?;
                let coords = triangle.coords();
                coords.iter().try_for_each(|m| self.coord(m))?;
                self.coord(&coords[0])
            }
            GeometryType::Line(line) => {
                self.header(GeoType::LineString, srid)?;
                self.len(2)?;
                line.coords().iter().try_for_each(|m| self.coord(m))
            }
        }
    }
}

impl<'input> CoordTrait for CoordRef<'input> {
    type T = f64;

    fn dim(&self) -> geo_traits::Dimensions {
        self.dims().into()
    }

    fn x(&self) -> Self::T {
        self.x()
    }

    fn y(&self) -> Self::T {
        self.y()
    }

    fn nth_or_panic(&self, n: usize) -> Self::T {
        self.ordinate(n)
    }
}

macro_rules! geo {
    ($ty: ident => $variant: ident) => {
        impl<'input> geo_traits::GeometryTrait for $ty<'input> {
            type T = f64;

            type PointType<'a>
                = PointRef<'a>
            where
                Self: 'a;

            type LineStringType<'a>
                = LineStringRef<'a>
            where
                Self: 'a;

            type PolygonType<'a>
                = PolygonRef<'a>
            where
                Self: 'a;

            type MultiPointType<'a>
                = MultiPointRef<'a>
            where
                Self: 'a;

            type MultiLineStringType<'a>
                = MultiLineStringRef<'a>
            where
                Self: 'a;

            type MultiPolygonType<'a>
                = MultiPolygonRef<'a>
            where
                Self: 'a;

            type GeometryCollectionType<'a>
                = CollectionRef<'a>
            where
                Self: 'a;

            type RectType<'a>
                = UnimplementedRect<Self::T>
            where
                Self: 'a;

            type TriangleType<'a>
                = UnimplementedTriangle<Self::T>
            where
                Self: 'a;

            type LineType<'a>
                = UnimplementedLine<Self::T>
            where
                Self: 'a;

            fn dim(&self) -> geo_traits::Dimensions {
                self.dims().into()
            }

            fn as_type(
                &self,
            ) -> geo_traits::GeometryType<
                '_,
                Self::PointType<'_>,
                Self::LineStringType<'_>,
                Self::PolygonType<'_>,
                Self::MultiPointType<'_>,
                Self::MultiLineStringType<'_>,
                Self::MultiPolygonType<'_>,
                Self::GeometryCollectionType<'_>,
                Self::RectType<'_>,
                Self::TriangleType<'_>,
                Self::LineType<'_>,
            > {
                geo_traits::GeometryType::$variant(self)
            }
        }
    };
}

impl<'input> geo_traits::PointTrait for PointRef<'input> {
    type CoordType<'a>
        = CoordRef<'a>
    where
        Self: 'a;

    fn coord(&self) -> Option<Self::CoordType<'_>> {
        Some(self.coord())
    }
}

geo!(PointRef => Point);

impl<'input> geo_traits::LineStringTrait for LineStringRef<'input> {
    type CoordType<'a>
        = CoordRef<'a>
    where
        Self: 'a;

    fn num_coords(&self) -> usize {
        self.len()
    }

    unsafe fn coord_unchecked(&self, i: usize) -> Self::CoordType<'_> {
        self.get(i).unwrap()
    }
}

geo!(LineStringRef => LineString);

impl<'input> geo_traits::PolygonTrait for PolygonRef<'input> {
    type RingType<'a>
        = LineStringRef<'a>
    where
        Self: 'a;

    fn exterior(&self) -> Option<Self::RingType<'_>> {
        self.get(0).map(LineStringRef)
    }

    fn num_interiors(&self) -> usize {
        let len = self.len();
        if len == 0 { 0 } else { len - 1 }
    }

    unsafe fn interior_unchecked(&self, i: usize) -> Self::RingType<'_> {
        self.get(i + 1).map(LineStringRef).unwrap()
    }
}

geo!(PolygonRef => Polygon);

impl<'input> geo_traits::MultiPolygonTrait for MultiPolygonRef<'input> {
    type InnerPolygonType<'a>
        = PolygonRef<'input>
    where
        Self: 'a;

    fn num_polygons(&self) -> usize {
        self.len()
    }

    unsafe fn polygon_unchecked(&self, i: usize) -> Self::InnerPolygonType<'_> {
        self.get(i).unwrap()
    }
}

geo!(MultiPolygonRef => MultiPolygon);

impl<'input> geo_traits::MultiPointTrait for MultiPointRef<'input> {
    type InnerPointType<'a>
        = PointRef<'a>
    where
        Self: 'a;

    fn num_points(&self) -> usize {
        self.len()
    }

    unsafe fn point_unchecked(&self, i: usize) -> Self::InnerPointType<'_> {
        self.get(i).unwrap()
    }
}

geo!(MultiPointRef => MultiPoint);

impl<'input> geo_traits::MultiLineStringTrait for MultiLineStringRef<'input> {
    type InnerLineStringType<'a>
        = LineStringRef<'a>
    where
        Self: 'a;

    fn num_line_strings(&self) -> usize {
        self.len()
    }

    unsafe fn line_string_unchecked(&self, i: usize) -> Self::InnerLineStringType<'_> {
        self.get(i).unwrap()
    }
}

geo!(MultiLineStringRef => MultiLineString);

impl<'input> geo_traits::GeometryCollectionTrait for CollectionRef<'input> {
    type GeometryType<'a>
        = GeometryRef<'a>
    where
        Self: 'a;

    fn num_geometries(&self) -> usize {
        self.len()
    }

    unsafe fn geometry_unchecked(&self, i: usize) -> Self::GeometryType<'_> {
        self.get(i).unwrap()
    }
}

geo!(CollectionRef => GeometryCollection);

impl<'input> geo_traits::GeometryTrait for GeometryRef<'input> {
    type T = f64;

    type PointType<'a>
        = PointRef<'a>
    where
        Self: 'a;

    type LineStringType<'a>
        = LineStringRef<'a>
    where
        Self: 'a;

    type PolygonType<'a>
        = PolygonRef<'a>
    where
        Self: 'a;

    type MultiPointType<'a>
        = MultiPointRef<'a>
    where
        Self: 'a;

    type MultiLineStringType<'a>
        = MultiLineStringRef<'a>
    where
        Self: 'a;

    type MultiPolygonType<'a>
        = MultiPolygonRef<'a>
    where
        Self: 'a;

    type GeometryCollectionType<'a>
        = CollectionRef<'a>
    where
        Self: 'a;

    type RectType<'a>
        = UnimplementedRect<Self::T>
    where
        Self: 'a;

    type TriangleType<'a>
        = UnimplementedTriangle<Self::T>
    where
        Self: 'a;

    type LineType<'a>
        = UnimplementedLine<Self::T>
    where
        Self: 'a;

    fn dim(&self) -> geo_traits::Dimensions {
        self.dims().into()
    }

    fn as_type(
        &self,
    ) -> geo_traits::GeometryType<
        '_,
        Self::PointType<'_>,
        Self::LineStringType<'_>,
        Self::PolygonType<'_>,
        Self::MultiPointType<'_>,
        Self::MultiLineStringType<'_>,
        Self::MultiPolygonType<'_>,
        Self::GeometryCollectionType<'_>,
        Self::RectType<'_>,
        Self::TriangleType<'_>,
        Self::LineType<'_>,
    > {
        match self {
            GeometryRef::Point(p) => geo_traits::GeometryType::Point(p),
            GeometryRef::LineString(ls) => geo_traits::GeometryType::LineString(ls),
            GeometryRef::Polygon(poly) => geo_traits::GeometryType::Polygon(poly),
            GeometryRef::MultiPoint(mp) => geo_traits::GeometryType::MultiPoint(mp),
            GeometryRef::MultiLineString(mls) => geo_traits::GeometryType::MultiLineString(mls),
            GeometryRef::MultiPolygon(mpoly) => geo_traits::GeometryType::MultiPolygon(mpoly),
            GeometryRef::Collection(gc) => geo_traits::GeometryType::GeometryCollection(gc),
        }
    }
}
