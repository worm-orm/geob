use alloc::{
    format,
    string::{String, ToString},
};
use core::fmt;
use proj::Proj;
use udled::{
    Input,
    bytes::{Endian, FromBytesExt},
};

use crate::{
    GeoType, Geob,
    util::{read_f64, read_u32, write_f64, write_u32},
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
    let endian = geo.endian();
    let output = geo.slice_mut();

    write_u32(&mut output[1..], to, endian);

    project_inner(proj, &mut output[5..], endian)?;

    Ok(())
}

fn project_inner(proj: &Proj, out: &mut [u8], endian: Endian) -> Result<usize, proj::ProjError> {
    let ty = Input::new(&*out).parse(GeoType::byteorder(endian)).unwrap();

    let len = match ty.value {
        GeoType::Point => project_coords(proj, &mut out[1..], endian)?,
        GeoType::LineString => project_line_string(proj, &mut out[1..], endian)?,
        GeoType::Polygon => project_polygon(proj, &mut out[1..], endian)?,
        GeoType::MultiPoint => project_line_string(proj, &mut out[1..], endian)?,
        GeoType::MultiLineString => project_polygon(proj, &mut out[1..], endian)?,
        GeoType::MultiPolygon => project_multipolygon(proj, &mut out[1..], endian)?,
        GeoType::Collection => project_collection(proj, &mut out[1..], endian)?,
    };

    Ok(1 + len)
}

fn project_coords(proj: &Proj, buf: &mut [u8], endian: Endian) -> Result<usize, proj::ProjError> {
    let x = read_f64(&*buf, endian);
    let y = read_f64(&buf[8..], endian);

    // Empty point
    if x.is_nan() && y.is_nan() {
        return Ok(16);
    }

    let coords = proj.convert(ProjCoord(x, y))?;

    write_f64(buf, coords.0, endian);
    write_f64(&mut buf[8..], coords.1, endian);

    Ok(16)
}

fn project_line_string(
    proj: &Proj,
    buf: &mut [u8],
    endian: Endian,
) -> Result<usize, proj::ProjError> {
    let num = read_u32(buf, endian) as usize;
    let offset = 4;

    for i in 0..num {
        let offset = offset + (i * 16);
        project_coords(proj, &mut buf[offset..(offset + 16)], endian)?;
    }

    Ok(offset + num * 16)
}

fn project_polygon(proj: &Proj, buf: &mut [u8], endian: Endian) -> Result<usize, proj::ProjError> {
    let num = read_u32(buf, endian) as usize;
    let offset = 4;

    let mut size = offset;

    for _ in 0..num {
        size += project_line_string(proj, &mut buf[size..], endian)?;
    }

    Ok(size)
}

fn project_multipolygon(
    proj: &Proj,
    buf: &mut [u8],
    endian: Endian,
) -> Result<usize, proj::ProjError> {
    let num = read_u32(buf, endian) as usize;
    let offset = 4;

    let mut size = offset;

    for _ in 0..num {
        size += project_polygon(proj, &mut buf[size..], endian)?;
    }

    Ok(size)
}

fn project_collection(
    proj: &Proj,
    buf: &mut [u8],
    endian: Endian,
) -> Result<usize, proj::ProjError> {
    let num = read_u32(buf, endian) as usize;
    let offset = 4;

    let mut size = offset;

    for _ in 0..num {
        size += project_inner(proj, &mut buf[size..], endian)?;
    }

    Ok(size)
}
