//! Conversion to and from PostgreSQL, for use with `postgres` and `tokio-postgres`.
//!
//! Supports the PostGIS types `geometry` and `geography`, which are sent as
//! EWKB, and `bytea` for databases without PostGIS.

use alloc::boxed::Box;
use bytes::BytesMut;
use core::error::Error;
use postgres_types::{FromSql, IsNull, ToSql, Type, to_sql_checked};

use crate::{Geob, types::GeobRef};

type BoxError = Box<dyn Error + Sync + Send>;

// The types of PostGIS belong to an extension, so their OIDs are not fixed
fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA || matches!(ty.name(), "geometry" | "geography")
}

impl<'a> FromSql<'a> for GeobRef<'a> {
    fn from_sql(_ty: &Type, raw: &'a [u8]) -> Result<Self, BoxError> {
        Ok(GeobRef::from_bytes(raw)?)
    }

    fn accepts(ty: &Type) -> bool {
        accepts(ty)
    }
}

impl<'a> FromSql<'a> for Geob {
    fn from_sql(_ty: &Type, raw: &'a [u8]) -> Result<Self, BoxError> {
        Ok(Geob::from_bytes(raw)?)
    }

    fn accepts(ty: &Type) -> bool {
        accepts(ty)
    }
}

impl ToSql for GeobRef<'_> {
    fn to_sql(&self, _ty: &Type, out: &mut BytesMut) -> Result<IsNull, BoxError> {
        out.extend_from_slice(self.bytes);
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        accepts(ty)
    }

    to_sql_checked!();
}

impl ToSql for Geob {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, BoxError> {
        self.as_ref().to_sql(ty, out)
    }

    fn accepts(ty: &Type) -> bool {
        accepts(ty)
    }

    to_sql_checked!();
}
