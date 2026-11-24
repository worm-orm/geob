use alloc::vec::Vec;
use udled::{AsBytes, AsChar, Buffer, EOF, Input, Tokenizer, bytes::Endian};

use crate::{
    Geob, SRID,
    wkt::{common::ws_opt, geometry::parse_geometry, output::Output},
};

mod common;
mod display;
mod geometry;
mod output;

pub use self::display::display_geometry;

/// Parse WKT or EWKT
pub fn parse(input: &str, endian: Endian) -> udled::Result<Geob> {
    Input::new(input.as_bytes())
        .parse(Parser(endian))
        .map(Geob::new)
}

struct Parser(Endian);

impl<'input, B> Tokenizer<'input, B> for Parser
where
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
{
    type Token = Vec<u8>;

    fn to_token(
        &self,
        reader: &mut udled::Reader<'_, 'input, B>,
    ) -> Result<Self::Token, udled::Error> {
        ws_opt(reader)?;

        let mut srid = SRID::UNKNOWN;
        if reader.is("SRID") {
            reader.eat(("SRID", "="))?;
            srid = common::srid(reader)?.into();
            reader.eat(";")?;
            ws_opt(reader)?;
        }

        let mut output = Output::new(self.0, srid);

        parse_geometry(reader, &mut output, 0)?;

        ws_opt(reader)?;
        if !reader.is(EOF) {
            return Err(reader.error("Expected end of input"));
        }

        Ok(output.finish())
    }
}
