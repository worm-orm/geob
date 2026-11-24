use geob::{Geob, GeobRef};
use tokio_postgres::types::{FromSql, IsNull, Kind, ToSql, Type, private::BytesMut};

fn text(s: &str) -> Geob {
    Geob::from_text(s).unwrap()
}

fn postgis(name: &str) -> Type {
    Type::new(name.into(), 50_000, Kind::Simple, "public".into())
}

#[test]
fn accepts() {
    for ty in [postgis("geometry"), postgis("geography"), Type::BYTEA] {
        assert!(<Geob as ToSql>::accepts(&ty) && <Geob as FromSql>::accepts(&ty));
        assert!(<GeobRef as ToSql>::accepts(&ty) && <GeobRef as FromSql>::accepts(&ty));
    }
    for ty in [Type::TEXT, Type::POINT, Type::JSONB, postgis("raster")] {
        assert!(!<Geob as ToSql>::accepts(&ty) && !<Geob as FromSql>::accepts(&ty));
        assert!(!<GeobRef as ToSql>::accepts(&ty) && !<GeobRef as FromSql>::accepts(&ty));
        assert!(
            text("POINT(1 2)")
                .to_sql_checked(&ty, &mut BytesMut::new())
                .is_err()
        );
    }
}

#[test]
fn round_trip() {
    let ty = postgis("geometry");
    let geob = text("SRID=4326;LINESTRING(1 2 3, 4 5 6)");
    for value in [&geob as &dyn ToSql, &geob.as_ref()] {
        let mut out = BytesMut::new();
        // Must append
        out.extend_from_slice(b"x");
        assert!(matches!(
            value.to_sql_checked(&ty, &mut out).unwrap(),
            IsNull::No
        ));
        assert_eq!(&out[1..], geob.as_bytes());
        assert_eq!(Geob::from_sql(&ty, &out[1..]).unwrap(), geob);
        assert_eq!(GeobRef::from_sql(&ty, &out[1..]).unwrap(), geob.as_ref());
    }
    // CIRCULARSTRING is not supported
    let curve = [1, 8, 0, 0, 0, 0, 0, 0, 0];
    assert!(Geob::from_sql(&ty, &curve).is_err());
    assert!(GeobRef::from_sql(&ty, &curve).is_err());
}

/// Needs a database with PostGIS:
/// `GEOB_POSTGRES="host=localhost user=postgres password=postgres" cargo test -p geob --features postgres -- --ignored`
#[test]
#[ignore = "needs PostGIS"]
fn live() {
    let config = std::env::var("GEOB_POSTGRES").expect("GEOB_POSTGRES");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let (client, connection) = tokio_postgres::connect(&config, tokio_postgres::NoTls)
            .await
            .unwrap();
        rt.spawn(connection);

        client
            .batch_execute("CREATE TEMP TABLE geob_test(g geometry, b bytea, p geography)")
            .await
            .unwrap();

        let null: Option<Geob> = client
            .query_one("SELECT NULL::geometry", &[])
            .await
            .unwrap()
            .get(0);
        assert!(null.is_none());

        for line in include_str!("vectors/geos.txt").lines() {
            let [flavor, _, srid, wkt, hex] = line.split('|').collect::<Vec<_>>()[..] else {
                continue;
            };
            if flavor != "extended" {
                continue;
            }
            let geob = Geob::from_hex(hex).unwrap();

            // Written by geob and read by PostGIS, and the other way
            let row = client
                .query_one(
                    "INSERT INTO geob_test VALUES ($1, $2, NULL)
                     RETURNING g, b, encode(ST_AsEWKB(g, 'NDR'), 'hex'), ST_SRID(g)",
                    &[&geob, &geob],
                )
                .await
                .unwrap_or_else(|err| panic!("{line}: {err:?}"));
            let read: Geob = row.get(0);
            let bytes: Geob = row.get(1);
            assert_eq!(read.to_string(), geob.to_string(), "{line}");
            assert_eq!(row.get::<_, GeobRef>(0).to_string(), geob.to_string());
            assert_eq!(bytes.as_bytes(), geob.as_bytes());
            assert_eq!(row.get::<_, i32>(3).to_string(), srid);
            // The same text gives the same bytes
            if cfg!(target_endian = "little") && geob.dims() == text(wkt).dims() {
                let parsed = text(&format!("SRID={srid};{wkt}"));
                assert_eq!(
                    parsed.to_hex().to_lowercase(),
                    row.get::<_, String>(2),
                    "{line}"
                );
            }
        }

        let point = text("SRID=4326;POINT(12 55)");
        let read: Geob = client
            .query_one("SELECT $1::geography", &[&point])
            .await
            .unwrap()
            .get(0);
        assert_eq!(read, point);

        let many = vec![point.clone(), text("SRID=4326;POINT(1 2)")];
        let read: Vec<Geob> = client
            .query_one("SELECT $1::geometry[]", &[&many])
            .await
            .unwrap()
            .get(0);
        assert_eq!(read, many);

        // Curves are an error, not a panic
        let row = client
            .query_one("SELECT 'CIRCULARSTRING(0 0, 1 1, 2 0)'::geometry", &[])
            .await
            .unwrap();
        assert!(row.try_get::<_, Geob>(0).is_err());
    });
}
