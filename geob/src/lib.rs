#![no_std]

extern crate alloc;

// mod binary;
mod geob;
mod methods;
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
    // binary::GeoType,
    geob::Geob,
    rect::Rect,
    srid::{EPSG, SRID},
    types::{GeoType, GeobRef},
};
