#![cfg(feature = "index")]
use geob::Geob;
use rusqlite::{Connection, Params};

fn open() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    rusqlite_geob::register(&db).unwrap();
    db
}

fn g(s: &str) -> Geob {
    Geob::from_text(&format!("SRID=4326;{s}")).unwrap()
}

fn create(ty: &str) -> Connection {
    let db = open();
    db.execute_batch(&format!(
        "CREATE TABLE t(g BLOB); CREATE VIRTUAL TABLE i USING SpartialIndex(table='t', column='g', srid=4326, type='{ty}')"
    ))
    .unwrap();
    db
}

fn add(db: &Connection, s: &str) {
    db.execute("INSERT INTO t VALUES (?)", [g(s)]).unwrap();
}

fn points() -> Connection {
    let db = create("point");
    for x in 0..10 {
        add(&db, &format!("POINT({x} 0)"));
    }
    db
}

fn try_ids<P: Params>(db: &Connection, sql: &str, p: P) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = db.prepare(&format!("SELECT id FROM i {sql}"))?;
    let mut ids = stmt
        .query_map(p, |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    ids.sort();
    Ok(ids)
}

fn ids(db: &Connection, sql: &str) -> Vec<i64> {
    let p = g("POINT(0 0)");
    if sql.contains("$1") {
        try_ids(db, sql, [p])
    } else {
        try_ids(db, sql, [])
    }
    .unwrap()
}

#[test]
fn distance() {
    let db = points(); // one degree is ~111195 m
    assert_eq!(
        ids(&db, "WHERE geometry = $1 AND distance < 250000"),
        [1, 2, 3]
    );
    assert_eq!(
        ids(&db, "WHERE geometry = $1 AND distance <= 250000"),
        [1, 2, 3]
    );
    assert_eq!(
        ids(&db, "WHERE geometry = $1 AND distance > 850000"),
        [9, 10]
    );
    assert_eq!(
        ids(&db, "WHERE geometry = $1 AND distance >= 850000"),
        [9, 10]
    );
    assert_eq!(ids(&db, "WHERE geometry = $1 AND distance = 0"), [1]);
    assert_eq!(ids(&db, "WHERE geometry = $1 AND distance < 0"), []);
    assert_eq!(
        ids(
            &db,
            "WHERE geometry = $1 AND distance > 200000 AND distance < 350000"
        ),
        [3, 4]
    );
    assert_eq!(
        ids(
            &db,
            "WHERE geometry = $1 AND distance BETWEEN 200000 AND 350000"
        ),
        [3, 4]
    );
    assert_eq!(
        ids(
            &db,
            "WHERE geometry = $1 AND distance < 900000 AND distance < 250000"
        ),
        [1, 2, 3]
    );
    assert_eq!(
        ids(
            &db,
            "WHERE geometry = $1 AND distance != 0 AND distance < 250000"
        ),
        [2, 3]
    );
    assert_eq!(ids(&db, "WHERE geometry = $1 AND distance < NULL"), []);
    assert_eq!(
        ids(&db, "WHERE geometry = $1 AND distance < 250000 AND id = 2"),
        [2]
    );
    let d: f64 = db
        .query_row("SELECT distance FROM i WHERE geometry = ? AND distance < 250000 ORDER BY distance DESC LIMIT 1", [g("POINT(0 0)")], |r| r.get(0))
        .unwrap();
    assert!((d - 222_390.).abs() < 10.);
    assert!(try_ids(&db, "WHERE distance < 1", []).is_err());
    assert!(
        try_ids(
            &db,
            "WHERE distance < 1 AND geometry = ?",
            [g("LINESTRING(1 2, 3 4)")]
        )
        .is_err()
    );
    assert_eq!(
        try_ids(&db, "WHERE distance < 1 AND geometry = ?", [None::<Geob>]).unwrap(),
        []
    );
}

#[test]
fn distance_matches_st_distance() {
    let db = create("point");
    for x in (-180..=180).step_by(10) {
        for y in (-90..=90).step_by(10) {
            add(&db, &format!("POINT({x} {y})"));
        }
    }
    for q in [
        "POINT(0 0)",
        "POINT(179 5)",
        "POINT(-175 -80)",
        "POINT(30 89)",
        "POINT(10 60)",
    ] {
        for d in [1e3, 5e5, 1.2e6, 5e6, 1.5e7, 3e7] {
            let a = try_ids(&db, "WHERE geometry = ? AND distance < ?", (g(q), d)).unwrap();
            let mut stmt = db
                .prepare("SELECT rowid FROM t WHERE ST_Distance(g, ?) < ? ORDER BY 1")
                .unwrap();
            let b: Vec<i64> = stmt
                .query_map((g(q), d), |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert_eq!(a, b, "{q} {d}");
        }
    }
}

#[test]
fn match_and_id() {
    let db = points();
    let area = || [g("POLYGON((1.5 -1, 4.5 -1, 4.5 1, 1.5 1, 1.5 -1))")];
    assert_eq!(
        try_ids(&db, "WHERE geometry MATCH ?", area()).unwrap(),
        [3, 4, 5]
    );
    assert_eq!(
        try_ids(&db, "WHERE geometry MATCH ? AND id = 4", area()).unwrap(),
        [4]
    );
    assert_eq!(
        try_ids(&db, "WHERE id = 4 AND geometry MATCH ?", area()).unwrap(),
        [4]
    );
    assert_eq!(ids(&db, "WHERE geometry = $1"), [1]);
    assert_eq!(ids(&db, "WHERE id > 8"), [9, 10]);
    assert_eq!(ids(&db, "WHERE rowid = 8"), [8]);
    assert_eq!(ids(&db, "WHERE id = NULL"), []);
    assert_eq!(ids(&db, "WHERE id IN (2, 3)"), [2, 3]);
    assert_eq!(ids(&db, "LIMIT 2").len(), 2);
    assert_eq!(ids(&db, "WHERE geometry IS NOT NULL").len(), 10);
    let n: i64 = db
        .query_row("SELECT count(*) FROM t JOIN i ON i.id = t.rowid", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(n, 10);
}

#[test]
fn equality_is_exact() {
    let db = create("geometry");
    add(&db, "LINESTRING(0 0, 10 10)");
    add(&db, "POINT(5 5)");
    assert_eq!(
        try_ids(&db, "WHERE geometry = ?", [g("LINESTRING(0 0, 10 10)")]).unwrap(),
        [1]
    );
}

#[test]
fn sync() {
    for ty in ["point", "geometry"] {
        let db = create(ty);
        add(&db, "POINT(1 1)");
        db.execute("INSERT INTO t VALUES (NULL)", []).unwrap();
        add(&db, "POINT EMPTY");
        db.execute("INSERT INTO t(rowid, g) VALUES (-5, ?)", [g("POINT(3 3)")])
            .unwrap();
        assert_eq!(ids(&db, ""), [-5, 1]);
        db.execute("UPDATE t SET g = ? WHERE rowid = 2", [g("POINT(2 2)")])
            .unwrap();
        assert_eq!(ids(&db, ""), [-5, 1, 2]);
        db.execute("UPDATE t SET g = NULL WHERE rowid = 1", [])
            .unwrap();
        assert_eq!(ids(&db, ""), [-5, 2]);
        db.execute("UPDATE t SET rowid = 20 WHERE rowid = 2", [])
            .unwrap();
        assert_eq!(ids(&db, ""), [-5, 20]);
        db.execute("DELETE FROM t", []).unwrap();
        assert_eq!(ids(&db, ""), []);
    }
}

#[test]
fn validates() {
    let db = points();
    assert!(
        db.execute("INSERT INTO t VALUES (?)", [g("LINESTRING(1 2, 3 4)")])
            .is_err()
    );
    let other = Geob::from_text("SRID=1;POINT(1 2)").unwrap();
    assert!(db.execute("INSERT INTO t VALUES (?)", [&other]).is_err());
    assert!(db.execute("UPDATE t SET g = ?", [&other]).is_err());
    let n: i64 = db
        .query_row("SELECT count(*) FROM t", [], |r| r.get(0))
        .unwrap();
    assert_eq!((n, ids(&db, "").len()), (10, 10));

    let db = open();
    db.execute_batch("CREATE TABLE t(g BLOB)").unwrap();
    add(&db, "LINESTRING(1 2, 3 4)");
    let make = |ty: &str| {
        db.execute_batch(&format!("CREATE VIRTUAL TABLE i USING SpartialIndex(table='t', column='g', srid=4326, type='{ty}')"))
    };
    assert!(make("point").is_err());
    assert!(make("nope").unwrap_err().to_string().contains("nope"));
    // A failed create leaves nothing behind
    add(&db, "LINESTRING(1 2, 3 4)");
    make("geometrycollection").unwrap();
}

#[test]
fn many_indexes_and_drop() {
    let db = points();
    db.execute_batch("CREATE VIRTUAL TABLE j USING SpartialIndex(table='t', column='g', srid=4326, type='geometry')").unwrap();
    add(&db, "POINT(50 50)");
    let count = |t: &str| {
        db.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
    };
    assert_eq!((count("i"), count("j")), (11, 11));
    db.execute_batch("DROP TABLE i").unwrap();
    add(&db, "POINT(51 50)");
    assert_eq!(count("j"), 12);
    db.execute_batch("DROP TABLE j").unwrap();
    add(&db, "POINT(52 50)");
    assert_eq!(count("sqlite_schema WHERE type = 'trigger'"), 0);
}

#[test]
fn modify_while_reading() {
    let db = points();
    let mut stmt = db.prepare("SELECT id FROM i").unwrap();
    let mut rows = stmt.query([]).unwrap();
    let mut n = 0;
    while let Some(row) = rows.next().unwrap() {
        let id: i64 = row.get(0).unwrap();
        db.execute("DELETE FROM t WHERE rowid = ?", [id]).unwrap();
        n += 1;
    }
    drop(rows);
    assert_eq!((n, ids(&db, "").len()), (10, 0));
}

#[test]
fn quoted_names_and_reopen() {
    let path = std::env::temp_dir().join(format!("geob-index-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let conn = || {
        let db = Connection::open(&path).unwrap();
        rusqlite_geob::register(&db).unwrap();
        db
    };
    let db = conn();
    db.execute_batch(r#"CREATE TABLE "my t"("a b" BLOB); CREATE VIRTUAL TABLE "i x" USING SpartialIndex(table='my t', column='a b', srid=4326, type='point')"#).unwrap();
    db.execute(
        r#"INSERT INTO "my t" VALUES (?), (NULL)"#,
        [g("POINT(1 2)")],
    )
    .unwrap();
    drop(db);
    let db = conn();
    db.execute(r#"INSERT INTO "my t" VALUES (?)"#, [g("POINT(1 2)")])
        .unwrap();
    let n: i64 = db
        .query_row(r#"SELECT count(*) FROM "i x""#, [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 2);
    drop(db);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn keeps_z() {
    for ty in ["point", "geometry"] {
        let db = create(ty);
        add(&db, "POINT(1 2 3)");
        let s: String = db
            .query_row("SELECT ST_ToText(geometry) FROM i", [], |r| r.get(0))
            .unwrap();
        assert_eq!(s, "SRID=4326;POINT(1 2 3)");
        assert_eq!(
            try_ids(&db, "WHERE geometry = ?", [g("POINT(1 2 3)")]).unwrap(),
            [1]
        );
        assert_eq!(
            try_ids(&db, "WHERE geometry = ?", [g("POINT(1 2 4)")]).unwrap(),
            []
        );
    }
}
