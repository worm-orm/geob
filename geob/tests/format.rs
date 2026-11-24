use geob::{GeoType, Geob, GeobRef, SRID};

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
        "SRID=1;LINESTRING(1 2 3 4)",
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
    let bytes = geob.as_ref().bytes;
    for n in 0..bytes.len() {
        assert!(Geob::from_bytes(&bytes[..n]).is_err(), "{n}");
        assert!(GeobRef::from_bytes(&bytes[..n]).is_err(), "{n}");
    }
    for ty in 0..=9u8 {
        // Declares u32::MAX elements
        let b = [1, 0, 0, 0, 0, ty, 255, 255, 255, 255];
        assert!(Geob::from_bytes(&b[..]).is_err(), "{ty}");
    }
    let mut deep = vec![1, 0, 0, 0, 0];
    for _ in 0..100_000 {
        deep.extend([7, 1, 0, 0, 0]);
    }
    assert!(Geob::from_bytes(deep).is_err());
}

#[test]
fn big_endian() {
    let mut b = vec![0, 0, 0, 0x10, 0xe6, 7, 0, 0, 0, 1, 1];
    b.extend(1.5f64.to_be_bytes());
    b.extend(2f64.to_be_bytes());
    let geob = Geob::from_bytes(b).unwrap();
    assert_eq!(
        geob.to_string(),
        "SRID=4326;GEOMETRYCOLLECTION(POINT(1.5 2))"
    );
    assert_eq!(geob, text("SRID=4326;GEOMETRYCOLLECTION(POINT(1.5 2))"));
}

#[test]
fn set_srid() {
    let mut geob = text("SRID=4326;POINT(1.5 2.5)");
    let other = geob.clone();
    geob.set_srid(SRID::WEB_MERCATOR);
    assert_eq!(geob.to_string(), "SRID=3857;POINT(1.5 2.5)");
    assert_eq!(other.srid(), SRID::WGS84);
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
