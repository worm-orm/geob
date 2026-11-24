use alloc::boxed::Box;
use udled::{AsBytes, AsChar, Buffer, Reader, bytes::Endian};

use crate::{
    GeoType,
    types::layout::MAX_DEPTH,
    wkt::{
        common::{parse_list, ws_opt},
        point::{parse_coords, parse_multi_point, parse_point},
        polygon::{parse_multi_polygon, parse_rings},
    },
    writer::{BinaryWriter, ToBytes},
};

pub fn parse_geometry<'input, B, W>(
    reader: &mut Reader<'_, 'input, B>,
    output: &mut W,
    endian: Endian,
) -> udled::Result<()>
where
    W: BinaryWriter,
    W::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
{
    parse_geometry_inner(reader, output, endian, 0)
}

fn parse_geometry_inner<'input, B, W>(
    reader: &mut Reader<'_, 'input, B>,
    output: &mut W,
    endian: Endian,
    depth: usize,
) -> udled::Result<()>
where
    W: BinaryWriter,
    W::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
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

    ty.write(output, endian).map_err(|err| reader.error(err))?;

    match ty {
        GeoType::Point => parse_point(reader, output, endian),
        GeoType::LineString => parse_coords(reader, output, endian),
        GeoType::MultiPoint => parse_multi_point(reader, output, endian),
        GeoType::Polygon | GeoType::MultiLineString => parse_rings(reader, output, endian),
        GeoType::MultiPolygon => parse_multi_polygon(reader, output, endian),
        GeoType::Collection => {
            if depth >= MAX_DEPTH {
                return Err(reader.error("Collections nested too deep"));
            }
            parse_list(reader, output, endian, |reader, output| {
                parse_geometry_inner(reader, output, endian, depth + 1)
            })
        }
    }
}
