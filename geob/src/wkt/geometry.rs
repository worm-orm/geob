use udled::{AsBytes, AsChar, Buffer, Reader};

use crate::{
    GeoType,
    types::{header::Dims, layout::MAX_DEPTH},
    wkt::{
        common::{number, parse_list, ws_opt},
        output::Output,
    },
};

pub fn parse_geometry<'input, B>(
    reader: &mut Reader<'_, 'input, B>,
    output: &mut Output,
    depth: usize,
) -> udled::Result<()>
where
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
{
    let (name, ty) = [
        ("POINT", GeoType::Point),
        ("LINESTRING", GeoType::LineString),
        ("POLYGON", GeoType::Polygon),
        ("MULTIPOINT", GeoType::MultiPoint),
        ("MULTILINESTRING", GeoType::MultiLineString),
        ("MULTIPOLYGON", GeoType::MultiPolygon),
        ("GEOMETRYCOLLECTION", GeoType::Collection),
    ]
    .into_iter()
    .find(|(name, _)| reader.is(*name))
    .ok_or_else(|| reader.error("Geometry"))?;

    reader.eat(name)?;
    ws_opt(reader)?;

    let tag = [("ZM", Dims::Xyzm), ("Z", Dims::Xyz), ("M", Dims::Xym)]
        .into_iter()
        .find(|(tag, _)| reader.is(*tag));

    if let Some((tag, dims)) = tag {
        reader.eat(tag)?;
        ws_opt(reader)?;
        if !output.set_dims(dims) {
            return Err(reader.error("Mixed dimensions"));
        }
    }

    output.header(ty);

    match ty {
        GeoType::Point => parse_point(reader, output),
        GeoType::LineString => parse_coords(reader, output),
        GeoType::Polygon => parse_rings(reader, output),
        GeoType::MultiPoint => parse_list(reader, output, |reader, output| {
            output.header(GeoType::Point);
            // Both `(1 2, 3 4)` and `((1 2), (3 4))`
            if reader.is('(') || reader.is("EMPTY") {
                parse_point(reader, output)
            } else {
                parse_coord(reader, output)
            }
        }),
        GeoType::MultiLineString => parse_list(reader, output, |reader, output| {
            output.header(GeoType::LineString);
            parse_coords(reader, output)
        }),
        GeoType::MultiPolygon => parse_list(reader, output, |reader, output| {
            output.header(GeoType::Polygon);
            parse_rings(reader, output)
        }),
        GeoType::Collection => {
            if depth >= MAX_DEPTH {
                return Err(reader.error("Collections nested too deep"));
            }
            parse_list(reader, output, |reader, output| {
                parse_geometry(reader, output, depth + 1)
            })
        }
    }
}

fn parse_point<'input, B>(
    reader: &mut Reader<'_, 'input, B>,
    output: &mut Output,
) -> udled::Result<()>
where
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
{
    if reader.is("EMPTY") {
        reader.eat("EMPTY")?;
        output.empty_point();
        return Ok(());
    }

    reader.eat('(')?;
    ws_opt(reader)?;
    parse_coord(reader, output)?;
    ws_opt(reader)?;
    reader.eat(')')
}

fn parse_coord<'input, B>(
    reader: &mut Reader<'_, 'input, B>,
    output: &mut Output,
) -> udled::Result<()>
where
    B: Buffer<'input>,
    B::Item: AsChar,
{
    let mut ordinates = [0.; 4];
    let mut len = 0;

    loop {
        if len == ordinates.len() {
            return Err(reader.error("Too many ordinates"));
        }
        ordinates[len] = number(reader)?;
        len += 1;

        ws_opt(reader)?;
        if reader.is(',') || reader.is(')') {
            break;
        }
    }

    if !output.coord(&ordinates[..len]) {
        return Err(reader.error("Invalid number of ordinates"));
    }

    Ok(())
}

fn parse_coords<'input, B>(
    reader: &mut Reader<'_, 'input, B>,
    output: &mut Output,
) -> udled::Result<()>
where
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
{
    parse_list(reader, output, parse_coord)
}

fn parse_rings<'input, B>(
    reader: &mut Reader<'_, 'input, B>,
    output: &mut Output,
) -> udled::Result<()>
where
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
{
    parse_list(reader, output, parse_coords)
}
