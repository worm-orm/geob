//! The `SpartialIndex` virtual table.
//!
//! On a point index, the `distance` column follows the index's `srid`, like
//! `ST_Distance`: meters on a sphere for a geographic SRID, otherwise
//! Euclidean in the SRID's units.

use std::num::ParseIntError;

use core::fmt::Write as _;
use geob::{Geob, SRID};
use rusqlite::{
    Connection, Error, Result,
    ffi::{self, sqlite3_vtab},
    vtab::{self, CreateVTab, IndexConstraintOp, UpdateVTab, VTab, VTabConnection, VTabKind},
};

mod cursor;
mod tree;
mod types;

use crate::{
    index::types::{DISTANCE_IDX, GEO_IDX, ID_IDX, QueryPlanFlags, ROWID_IDX},
    template::{Lookup, quote, replace},
};

use self::{cursor::SpartialIndexCursor, tree::RStarTree};

use self::types::GeometryType;

const CREATE_TRIGGERS: &str = include_str!("column_index.sql");
const DROP_TRIGGERS: &str = include_str!("drop_index.sql");

pub fn register_module(conn: &Connection) -> Result<()> {
    conn.create_module(
        "SpartialIndex",
        vtab::update_module::<SpartialIndex>(),
        None,
    )
}

#[derive(Default)]
struct Options<'a> {
    table: Option<&'a str>,
    column: Option<&'a str>,
    srid: Option<u32>,
    ty: Option<GeometryType>,
}

#[repr(C)]
pub struct SpartialIndex {
    base: ffi::sqlite3_vtab,
    db: *mut ffi::sqlite3,
    schema: String,
    tree: tree::RStarTree,
    name: String,
    srid: SRID,
    table: String,
    column: String,
    ty: GeometryType,
}

unsafe impl<'vtab> VTab<'vtab> for SpartialIndex {
    type Aux = ();

    type Cursor = cursor::SpartialIndexCursor<'vtab>;

    fn connect(
        db: &mut rusqlite::vtab::VTabConnection,
        _aux: Option<&Self::Aux>,
        args: &[&[u8]],
    ) -> rusqlite::Result<(String, Self)> {
        if args.len() < 4 {
            return Err(Error::ModuleError("no arguments specified".to_owned()));
        }

        let mut opts = Options::default();
        let db_schema = str::from_utf8(args[1])
            .map_err(|err| Error::ModuleError(err.to_string()))?
            .to_string();

        let name = str::from_utf8(args[2])
            .map_err(|err| Error::ModuleError(err.to_string()))?
            .to_string();

        let args = &args[3..];
        for c_slice in args {
            let (param, value) = rusqlite::vtab::parameter(c_slice)?;
            match param {
                "table" => {
                    opts.table = Some(value);
                }
                "column" => {
                    opts.column = Some(value);
                }
                "type" => {
                    opts.ty = Some(match value {
                        "geometry" => GeometryType::Any,
                        "point" => GeometryType::Point,
                        "linestring" => GeometryType::LineString,
                        "multilinestring" => GeometryType::MultiLineString,
                        "multipoint" => GeometryType::MultiPoint,
                        "polygon" => GeometryType::Polygon,
                        "multipolygon" => GeometryType::MultiPolygon,
                        "geometrycollection" => GeometryType::Collection,
                        _ => {
                            return Err(Error::ModuleError(format!(
                                "unrecognized geometry type '{value}'"
                            )));
                        }
                    });
                }
                "srid" => {
                    let srid: u32 = value
                        .parse()
                        .map_err(|err: ParseIntError| Error::ModuleError(err.to_string()))?;

                    opts.srid = Some(srid);
                }
                "index" => {
                    // Accepted, but has no effect
                    match value {
                        "true" | "false" => {}
                        _ => {
                            return Err(Error::ModuleError(format!(
                                "invalid value '{value}' for parameter '{param}'"
                            )));
                        }
                    }
                }
                _ => {
                    return Err(Error::ModuleError(format!(
                        "unrecognized parameter '{param}'"
                    )));
                }
            }
        }

        let srid = opts
            .srid
            .ok_or_else(|| Error::ModuleError("Srid not set".to_string()))?;

        let ty = opts
            .ty
            .ok_or_else(|| Error::ModuleError("Type not set".to_string()))?;

        let table = opts
            .table
            .ok_or_else(|| Error::ModuleError("Table not set".to_string()))?
            .to_string();

        let column = opts
            .column
            .ok_or_else(|| Error::ModuleError("Column not set".to_string()))?
            .to_string();

        let mut tree = RStarTree::new(ty);

        let schema = ty.schema().to_string();

        let srid = SRID::from(srid);
        let handle = unsafe { db.handle() };
        let conn = unsafe { Connection::from_handle(handle)? };

        let mut stmt = conn.prepare(&format!(
            "SELECT rowid, \"{}\" FROM \"{}\".\"{}\"",
            quote(&column),
            quote(&db_schema),
            quote(&table)
        ))?;
        let mut rows = stmt.query([])?;

        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let geo: Option<Geob> = row.get(1)?;
            if let Some(geo) = geo {
                validate(&geo, ty, srid)?;
                items.push((id, geo));
            }
        }

        tree.reload_batch(items)?;

        Ok((
            schema,
            SpartialIndex {
                base: sqlite3_vtab::default(),
                db: handle,
                schema: db_schema,
                tree,
                name,
                srid,
                table,
                column,
                ty,
            },
        ))
    }

    fn best_index(&self, info: &mut rusqlite::vtab::IndexInfo) -> rusqlite::Result<()> {
        use IndexConstraintOp::*;

        let mut flags = QueryPlanFlags::empty();
        let mut args = [None; QueryPlanFlags::ARGS.len()];
        let mut has_geometry = false;
        let mut unusable = false;

        for (i, c) in info.constraints().enumerate() {
            let op = c.operator();

            // These are not bound to a column
            if matches!(
                op,
                SQLITE_INDEX_CONSTRAINT_LIMIT | SQLITE_INDEX_CONSTRAINT_OFFSET
            ) {
                continue;
            }

            if c.column() == DISTANCE_IDX {
                flags |= QueryPlanFlags::DISTANCE;
            }

            let flag = match (c.column(), op) {
                (DISTANCE_IDX, SQLITE_INDEX_CONSTRAINT_EQ) => QueryPlanFlags::DISTANCE_EQ,
                (DISTANCE_IDX, SQLITE_INDEX_CONSTRAINT_LT) => QueryPlanFlags::DISTANCE_LT,
                (DISTANCE_IDX, SQLITE_INDEX_CONSTRAINT_LE) => QueryPlanFlags::DISTANCE_LTE,
                (DISTANCE_IDX, SQLITE_INDEX_CONSTRAINT_GT) => QueryPlanFlags::DISTANCE_GT,
                (DISTANCE_IDX, SQLITE_INDEX_CONSTRAINT_GE) => QueryPlanFlags::DISTANCE_GTE,
                (GEO_IDX, SQLITE_INDEX_CONSTRAINT_EQ) => QueryPlanFlags::GEOMETRY_EQ,
                (GEO_IDX, SQLITE_INDEX_CONSTRAINT_MATCH) => QueryPlanFlags::GEOMETRY_MATCH,
                (ID_IDX | ROWID_IDX, SQLITE_INDEX_CONSTRAINT_EQ) => QueryPlanFlags::ID_EQ,
                // Left for SQLite to check
                _ => continue,
            };

            has_geometry |= flag == QueryPlanFlags::GEOMETRY_EQ;

            if !c.is_usable() {
                // SQLite is not able to check these
                unusable |=
                    flag == QueryPlanFlags::GEOMETRY_MATCH || flag == QueryPlanFlags::GEOMETRY_EQ;
                continue;
            }

            let slot = QueryPlanFlags::ARGS.iter().position(|m| *m == flag);
            let arg: &mut Option<usize> = &mut args[slot.expect("argument flag")];
            // Repeated constraints are left for SQLite to check
            if arg.is_none() {
                *arg = Some(i);
                flags |= flag;
            }
        }

        if flags.contains(QueryPlanFlags::DISTANCE) && !has_geometry {
            return Err(missing_geometry());
        }

        if unusable {
            return Err(Error::SqliteFailure(
                ffi::Error::new(ffi::SQLITE_CONSTRAINT),
                None,
            ));
        }

        for (n, (flag, i)) in flags.iter_args().zip(args.iter().flatten()).enumerate() {
            let mut usage = info.constraint_usage(*i);
            usage.set_argv_index(n as i32 + 1);
            usage.set_omit(
                flag == QueryPlanFlags::GEOMETRY_EQ || flag == QueryPlanFlags::GEOMETRY_MATCH,
            );
        }

        let num_rows = self.tree.len() as f64;
        let (cost, rows) = if flags.contains(QueryPlanFlags::ID_EQ) {
            (num_rows, 1.)
        } else if flags.contains(QueryPlanFlags::DISTANCE) {
            (num_rows / 2., num_rows / 4.)
        } else if flags.contains(QueryPlanFlags::GEOMETRY_EQ) {
            (num_rows / 10., 1.)
        } else if flags.contains(QueryPlanFlags::GEOMETRY_MATCH) {
            (num_rows / 4., num_rows / 4.)
        } else {
            (num_rows, num_rows)
        };

        info.set_idx_num(flags.bits());
        info.set_estimated_cost(cost + 1.);
        info.set_estimated_rows(rows as i64 + 1);

        Ok(())
    }

    fn open(&'vtab mut self) -> rusqlite::Result<Self::Cursor> {
        Ok(SpartialIndexCursor::new())
    }
}

impl<'vtab> CreateVTab<'vtab> for SpartialIndex {
    const KIND: VTabKind = VTabKind::Default;

    fn create(
        db: &mut VTabConnection,
        aux: Option<&Self::Aux>,
        args: &[&[u8]],
    ) -> Result<(String, Self)> {
        let (schema, index) = Self::connect(db, aux, args)?;
        index.execute(CREATE_TRIGGERS)?;
        Ok((schema, index))
    }

    fn destroy(&self) -> Result<()> {
        self.execute(DROP_TRIGGERS)
    }
}

impl SpartialIndex {
    fn execute(&self, template: &str) -> Result<()> {
        let sql = replace(
            template,
            &CreateIndex {
                schema: &self.schema,
                table: &self.table,
                column: &self.column,
                index_name: &self.name,
            },
        )
        .map_err(|err| Error::ModuleError(err.to_string()))?;

        // The connection outlives its virtual tables
        let conn = unsafe { Connection::from_handle(self.db)? };
        conn.execute_batch(&sql)
    }

    fn validate(&self, geo: &Geob) -> Result<()> {
        validate(geo, self.ty, self.srid)
    }
}

fn validate(geo: &Geob, ty: GeometryType, srid: SRID) -> Result<()> {
    if !ty.is_valid(geo.kind().into()) {
        return Err(Error::ModuleError(format!(
            "Geometry type {} is not allowed in the index",
            geo.kind()
        )));
    }
    if geo.srid() != srid {
        return Err(Error::ModuleError(format!(
            "Invalid SRID. Expected {}, got {}",
            srid,
            geo.srid()
        )));
    }
    Ok(())
}

fn missing_geometry() -> Error {
    Error::ModuleError("Needs a geometry for this query".to_string())
}

impl<'vtab> UpdateVTab<'vtab> for SpartialIndex {
    fn delete(&mut self, arg: rusqlite::types::ValueRef<'_>) -> Result<()> {
        self.tree.remove(arg.as_i64()?);

        Ok(())
    }

    fn insert(&mut self, args: &vtab::Inserts<'_>) -> Result<i64> {
        let id: i64 = args.get(2)?;
        let geo: Option<Geob> = args.get(3)?;

        if let Some(geo) = &geo {
            self.validate(geo)?;
        }

        // Also makes it harmless if more than one trigger inserts the same row
        self.tree.remove(id);
        if let Some(geo) = geo {
            self.tree.insert(id, geo)?;
        }

        Ok(id)
    }

    fn update(&mut self, args: &vtab::Updates<'_>) -> Result<()> {
        let old_id: i64 = args.get(0)?;
        let id: i64 = args.get(2)?;
        let geo: Option<Geob> = args.get(3)?;

        if let Some(geo) = &geo {
            self.validate(geo)?;
        }

        self.tree.remove(old_id);
        self.tree.remove(id);
        if let Some(geo) = geo {
            self.tree.insert(id, geo)?;
        }

        Ok(())
    }
}

struct CreateIndex<'a> {
    schema: &'a str,
    table: &'a str,
    column: &'a str,
    index_name: &'a str,
}

impl<'a> Lookup for CreateIndex<'a> {
    fn replace(&self, name: &str, output: &mut String) -> core::fmt::Result {
        match name {
            // Includes the index, as a column can have more than one
            "name" => {
                write!(
                    output,
                    "{}_{}_{}_index_geob_trigger",
                    quote(self.index_name),
                    quote(self.table),
                    quote(self.column)
                )?;
            }
            "schema" => output.push_str(&quote(self.schema)),
            "index" => output.push_str(&quote(self.index_name)),
            "table" => output.push_str(&quote(self.table)),
            "column" => output.push_str(&quote(self.column)),
            _ => return Err(core::fmt::Error),
        }

        Ok(())
    }
}
