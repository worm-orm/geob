use geob::{Dims, GeoType, Geob, GeobRef, SRID};

fn text(s: &str) -> Geob {
    Geob::from_text(s).unwrap_or_else(|e| panic!("{s}: {e}"))
}

/// Parse text, check that the bytes are valid and that it displays as `expected`.
fn check(input: &str, expected: &str, ty: GeoType) {
    let geob = text(input);
    assert_eq!(geob.to_string(), expected);
    assert_eq!(geob.kind(), ty);
    assert!(geob.is(ty));
    assert_eq!(text(expected).to_string(), expected);
    let _ = format!("{geob:?}");
    let bytes = geob.as_ref().bytes.to_vec();
    assert_eq!(bytes.len(), geob.len());
    let reread = Geob::from_bytes(bytes).unwrap();
    assert_eq!(reread.to_string(), expected);
    assert_eq!(reread.len(), geob.len());
}

#[test]
fn round_trip_all_types() {
    for (s, ty) in [
        ("POINT(1 -2.5)", GeoType::Point),
        ("LINESTRING(1 2, 3 4)", GeoType::LineString),
        (
            "POLYGON((0 0, 4 0, 4 4, 0 0), (1 1, 2 1, 2 2, 1 1))",
            GeoType::Polygon,
        ),
        ("MULTIPOINT(1 2, 3 4)", GeoType::MultiPoint),
        (
            "MULTILINESTRING((1 2, 3 4), (5 6, 7 8))",
            GeoType::MultiLineString,
        ),
        (
            "MULTIPOLYGON(((0 0, 1 0, 1 1, 0 0)), ((2 2, 3 2, 3 3, 2 2)))",
            GeoType::MultiPolygon,
        ),
        (
            "GEOMETRYCOLLECTION(POINT(1 2), LINESTRING(1 2, 3 4), GEOMETRYCOLLECTION(POINT(5 6)), MULTIPOLYGON(((0 0, 1 0, 1 1, 0 0))))",
            GeoType::Collection,
        ),
    ] {
        let s = format!("SRID=4326;{s}");
        check(&s, &s, ty);
    }
}

#[test]
fn round_trip_empty() {
    for s in [
        "POINT",
        "LINESTRING",
        "POLYGON",
        "MULTIPOINT",
        "MULTILINESTRING",
        "MULTIPOLYGON",
        "GEOMETRYCOLLECTION",
    ] {
        let geob = text(&format!("SRID=1;{s} EMPTY"));
        assert_eq!(geob.to_string(), format!("SRID=1;{s} EMPTY"));
        Geob::from_bytes(geob.as_ref().bytes).unwrap();
    }
}

#[test]
fn lenient_text() {
    check(
        "SRID=1; POINT ( +1. .5e+1 ) ",
        "SRID=1;POINT(1 5)",
        GeoType::Point,
    );
    check(
        "SRID=1;LINESTRING()",
        "SRID=1;LINESTRING EMPTY",
        GeoType::LineString,
    );
    check(
        "SRID=1;MULTIPOINT((1 2) , ( 3 4 ))",
        "SRID=1;MULTIPOINT(1 2, 3 4)",
        GeoType::MultiPoint,
    );
    check(
        "SRID=1;POLYGON( (1.0 2.0 , 1e2 3) )",
        "SRID=1;POLYGON((1 2, 100 3))",
        GeoType::Polygon,
    );
}

#[test]
fn invalid_text() {
    for s in [
        "SRID=-1;POINT(1 2)",
        "SRID=4294967296;POINT(1 2)",
        "SRID=99999999999999999999999999999999999999999999;POINT(1 2)",
        "SRID=1;POINT(1 2) x",
        "SRID=1;POINT(1)",
        "SRID=1;POINT(- 2)",
        "SRID=1;LINESTRING(1 2,)",
        "SRID=1;LINESTRING(1 2 3 4 5)",
        "SRID=1;CIRCLE(1 2)",
        "",
    ] {
        assert!(Geob::from_text(s).is_err(), "{s}");
    }
    let deep = "GEOMETRYCOLLECTION(".repeat(100_000);
    assert!(Geob::from_text(&format!("SRID=1;{deep}")).is_err());
}

#[test]
fn invalid_bytes() {
    let geob =
        text("SRID=1;GEOMETRYCOLLECTION(POINT(1 2), POLYGON((1 2, 3 4)), MULTIPOLYGON(((1 2))))");
    let bytes = geob.as_bytes();
    for n in 0..bytes.len() {
        assert!(Geob::from_bytes(&bytes[..n]).is_err(), "{n}");
        assert!(GeobRef::from_bytes(&bytes[..n]).is_err(), "{n}");
    }
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    assert!(Geob::from_bytes(trailing).is_err());
    // Corrupting any byte must not panic
    for i in 0..bytes.len() {
        for value in [0, 1, 2, 7, 127, 255] {
            let mut b = bytes.to_vec();
            b[i] = value;
            if let Ok(geob) = Geob::from_bytes(b) {
                let _ = (geob.to_string(), format!("{geob:?}"), geob.to_wkb());
                let _ = geob.geometry().bbox();
            }
        }
    }
    for ty in 0..=9u8 {
        // Declares u32::MAX elements
        let b = [1, ty, 0, 0, 0, 255, 255, 255, 255];
        assert!(Geob::from_bytes(&b[..]).is_err(), "{ty}");
    }
    let mut deep = Vec::new();
    for _ in 0..100_000 {
        deep.extend([1, 7, 0, 0, 0, 1, 0, 0, 0]);
    }
    assert!(Geob::from_bytes(deep).is_err());
}

#[test]
fn old_format_is_rejected() {
    for srid in [0u32, 1, 2, 7, 3857, 4326, 25832] {
        for ty in 1..=7u8 {
            let mut b = vec![1];
            b.extend(srid.to_le_bytes());
            b.push(ty);
            if ty != 1 {
                b.extend(0u32.to_le_bytes());
            }
            if ty == 1 {
                b.extend(1f64.to_le_bytes());
                b.extend(2f64.to_le_bytes());
            }
            assert!(Geob::from_bytes(b).is_err(), "{srid} {ty}");
        }
    }
}

const Z: u32 = 0x8000_0000;
const M: u32 = 0x4000_0000;
const S: u32 = 0x2000_0000;

/// Encodes from the description of EWKB, independent of the library
#[derive(Clone, Copy)]
struct Reference {
    big: bool,
    dims: Dims,
    iso: bool,
    /// Alternate the endianness of nested geometries
    mixed: bool,
}

impl Reference {
    fn u32(&self, v: u32) -> Vec<u8> {
        if self.big {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
        .to_vec()
    }

    fn head(&self, ty: u32, srid: Option<u32>) -> Vec<u8> {
        let (z, m) = (self.dims.has_z(), self.dims.has_m());
        let mut code = ty;
        if self.iso {
            code += if z { 1000 } else { 0 } + if m { 2000 } else { 0 };
        } else {
            code |= if z { Z } else { 0 } | if m { M } else { 0 };
        }
        if srid.is_some() {
            code |= S;
        }
        let mut out = vec![!self.big as u8];
        out.extend(self.u32(code));
        if let Some(srid) = srid {
            out.extend(self.u32(srid));
        }
        out
    }

    fn coord(&self, i: u32) -> Vec<u8> {
        (0..self.dims.len())
            .flat_map(|n| {
                let v = i as f64 + n as f64 / 4.;
                if self.big {
                    v.to_be_bytes()
                } else {
                    v.to_le_bytes()
                }
            })
            .collect()
    }

    fn coords(&self, n: u32) -> Vec<u8> {
        let mut out = self.u32(n);
        (0..n).for_each(|i| out.extend(self.coord(i)));
        out
    }

    fn encode(&self, ty: u32, srid: Option<u32>) -> Vec<u8> {
        let mut out = self.head(ty, srid);
        let nested = Reference {
            big: self.big != self.mixed,
            ..*self
        };
        match ty {
            1 => out.extend(self.coord(1)),
            2 => out.extend(self.coords(2)),
            3 => {
                out.extend(self.u32(2));
                out.extend(self.coords(4));
                out.extend(self.coords(3));
            }
            4..=6 => {
                out.extend(self.u32(2));
                out.extend(nested.encode(ty - 3, None));
                out.extend(nested.encode(ty - 3, None));
            }
            7 => {
                out.extend(self.u32(6));
                (1..=6).for_each(|ty| out.extend(nested.encode(ty, None)));
            }
            _ => unreachable!(),
        }
        out
    }
}

const DIMS: [Dims; 4] = [Dims::Xy, Dims::Xyz, Dims::Xym, Dims::Xyzm];

#[test]
fn matches_reference() {
    let little = cfg!(target_endian = "little");
    for ty in 1..=7 {
        for dims in DIMS {
            for srid in [None, Some(4326)] {
                let canonical = Reference {
                    big: !little,
                    dims,
                    iso: false,
                    mixed: false,
                };
                let expected = canonical.encode(ty, srid);
                let iso = Reference {
                    iso: true,
                    ..canonical
                }
                .encode(ty, None);
                for big in [false, true] {
                    for mixed in [false, true] {
                        for iso in [false, true] {
                            let bytes = Reference {
                                big,
                                dims,
                                iso,
                                mixed,
                            }
                            .encode(ty, srid);
                            let geob = Geob::from_bytes(bytes.as_slice()).unwrap();
                            assert_eq!(geob.as_bytes(), bytes);
                            assert_eq!(geob.kind() as u32, ty);
                            assert_eq!(geob.dims(), dims);
                            assert_eq!(geob.geometry().dims(), dims);
                            assert_eq!(u32::from(geob.srid()), srid.unwrap_or(0));
                            // Text is parsed to the canonical form
                            let parsed = text(&geob.to_string());
                            assert_eq!(parsed.as_bytes(), expected, "{geob}");
                            assert_eq!(parsed, geob);
                            assert_eq!(Geob::from_hex(&geob.to_hex()).unwrap(), geob);
                            let wkb = Geob::from_bytes(geob.to_wkb()).unwrap();
                            assert_eq!(wkb.to_string(), geob.to_string().replace("SRID=4326;", ""));
                        }
                    }
                }
                assert_eq!(Geob::from_bytes(expected).unwrap().to_wkb(), iso);
            }
        }
    }
}

/// Written by hand from the EWKB description. Not generated by PostGIS
#[test]
fn golden() {
    for (ewkt, hex) in [
        ("POINT(1 2)", "0101000000000000000000F03F0000000000000040"),
        (
            "SRID=4326;POINT(1 2)",
            "0101000020E6100000000000000000F03F0000000000000040",
        ),
        (
            "POINT(1 2 3)",
            "0101000080000000000000F03F00000000000000400000000000000840",
        ),
        (
            "POINTM(1 2 3)",
            "0101000040000000000000F03F00000000000000400000000000000840",
        ),
        (
            "POINT(1 2 3 4)",
            "01010000C0000000000000F03F000000000000004000000000000008400000000000001040",
        ),
        (
            "SRID=4326;POINT EMPTY",
            "0101000020E6100000000000000000F87F000000000000F87F",
        ),
        ("LINESTRING EMPTY", "010200000000000000"),
        (
            "MULTIPOINT(1 2)",
            "0104000000010000000101000000000000000000F03F0000000000000040",
        ),
    ] {
        let geob = Geob::from_hex(hex).unwrap();
        assert_eq!(geob.to_string(), ewkt);
        assert_eq!(geob.to_hex(), hex);
        if cfg!(target_endian = "little") {
            assert_eq!(text(ewkt).to_hex(), hex);
        }
    }
    assert!(Geob::from_hex("010").is_err());
    assert!(Geob::from_hex("0g").is_err());
}

#[test]
fn rejects_inconsistent_nesting() {
    let point = |code: u32, srid: Option<u32>| {
        let mut b = vec![1];
        b.extend(code.to_le_bytes());
        srid.iter().for_each(|m| b.extend(m.to_le_bytes()));
        let ordinates = if code & Z != 0 { 3 } else { 2 };
        (0..ordinates).for_each(|_| b.extend(1f64.to_le_bytes()));
        b
    };
    let wrap = |code: u32, srid: Option<u32>, item: Vec<u8>| {
        let mut b = vec![1];
        b.extend(code.to_le_bytes());
        srid.iter().for_each(|m| b.extend(m.to_le_bytes()));
        b.extend(1u32.to_le_bytes());
        b.extend(item);
        Geob::from_bytes(b)
    };
    assert!(wrap(4, None, point(1, None)).is_ok());
    assert!(wrap(4, None, point(1 | Z, None)).is_err());
    assert!(wrap(5, None, point(1, None)).is_err());
    assert!(wrap(7, None, point(1, None)).is_ok());
    assert!(wrap(7, None, point(1 | Z, None)).is_err());
    assert!(wrap(7 | S, Some(5), point(1 | S, Some(6))).is_err());
    assert!(wrap(7, None, point(1 | S, Some(6))).is_err());

    // A repeated SRID must not survive a change of the outer
    let mut geob = wrap(7 | S, Some(5), point(1 | S, Some(5))).unwrap();
    geob.set_srid(SRID::from(6));
    let reread = Geob::from_bytes(geob.as_bytes()).unwrap();
    assert_eq!(reread.to_string(), "SRID=6;GEOMETRYCOLLECTION(POINT(1 1))");
}

#[test]
fn dimensions_text() {
    for (input, expected) in [
        ("POINT Z (1 2 3)", "POINT(1 2 3)"),
        ("POINTZ(1 2 3)", "POINT(1 2 3)"),
        ("POINT M(1 2 3)", "POINTM(1 2 3)"),
        ("POINT ZM (1 2 3 4)", "POINT(1 2 3 4)"),
        ("SRID=0;POINT(1 2)", "POINT(1 2)"),
        (
            "GEOMETRYCOLLECTION M(POINT M(1 2 3))",
            "GEOMETRYCOLLECTIONM(POINTM(1 2 3))",
        ),
        // Dimensions are known after the empty point
        ("MULTIPOINT(EMPTY, 1 2 3)", "MULTIPOINT(EMPTY, 1 2 3)"),
        ("MULTIPOINT(1 2 3, EMPTY)", "MULTIPOINT(1 2 3, EMPTY)"),
        (
            "GEOMETRYCOLLECTION(POINT EMPTY, POINT EMPTY, LINESTRING(1 2 3 4))",
            "GEOMETRYCOLLECTION(POINT ZM EMPTY, POINT ZM EMPTY, LINESTRING(1 2 3 4))",
        ),
    ] {
        let geob = text(input);
        assert_eq!(geob.to_string(), expected);
        assert_eq!(text(expected).as_bytes(), geob.as_bytes());
        Geob::from_bytes(geob.as_bytes()).unwrap();
    }
    for dims in ["Z", "M", "ZM"] {
        for ty in [
            "POINT",
            "LINESTRING",
            "POLYGON",
            "MULTIPOINT",
            "MULTILINESTRING",
            "MULTIPOLYGON",
            "GEOMETRYCOLLECTION",
        ] {
            let geob = text(&format!("{ty} {dims} EMPTY"));
            assert!(geob.geometry().is_empty());
            assert_eq!(text(&geob.to_string()).as_bytes(), geob.as_bytes());
            Geob::from_bytes(geob.as_bytes()).unwrap();
        }
    }
    for s in [
        "POINT Z (1 2)",
        "POINT M (1 2 3 4)",
        "POINT(1 2 3 4 5)",
        "LINESTRING(1 2, 1 2 3)",
        "GEOMETRYCOLLECTION(POINT(1 2 3), POINTM(1 2 3))",
        "GEOMETRYCOLLECTION Z (POINT M (1 2 3))",
        "SRID=;POINT(1 2)",
    ] {
        assert!(Geob::from_text(s).is_err(), "{s}");
    }
}

#[test]
fn z_m_accessors() {
    let get = |s: &str| {
        let geob = text(s);
        let p = geob.as_point().unwrap();
        (p.z(), p.m())
    };
    assert_eq!(get("POINT(1 2)"), (None, None));
    assert_eq!(get("POINT Z(1 2 3)"), (Some(3.), None));
    assert_eq!(get("POINT M(1 2 3)"), (None, Some(3.)));
    assert_eq!(get("POINT ZM(1 2 3 4)"), (Some(3.), Some(4.)));
    assert_ne!(text("POINT Z(1 2 3)"), text("POINT M(1 2 3)"));
}

#[test]
fn set_srid() {
    let mut geob = text("SRID=4326;POINT(1.5 2.5)");
    let other = geob.clone();
    geob.set_srid(SRID::WEB_MERCATOR);
    assert_eq!(geob.to_string(), "SRID=3857;POINT(1.5 2.5)");
    assert_eq!(other.srid(), SRID::WGS84);
    geob.set_srid(SRID::UNKNOWN);
    assert_eq!(geob.as_bytes(), text("POINT(1.5 2.5)").as_bytes());
    geob.set_srid(SRID::WGS84);
    assert_eq!(geob.as_bytes(), other.as_bytes());
}

#[test]
fn equality() {
    let a = text("SRID=1;GEOMETRYCOLLECTION(POINT(1 2))");
    assert_eq!(a, a.clone());
    assert_ne!(a, text("SRID=1;GEOMETRYCOLLECTION(POINT(1 3))"));
    assert_ne!(a, text("SRID=1;GEOMETRYCOLLECTION(POINT(1 2), POINT(1 2))"));
}

#[test]
fn collection_bbox() {
    let b = text("SRID=1;GEOMETRYCOLLECTION(POINT(1 2), LINESTRING(-1 5, 3 0))")
        .geometry()
        .bbox();
    assert_eq!(<[f64; 4]>::from(b), [-1., 0., 3., 5.]);
}

#[test]
fn to_polygon() {
    assert!(
        text("SRID=1;POLYGON((0 0, 1 1, 0 1, 0 0))")
            .geometry()
            .to_polygon()
            .is_some()
    );
    assert!(text("SRID=1;POINT(1 2)").geometry().to_polygon().is_none());
}

// These features also enable `geo-types`
#[cfg(any(feature = "rstar", feature = "serde"))]
mod geo {
    use super::*;
    use geo_traits::to_geo::ToGeoGeometry;
    use geo_types::{Geometry, GeometryCollection, Line, LineString, Triangle, coord, point};

    fn to_text(g: impl Into<Geometry>) -> String {
        Geob::from_geo_type(&g.into(), SRID::from(1)).to_string()
    }

    #[test]
    fn keeps_dims() {
        for s in [
            "SRID=1;GEOMETRYCOLLECTION(POINT(1 2 3), POINT Z EMPTY, MULTIPOLYGON(((1 2 3, 4 5 6))))",
            "MULTILINESTRINGM((1 2 3, 4 5 6), (7 8 9, 1 2 3))",
            "SRID=1;MULTIPOINT(1 2 3 4, 5 6 7 8)",
        ] {
            let geob = text(s);
            let back = Geob::from_geo_type(&geob.geometry(), geob.srid());
            assert_eq!(back.as_bytes(), geob.as_bytes());
        }
    }

    #[test]
    fn rect_is_closed() {
        let rect = geo_types::Rect::new(coord! {x: 0., y: 1.}, coord! {x: 2., y: 3.});
        let direct = Geob::from_geo_type(&rect, SRID::from(1));
        let polygon = Geob::from_geo_type(&rect.to_polygon(), SRID::from(1));
        assert_eq!(direct.as_bytes(), polygon.as_bytes());
    }

    #[test]
    fn conversions() {
        assert_eq!(
            to_text(Line::new(coord! {x: 0., y: 1.}, coord! {x: 2., y: 3.})),
            "SRID=1;LINESTRING(0 1, 2 3)"
        );
        assert_eq!(
            to_text(Triangle::new(
                coord! {x: 0., y: 0.},
                coord! {x: 1., y: 0.},
                coord! {x: 1., y: 1.}
            )),
            "SRID=1;POLYGON((0 0, 1 0, 1 1, 0 0))"
        );
        assert_eq!(
            to_text(LineString::<f64>::new(vec![])),
            "SRID=1;LINESTRING EMPTY"
        );
    }

    #[test]
    fn collection() {
        let c = Geometry::GeometryCollection(GeometryCollection::new_from(vec![
            point!(x: 1., y: 2.).into(),
            Line::new(coord! {x: 0., y: 1.}, coord! {x: 2., y: 3.}).into(),
        ]));
        let geob = Geob::from_geo_type(&c, SRID::from(1));
        assert_eq!(geob.kind(), GeoType::Collection);
        assert_eq!(
            geob.to_string(),
            "SRID=1;GEOMETRYCOLLECTION(POINT(1 2), LINESTRING(0 1, 2 3))"
        );
        let Geometry::GeometryCollection(back) = geob.geometry().to_geometry() else {
            panic!()
        };
        assert_eq!(back.len(), 2);
    }
}

#[cfg(feature = "rstar")]
#[test]
fn rstar_with_empty() {
    let mut tree = ::rstar::RTree::new();
    for i in 0..50 {
        tree.insert(text(&format!("SRID=1;POINT({i} {i})")));
        tree.insert(text("SRID=1;LINESTRING EMPTY"));
        tree.insert(text("SRID=1;POINT EMPTY"));
    }
    let p = geob::rstar::RStarPoint::new;
    let area = ::rstar::AABB::from_corners(p(9.5, 9.5), p(12.5, 12.5));
    assert_eq!(tree.locate_in_envelope_intersecting(area).count(), 3);
}

#[cfg(feature = "proj")]
#[test]
fn projection() {
    let mut geob = text("SRID=4326;GEOMETRYCOLLECTION(POINT(12 55), LINESTRING(12 55, 13 56))");
    let before = geob.clone();
    assert!(geob.try_project(999_999).is_err());
    assert_eq!(geob, before);
    geob.try_project(3857).unwrap();
    assert_eq!(geob.srid(), SRID::WEB_MERCATOR);
    let back = geob.project_into(4326);
    assert!((back.geometry().bbox().min_x() - 12.).abs() < 1e-6);
    assert!((back.geometry().bbox().max_y() - 56.).abs() < 1e-6);
}

#[cfg(feature = "proj")]
#[test]
fn projection_keeps_z_m() {
    let mut geob =
        text("SRID=4326;GEOMETRYCOLLECTION(POINT(12 55 7 8), MULTIPOINT(12 55 5 6, EMPTY))");
    geob.try_project(3857).unwrap();
    let s = geob.to_string();
    assert!(
        s.starts_with("SRID=3857;GEOMETRYCOLLECTION(POINT(13358"),
        "{s}"
    );
    assert!(s.contains(" 7 8)") && s.ends_with(" 5 6, EMPTY))"), "{s}");
    Geob::from_bytes(geob.as_bytes()).unwrap();
}
