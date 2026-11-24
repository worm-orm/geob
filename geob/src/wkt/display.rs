use core::fmt;

use udled::{
    Input,
    bytes::{Endian, FromBytesExt},
};

type FmtResult = Result<usize, fmt::Error>;

use crate::{
    GeoType,
    types::GeobRef,
    util::{read_f64, read_u32},
};

pub fn display_geometry(geo: GeobRef<'_>, f: &mut fmt::Formatter) -> fmt::Result {
    let output = geo.bytes;

    let endian = match output[0] {
        0 => Endian::Big,
        1 => Endian::Lt,
        _ => return Err(fmt::Error),
    };

    let srid = read_u32(&output[1..], endian);

    write!(f, "SRID={srid};")?;

    display_inner(&output[5..], endian, f)?;

    Ok(())
}

fn display_inner(out: &[u8], endian: Endian, f: &mut fmt::Formatter) -> FmtResult {
    let ty = Input::new(&*out).parse(GeoType::byteorder(endian)).unwrap();

    let (ty, out) = (ty.value, &out[1..]);

    // Like WKB, empty points are encoded as NaN
    let empty = match ty {
        GeoType::Point => read_f64(out, endian).is_nan() && read_f64(&out[8..], endian).is_nan(),
        _ => read_u32(out, endian) == 0,
    };

    if empty {
        write!(f, "{ty} EMPTY")?;
        return Ok(1 + if ty == GeoType::Point { 16 } else { 4 });
    }

    write!(f, "{ty}(")?;
    let len = match ty {
        GeoType::Point => display_coords(out, endian, f)?,
        GeoType::LineString | GeoType::MultiPoint => display_line_string(out, endian, f)?,
        GeoType::Polygon | GeoType::MultiLineString => display_polygon(out, endian, f)?,
        GeoType::MultiPolygon => display_multipolygon(out, endian, f)?,
        GeoType::Collection => display_collection(out, endian, f)?,
    };
    write!(f, ")")?;

    Ok(1 + len)
}

fn display_coords(buf: &[u8], endian: Endian, f: &mut fmt::Formatter) -> FmtResult {
    let x = read_f64(&*buf, endian);
    let y = read_f64(&buf[8..], endian);

    write!(f, "{} {}", x, y)?;

    Ok(16)
}

pub fn display_line_string(buf: &[u8], endian: Endian, f: &mut fmt::Formatter) -> FmtResult {
    let num = read_u32(buf, endian) as usize;
    let offset = 4;

    for i in 0..num {
        if i > 0 {
            write!(f, ", ")?;
        }
        let offset = offset + (i * 16);
        display_coords(&buf[offset..(offset + 16)], endian, f)?;
    }

    Ok(offset + num * 16)
}

fn display_polygon(buf: &[u8], endian: Endian, f: &mut fmt::Formatter) -> FmtResult {
    let num = read_u32(buf, endian) as usize;
    let offset = 4;

    let mut size = offset;

    for i in 0..num {
        if i > 0 {
            write!(f, ", ")?;
        }
        write!(f, "(")?;
        size += display_line_string(&buf[size..], endian, f)?;
        write!(f, ")")?;
    }

    Ok(size)
}

fn display_multipolygon(buf: &[u8], endian: Endian, f: &mut fmt::Formatter) -> FmtResult {
    let num = read_u32(buf, endian) as usize;
    let offset = 4;

    let mut size = offset;

    for i in 0..num {
        if i > 0 {
            write!(f, ", ")?;
        }
        write!(f, "(")?;
        size += display_polygon(&buf[size..], endian, f)?;
        write!(f, ")")?;
    }

    Ok(size)
}

fn display_collection(buf: &[u8], endian: Endian, f: &mut fmt::Formatter) -> FmtResult {
    let num = read_u32(buf, endian) as usize;
    let offset = 4;

    let mut size = offset;

    for i in 0..num {
        if i > 0 {
            write!(f, ", ")?;
        }
        size += display_inner(&buf[size..], endian, f)?;
    }

    Ok(size)
}
