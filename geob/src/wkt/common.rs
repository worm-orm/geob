use alloc::{boxed::Box, string::String};
use byteorder::{BigEndian, LittleEndian};
use udled::{
    AsBytes, AsChar, Buffer, IntoTokenizer, Reader, TokenizerExt, bytes::Endian,
    tokenizers::AsciiWhiteSpace,
};

use crate::writer::{BinaryWriter, ToBytes};

pub fn ws<'input, B>(reader: &mut Reader<'_, 'input, B>) -> udled::Result<()>
where
    B: Buffer<'input>,
    B::Item: AsChar,
{
    reader.eat(AsciiWhiteSpace.many())?;
    Ok(())
}

pub fn ws_opt<'input, B>(reader: &mut Reader<'_, 'input, B>) -> udled::Result<()>
where
    B: Buffer<'input>,
    B::Item: AsChar,
{
    reader.eat(ws.into_tokenizer().optional())
}

fn take_while<'input, B>(
    reader: &mut Reader<'_, 'input, B>,
    f: fn(char) -> bool,
) -> udled::Result<String>
where
    B: Buffer<'input>,
    B::Item: AsChar,
{
    let mut output = String::new();
    while let Some(ch) = reader.peek_ch().and_then(|m| m.as_char()) {
        if !f(ch) {
            break;
        }
        reader.read()?;
        output.push(ch);
    }
    Ok(output)
}

/// Parse a number, with optional fraction and exponent
pub fn number<'input, B>(reader: &mut Reader<'_, 'input, B>) -> udled::Result<f64>
where
    B: Buffer<'input>,
    B::Item: AsChar,
{
    let text = take_while(reader, |ch| {
        ch.is_ascii_digit() || matches!(ch, '+' | '-' | '.' | 'e' | 'E')
    })?;
    text.parse().map_err(|_| reader.error("Expected number"))
}

pub fn srid<'input, B>(reader: &mut Reader<'_, 'input, B>) -> udled::Result<u32>
where
    B: Buffer<'input>,
    B::Item: AsChar,
{
    let text = take_while(reader, |ch| ch.is_ascii_digit())?;
    text.parse().map_err(|_| reader.error("Expected SRID"))
}

/// Parse `EMPTY` or a parenthesized, comma separated list, prefixing the output with its length
pub fn parse_list<'input, B, W, F>(
    input: &mut Reader<'_, 'input, B>,
    out: &mut W,
    endian: Endian,
    mut item: F,
) -> udled::Result<()>
where
    W: BinaryWriter,
    W::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
    B: Buffer<'input>,
    B::Item: AsChar,
    B::Source: AsBytes<'input>,
    F: FnMut(&mut Reader<'_, 'input, B>, &mut W) -> udled::Result<()>,
{
    ws_opt(input)?;

    let pos = out.position();
    let mut count = 0u32;
    count.write(out, endian).map_err(|err| input.error(err))?;

    if input.is("EMPTY") {
        return input.eat("EMPTY");
    }

    input.eat('(')?;
    ws_opt(input)?;

    while !input.is(')') {
        if count > 0 {
            input.eat(',')?;
            ws_opt(input)?;
        }
        item(input, out)?;
        ws_opt(input)?;
        count += 1;
    }
    input.eat(')')?;

    match endian {
        Endian::Big => out.write_u32_at::<BigEndian>(pos, count),
        Endian::Lt => out.write_u32_at::<LittleEndian>(pos, count),
    }
    .map_err(|err| input.error(err))
}
