use core::fmt;

use crate::{
    Dims, SRID,
    types::{CoordRef, CoordSeqRef, GeobRef, GeometryRef, MultiCoordSeqRef},
};

/// Display as EWKT
pub fn display_geometry(geo: GeobRef<'_>, f: &mut fmt::Formatter) -> fmt::Result {
    let srid = geo.srid();

    if srid != SRID::UNKNOWN {
        write!(f, "SRID={srid};")?;
    }

    geometry(&geo.geometry(), f)
}

fn geometry(geo: &GeometryRef<'_>, f: &mut fmt::Formatter) -> fmt::Result {
    write!(f, "{}", geo.ty())?;

    let empty = geo.is_empty();

    match geo.dims() {
        Dims::Xym => f.write_str("M")?,
        // Otherwise told by the number of ordinates
        Dims::Xyz if empty => f.write_str(" Z")?,
        Dims::Xyzm if empty => f.write_str(" ZM")?,
        _ => {}
    }

    match geo {
        GeometryRef::Point(m) if empty => {
            let _ = m;
            f.write_str(" EMPTY")
        }
        GeometryRef::Point(m) => {
            f.write_str("(")?;
            coord(m.coord(), f)?;
            f.write_str(")")
        }
        GeometryRef::LineString(m) => prefixed(m.len(), m.iter(), f, coord),
        GeometryRef::MultiPoint(m) => prefixed(m.len(), m.iter(), f, |m, f| {
            if m.is_empty() {
                f.write_str("EMPTY")
            } else {
                coord(m.coord(), f)
            }
        }),
        GeometryRef::Polygon(m) => prefixed(m.len(), m.iter(), f, coords),
        GeometryRef::MultiLineString(m) => prefixed(m.len(), m.iter(), f, |m, f| coords(m.0, f)),
        GeometryRef::MultiPolygon(m) => prefixed(m.len(), m.iter(), f, |m, f| rings(m.0, f)),
        GeometryRef::Collection(m) => prefixed(m.len(), m.iter(), f, |m, f| geometry(&m, f)),
    }
}

/// A list following the name of the type
fn prefixed<T>(
    len: usize,
    items: impl Iterator<Item = T>,
    f: &mut fmt::Formatter,
    item: impl Fn(T, &mut fmt::Formatter) -> fmt::Result,
) -> fmt::Result {
    if len == 0 {
        f.write_str(" ")?;
    }
    list(len, items, f, item)
}

fn list<T>(
    len: usize,
    items: impl Iterator<Item = T>,
    f: &mut fmt::Formatter,
    item: impl Fn(T, &mut fmt::Formatter) -> fmt::Result,
) -> fmt::Result {
    if len == 0 {
        return f.write_str("EMPTY");
    }

    f.write_str("(")?;
    for (i, m) in items.enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        item(m, f)?;
    }
    f.write_str(")")
}

fn rings(m: MultiCoordSeqRef<'_>, f: &mut fmt::Formatter) -> fmt::Result {
    list(m.len(), m.iter(), f, coords)
}

fn coords(m: CoordSeqRef<'_>, f: &mut fmt::Formatter) -> fmt::Result {
    list(m.len(), m.iter(), f, coord)
}

fn coord(m: CoordRef<'_>, f: &mut fmt::Formatter) -> fmt::Result {
    for (i, value) in m.ordinates().enumerate() {
        if i > 0 {
            f.write_str(" ")?;
        }
        write!(f, "{value}")?;
    }
    Ok(())
}
