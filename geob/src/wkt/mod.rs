use alloc::vec::Vec;
use udled::{AsBytes, AsChar, Buffer, EOF, Input, Tokenizer, bytes::Endian};

use crate::{
    Geob,
    wkt::{common::ws_opt, geometry::parse_geometry},
    writer::ToBytes,
};

mod common;
mod display;
mod geometry;
mod point;
mod polygon;

pub use self::display::display_geometry;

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
        let mut output = Vec::<u8>::default();

        let endian = self.0;

        match endian {
            Endian::Big => {
                output.push(0);
            }
            Endian::Lt => {
                output.push(1);
            }
        }

        reader.eat(("SRID", "="))?;
        let srid = common::srid(reader)?;
        reader.eat(";")?;
        ws_opt(reader)?;

        srid.write(&mut output, endian)
            .map_err(|err| reader.error(err))?;

        parse_geometry(reader, &mut output, endian)?;

        ws_opt(reader)?;
        if !reader.is(EOF) {
            return Err(reader.error("Expected end of input"));
        }

        Ok(output)
    }
}
