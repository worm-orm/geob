use alloc::boxed::Box;
use udled::{AsBytes, AsChar, Buffer, Reader, bytes::Endian};

use crate::{
    wkt::common::{number, parse_list, ws, ws_opt},
    writer::{BinaryWriter, ToBytes},
};

pub fn parse_point<'input, B, W>(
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
    if input.is("EMPTY") {
        input.eat("EMPTY")?;
        // Like WKB, empty points are encoded as NaN
        f64::NAN
            .write(out, endian)
            .map_err(|err| input.error(err))?;
        f64::NAN
            .write(out, endian)
            .map_err(|err| input.error(err))?;
        return Ok(());
    }

    input.eat('(')?;
    ws_opt(input)?;
    parse_coord(input, out, endian)?;
    ws_opt(input)?;
    input.eat(')')
}

pub fn parse_coord<'input, B, W>(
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
    let x = number(input)?;
    ws(input)?;
    let y = number(input)?;

    x.write(out, endian).map_err(|err| input.error(err))?;
    y.write(out, endian).map_err(|err| input.error(err))?;

    Ok(())
}

pub fn parse_coords<'input, B, W>(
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
        parse_coord(input, out, endian)
    })
}

/// Accepts both `(1 2, 3 4)` and `((1 2), (3 4))`
pub fn parse_multi_point<'input, B, W>(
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
        if input.is('(') || input.is("EMPTY") {
            parse_point(input, out, endian)
        } else {
            parse_coord(input, out, endian)
        }
    })
}
