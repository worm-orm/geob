use alloc::boxed::Box;
use udled::{AsBytes, AsChar, Buffer, Reader, bytes::Endian};

use crate::{
    wkt::{common::parse_list, point::parse_coords},
    writer::BinaryWriter,
};

/// The rings of a polygon, or the lines of a multi line string
pub fn parse_rings<'input, B, W>(
    input: &mut Reader<'_, 'input, B>,
    out: &mut W,
    endian: Endian,
) -> udled::Result<()>
where
    W: BinaryWriter,
    W::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
{
    parse_list(input, out, endian, |input, out| {
        parse_coords(input, out, endian)
    })
}

pub fn parse_multi_polygon<'input, B, W>(
    input: &mut Reader<'_, 'input, B>,
    out: &mut W,
    endian: Endian,
) -> udled::Result<()>
where
    W: BinaryWriter,
    W::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
{
    parse_list(input, out, endian, |input, out| {
        parse_rings(input, out, endian)
    })
}
