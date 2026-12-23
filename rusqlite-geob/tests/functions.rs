use geob::Geob;
use rusqlite::{Connection, types::Value};

fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    rusqlite_geob::register(&db).unwrap();
    db
}

fn eval(sql: &str) -> rusqlite::Result<Value> {
    db().query_row(&format!("SELECT {sql}"), [], |r| r.get(0))
}

fn num(sql: &str) -> f64 {
    match eval(sql).unwrap() {
        Value::Real(v) => v,
        v => panic!("{sql}: {v:?}"),
    }
}

#[test]
fn null_propagates() {
    for f in [
        "ST_FromText(NULL)",
        "ST_ToText(NULL)",
        "ST_GetSRID(NULL)",
        "ST_GetType(NULL)",
        "ST_Distance(NULL, 'SRID=1;POINT(1 2)')",
        "ST_Distance('SRID=1;POINT(1 2)', NULL)",
        "ST_Within(NULL, NULL)",
        "ST_Contains(NULL, NULL)",
        "ST_Intersects(NULL, NULL)",
        "ST_Envelope(NULL)",
        "ST_Area(NULL)",
        "ST_Area(NULL, true)",
        "ST_Perimeter(NULL)",
        "ST_Centroid(NULL)",
        "ST_Envelope('SRID=1;LINESTRING EMPTY')",
        "ST_Envelope('SRID=1;POINT EMPTY')",
        "ST_Centroid('SRID=1;LINESTRING EMPTY')",
        "ST_Centroid('SRID=1;POINT EMPTY')",
    ] {
        assert_eq!(eval(f).unwrap(), Value::Null, "{f}");
    }
}

#[test]
fn errors() {
    for f in ["Distance", "Within", "Contains", "Intersects"] {
        let sql = format!("ST_{f}('SRID=1;POINT(1 2)', 'SRID=2;POINT(1 2)')");
        assert!(eval(&sql).unwrap_err().to_string().contains("SRID"), "{f}");
    }
    let err =
        eval("ST_Distance('SRID=4326;POINT(1 2)', 'SRID=4326;LINESTRING(1 2, 3 4)')").unwrap_err();
    assert!(err.to_string().contains("POINT"), "{err}");
    assert!(eval("ST_ToText(1)").is_err());
}

#[test]
fn values() {
    assert!(
        (num("ST_Distance('SRID=4326;POINT(0 0)', 'SRID=4326;POINT(0 1)')") - 111_195.).abs() < 10.
    );
    assert_eq!(
        eval("ST_Within('SRID=1;POINT(1 1)', 'SRID=1;POLYGON((0 0, 2 0, 2 2, 0 2, 0 0))')")
            .unwrap(),
        Value::Integer(1)
    );
    assert_eq!(eval("ST_ToText(ST_Envelope('SRID=1;LINESTRING(0 1, 2 3)'))").unwrap(),
        eval("ST_ToText('SRID=1;' || substr(ST_ToText(ST_Envelope('SRID=1;LINESTRING(2 3, 0 1)')), 8))").unwrap());
}

fn close(sql: &str, expected: f64) {
    let v = num(sql);
    assert!((v - expected).abs() < 1e-9, "{sql}: {v} != {expected}");
}

#[test]
fn planar_distance() {
    close(
        "ST_Distance('SRID=3857;POINT(0 0)', 'SRID=3857;POINT(3 4)')",
        5.,
    );
    close(
        "ST_Distance('SRID=3857;POINT(0 5)', 'SRID=3857;LINESTRING(-1 0, 1 0)')",
        5.,
    );
    close(
        "ST_Distance('SRID=3857;POLYGON((0 0, 1 0, 1 1, 0 1, 0 0))', \
         'SRID=3857;POLYGON((4 5, 5 5, 5 6, 4 6, 4 5))')",
        5.,
    );
    // Overlapping
    close(
        "ST_Distance('SRID=3857;POINT(1 1)', 'SRID=3857;POLYGON((0 0, 2 0, 2 2, 0 2, 0 0))')",
        0.,
    );
}

#[test]
fn unknown_srid_is_planar() {
    close("ST_Distance('POINT(0 0)', 'POINT(3 4)')", 5.);
    close("ST_Distance('SRID=0;POINT(0 0)', 'SRID=0;POINT(3 4)')", 5.);
    close("ST_Area('POLYGON((0 0, 2 0, 2 2, 0 2, 0 0))')", 4.);
}

#[test]
fn planar_area_and_perimeter() {
    let square = "'SRID=3857;POLYGON((0 0, 2 0, 2 2, 0 2, 0 0))'";
    close(&format!("ST_Area({square})"), 4.);
    close(&format!("ST_Area({square}, true)"), 4.);
    close(&format!("ST_Area({square}, false)"), 4.);
    close(&format!("ST_Perimeter({square})"), 8.);

    // Clockwise
    close(
        "ST_Area('SRID=3857;POLYGON((0 0, 0 2, 2 2, 2 0, 0 0))')",
        4.,
    );

    let holed = "'SRID=3857;POLYGON((0 0, 4 0, 4 4, 0 4, 0 0), (1 1, 2 1, 2 2, 1 2, 1 1))'";
    close(&format!("ST_Area({holed})"), 15.);
    close(&format!("ST_Perimeter({holed})"), 20.);

    close(
        "ST_Perimeter('SRID=3857;MULTIPOLYGON(((0 0, 1 0, 1 1, 0 1, 0 0)), ((5 5, 7 5, 7 7, 5 7, 5 5)))')",
        12.,
    );
    close(
        "ST_Perimeter('SRID=3857;GEOMETRYCOLLECTION(POINT(0 0), POLYGON((0 0, 1 0, 1 1, 0 1, 0 0)))')",
        4.,
    );
    close("ST_Perimeter('SRID=3857;LINESTRING(0 0, 3 4)')", 0.);
}

#[test]
fn geographic_measures() {
    let square = "'SRID=4326;POLYGON((0 0, 1 0, 1 1, 0 1, 0 0))'";
    let perimeter = num(&format!("ST_Perimeter({square})"));
    assert!((440_000. ..446_000.).contains(&perimeter), "{perimeter}");
    let distance = num("ST_Distance('SRID=4258;POINT(0 0)', 'SRID=4258;POINT(0 1)')");
    assert!((distance - 111_195.).abs() < 10., "{distance}");
}

#[test]
fn area_ignores_winding() {
    let ccw = "'SRID=4326;POLYGON((0 0, 1 0, 1 1, 0 1, 0 0))'";
    let cw = "'SRID=4326;POLYGON((0 0, 0 1, 1 1, 1 0, 0 0))'";
    for args in ["", ", true", ", false"] {
        let a = num(&format!("ST_Area({ccw}{args})"));
        let b = num(&format!("ST_Area({cw}{args})"));
        assert!((1.2e10..1.25e10).contains(&a), "{args} {a}");
        assert!((a - b).abs() < 1., "{args} {a} {b}");
    }
}

#[test]
fn add_column() {
    let db = db();
    db.execute_batch(r#"CREATE TABLE "my ""table"(id INTEGER, "a col" BLOB)"#)
        .unwrap();
    db.query_row(
        r#"SELECT ST_AddColumn('my "table', 'a col', 4326)"#,
        [],
        |_| Ok(()),
    )
    .unwrap();
    let insert = |v: Option<&str>| {
        db.execute(
            r#"INSERT INTO "my ""table" VALUES (1, ?)"#,
            [v.map(|v| Geob::from_text(v).unwrap())],
        )
    };
    insert(None).unwrap();
    insert(Some("SRID=4326;POINT(1 2)")).unwrap();
    assert!(insert(Some("SRID=1;POINT(1 2)")).is_err());
}

#[cfg(feature = "proj")]
#[test]
fn transform() {
    assert_eq!(eval("ST_Transform(NULL, 3857)").unwrap(), Value::Null);
    assert_eq!(
        eval("ST_GetSRID(ST_Transform('SRID=4326;POINT(12 55)', 3857))").unwrap(),
        Value::Integer(3857)
    );
    assert!(eval("ST_Transform('SRID=4326;POINT(12 55)', 999999)").is_err());
}

#[test]
fn wkb() {
    let hex = "0101000020E6100000000000000000F03F0000000000000040";
    let same = |sql: &str, text: &str| {
        assert_eq!(eval(sql).unwrap(), Value::Text(text.into()), "{sql}");
    };
    same("ST_AsHexEWKB('SRID=4326;POINT(1 2)')", hex);
    same("hex(ST_AsEWKB('SRID=4326;POINT(1 2)'))", hex);
    same(
        "hex(ST_AsBinary('SRID=4326;POINT(1 2)'))",
        "0101000000000000000000F03F0000000000000040",
    );
    same(
        "hex(ST_AsBinary('POINT(1 2 3)'))",
        "01E9030000000000000000F03F00000000000000400000000000000840",
    );
    same(&format!("ST_ToText('{hex}')"), "SRID=4326;POINT(1 2)");
    same(
        &format!("ST_ToText(ST_GeomFromEWKB(x'{hex}'))"),
        "SRID=4326;POINT(1 2)",
    );
    same(
        &format!("ST_ToText(ST_GeomFromWKB(x'{hex}', 3857))"),
        "SRID=3857;POINT(1 2)",
    );
    same(
        "ST_ToText(ST_GeomFromWKB(ST_AsBinary('SRID=1;POINT(1 2 3)'), 1))",
        "SRID=1;POINT(1 2 3)",
    );
    assert!(eval("ST_GeomFromEWKB(x'0101')").is_err());
    for f in [
        "ST_AsEWKB(NULL)",
        "ST_AsBinary(NULL)",
        "ST_AsHexEWKB(NULL)",
        "ST_GeomFromEWKB(NULL)",
        "ST_GeomFromWKB(NULL, 1)",
    ] {
        assert_eq!(eval(f).unwrap(), Value::Null, "{f}");
    }
}
