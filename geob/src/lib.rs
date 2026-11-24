#![no_std]

extern crate alloc;
// Used by the macros of postgres-types
#[cfg(feature = "postgres")]
extern crate std;

mod geob;
mod methods;
#[cfg(feature = "postgres")]
mod postgres;
mod rect;
#[cfg(feature = "sqlite")]
mod sqlite;
pub mod srid;
pub mod types;
mod util;
pub mod wkt;
mod writer;

#[cfg(feature = "rstar")]
pub mod rstar;

#[cfg(feature = "geo-traits")]
mod geotypes;
#[cfg(feature = "proj")]
mod projection;

#[cfg(feature = "proj")]
pub use self::projection::ProjectError;

pub use self::{
    geob::Geob,
    rect::Rect,
    srid::{EPSG, SRID},
    types::{Dims, GeoType, GeobRef},
};
