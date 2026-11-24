use std::{marker::PhantomData, vec};

use geob::Geob;
use rusqlite::{
    ffi,
    types::{Null, Value},
    vtab::{Filters, VTabCursor},
};

use crate::index::{
    tree::{Filter, Row},
    types::{DISTANCE_IDX, GEO_IDX, ID_IDX, QueryPlanFlags},
};

use super::SpartialIndex;

#[repr(C)]
pub struct SpartialIndexCursor<'vtab> {
    base: ffi::sqlite3_vtab_cursor,
    phantom: PhantomData<&'vtab SpartialIndex>,
    rows: vec::IntoIter<Row>,
    next: Option<Row>,
}

impl<'vtab> SpartialIndexCursor<'vtab> {
    pub fn new() -> SpartialIndexCursor<'vtab> {
        SpartialIndexCursor {
            base: ffi::sqlite3_vtab_cursor::default(),
            phantom: PhantomData,
            rows: Vec::new().into_iter(),
            next: None,
        }
    }

    /// Accessor to the associated virtual table.
    fn vtab(&self) -> &SpartialIndex {
        unsafe { &*(self.base.pVtab as *const SpartialIndex) }
    }

    fn select(&self, flags: QueryPlanFlags, args: &Filters<'_>) -> rusqlite::Result<Vec<Row>> {
        let mut geometry = None;
        let mut pattern = None;
        let mut id = None;
        let (mut min, mut max) = (f64::NEG_INFINITY, f64::INFINITY);

        // Same order as the arguments were assigned in best_index
        for (i, flag) in flags.iter_args().enumerate() {
            match flag {
                QueryPlanFlags::GEOMETRY_EQ | QueryPlanFlags::GEOMETRY_MATCH => {
                    // Nothing equals or matches NULL
                    let Some(geo) = args.get::<Option<Geob>>(i)? else {
                        return Ok(Vec::new());
                    };
                    if flag == QueryPlanFlags::GEOMETRY_EQ {
                        geometry = Some(geo);
                    } else {
                        pattern = Some(geo);
                    }
                }
                // The remaining are also checked by SQLite, so
                // values of other types can be ignored.
                QueryPlanFlags::ID_EQ => {
                    if let Value::Integer(value) = args.get(i)? {
                        id = Some(value);
                    }
                }
                _ => {
                    let value = match args.get(i)? {
                        Value::Integer(value) => value as f64,
                        Value::Real(value) => value,
                        _ => continue,
                    };
                    if flag.intersects(QueryPlanFlags::DISTANCE_MIN) {
                        min = min.max(value);
                    }
                    if flag.intersects(QueryPlanFlags::DISTANCE_MAX) {
                        max = max.min(value);
                    }
                }
            }
        }

        let filter = if flags.contains(QueryPlanFlags::DISTANCE) {
            let from = geometry.ok_or_else(super::missing_geometry)?;
            Filter::Distance { from, min, max }
        } else if let Some(geo) = geometry {
            Filter::Equal(geo)
        } else if let Some(geo) = &pattern {
            Filter::Match(geo.clone())
        } else {
            Filter::All
        };

        let vtab = self.vtab();
        let mut rows = vtab.tree.select(vtab.srid, filter, id)?;

        // MATCH in combination with one of the others
        if let Some(pattern) = pattern {
            let rect = pattern.geometry().bbox();
            rows.retain(|m| rect.contains(&m.geometry.geometry().bbox()));
        }

        Ok(rows)
    }
}

unsafe impl<'vtab> VTabCursor for SpartialIndexCursor<'vtab> {
    fn filter(
        &mut self,
        idx_num: std::ffi::c_int,
        _idx_str: Option<&str>,
        args: &Filters<'_>,
    ) -> rusqlite::Result<()> {
        let flags = QueryPlanFlags::from_bits_truncate(idx_num);

        self.next = None;
        self.rows = self.select(flags, args)?.into_iter();
        self.next = self.rows.next();
        Ok(())
    }

    fn next(&mut self) -> rusqlite::Result<()> {
        self.next = self.rows.next();
        Ok(())
    }

    fn eof(&self) -> bool {
        self.next.is_none()
    }

    fn column(
        &self,
        ctx: &mut rusqlite::vtab::Context,
        i: std::ffi::c_int,
    ) -> rusqlite::Result<()> {
        let Some(row) = &self.next else {
            return Ok(());
        };

        match i {
            ID_IDX => ctx.set_result(&row.id),
            GEO_IDX => ctx.set_result(&row.geometry),
            DISTANCE_IDX => ctx.set_result(&row.distance),
            _ => ctx.set_result(&Null),
        }
    }

    fn rowid(&self) -> rusqlite::Result<i64> {
        Ok(self.next.as_ref().map(|m| m.id).unwrap_or_default())
    }
}
