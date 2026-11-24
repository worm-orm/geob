use alloc::{
    format,
    string::{String, ToString},
};
use core::fmt;
use proj::Proj;
use udled::bytes::Endian;

use crate::{
    GeoType, Geob,
    types::{Dims, header::Header},
    util::{read_f64, read_u32, write_f64},
};

impl Geob {
    /// Reproject in place.
    ///
    /// # Panics
    /// If the projection fails. See [`Geob::try_project`].
    pub fn project(&mut self, to: u32) {
        self.try_project(to).expect("projection failed");
    }

    /// See [`Geob::project`]
    pub fn project_into(&self, to: u32) -> Geob {
        let mut this = self.clone();

        this.project(to);

        this
    }

    /// Reproject in place. On error the geometry is left unchanged.
    pub fn try_project(&mut self, to: u32) -> Result<(), ProjectError> {
        let proj = Proj::new_known_crs(
            &format!("EPSG:{}", self.srid()),
            &format!("EPSG:{}", to),
            None,
        )
        .map_err(|err| ProjectError(err.to_string()))?;

        let mut this = self.clone();
        project(&proj, &mut this, to).map_err(|err| ProjectError(err.to_string()))?;
        *self = this;

        Ok(())
    }

    pub fn try_project_into(&self, to: u32) -> Result<Geob, ProjectError> {
        let mut this = self.clone();

        this.try_project(to)?;

        Ok(this)
    }
}

#[derive(Debug, Clone)]
pub struct ProjectError(String);

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for ProjectError {}

struct ProjCoord(f64, f64);

impl proj::Coord<f64> for ProjCoord {
    fn x(&self) -> f64 {
        self.0
    }

    fn y(&self) -> f64 {
        self.1
    }

    fn from_xy(x: f64, y: f64) -> Self {
        Self(x, y)
    }
}

fn project(proj: &Proj, geo: &mut Geob, to: u32) -> Result<(), proj::ProjError> {
    project_geometry(proj, geo.slice_mut())?;
    geo.set_srid(to.into());

    Ok(())
}

fn project_geometry(proj: &Proj, buf: &mut [u8]) -> Result<usize, proj::ProjError> {
    let header = Header::parse(buf).unwrap();
    let Header {
        endian, ty, dims, ..
    } = header;
    let buf = &mut buf[header.len()..];

    let len = match ty {
        GeoType::Point => project_coord(proj, buf, endian, dims)?,
        GeoType::LineString => project_list(buf, endian, |m| project_coord(proj, m, endian, dims))?,
        GeoType::Polygon => project_list(buf, endian, |m| {
            project_list(m, endian, |m| project_coord(proj, m, endian, dims))
        })?,
        GeoType::MultiPoint
        | GeoType::MultiLineString
        | GeoType::MultiPolygon
        | GeoType::Collection => project_list(buf, endian, |m| project_geometry(proj, m))?,
    };

    Ok(header.len() + len)
}

fn project_list(
    buf: &mut [u8],
    endian: Endian,
    item: impl Fn(&mut [u8]) -> Result<usize, proj::ProjError>,
) -> Result<usize, proj::ProjError> {
    let mut size = 4;

    for _ in 0..read_u32(buf, endian) {
        size += item(&mut buf[size..])?;
    }

    Ok(size)
}

/// Z and M are left as they are
fn project_coord(
    proj: &Proj,
    buf: &mut [u8],
    endian: Endian,
    dims: Dims,
) -> Result<usize, proj::ProjError> {
    let x = read_f64(buf, endian);
    let y = read_f64(&buf[8..], endian);

    // Empty point
    if !(x.is_nan() && y.is_nan()) {
        let coords = proj.convert(ProjCoord(x, y))?;

        write_f64(buf, coords.0, endian);
        write_f64(&mut buf[8..], coords.1, endian);
    }

    Ok(dims.size())
}
