// | condition                 | control bits | payload |
// |---------------------------|--------------|---------|
// | dod == 0                  |  0           | none    |
// | fits in signed 7 bits     |  10          | 7 bits  |
// | fits in signed 9 bits     |  110         | 9 bits  |
// | fits in signed 12 bits    |  1110        | 12 bits |
// | other.                    |  1111        | 64 bits |
// В оригинальной статье https://vldb.org/pvldb/vol8/p1816-teller.pdf
// Используют 32 бита в последнем бакете, ради чего я не очень сильно понял
// Как будто легче использовать 64 бита, чтобы гарантировать что любой timestamp влезет
// Учитывая что данный случай прокает либо при ресете временного ряда
// Либо при изменение на 2^31 для delta-of-delta (Что около 25 дней)

use crate::gorilla::bitio::{BitError, BitReader, BitWriter};

// -64..= 63
// -256..= 255
// -2048..= 2047
// -2^63..= 2^63 - 1
// -(2^(nbits - 1))..=2^(nbits - 1) - 1
fn fits_signed(v: i64, nbits: u32) -> bool {
    let min: i64 = -(1 << (nbits - 1));
    let max: i64 = (1 << (nbits - 1)) - 1;
    v >= min && v <= max
}

fn write_signed(writer: &mut BitWriter, v: i64, nbits: u32) {
    let mask: u64 = u64::MAX >> (64 - nbits);
    writer.put_bits((v as u64) & mask, nbits);
}

fn read_signed(reader: &mut BitReader, nbits: u32) -> Result<i64, BitError> {
    let raw = reader.read_bits(nbits)?;
    let shift = 64 - nbits;
    Ok(((raw << shift) as i64) >> shift)
}

pub fn encode_dod(writer: &mut BitWriter, dod: i64) {
    if dod == 0 {
        writer.put_bit(false);
    } else if fits_signed(dod, 7) {
        writer.put_bits(0b10, 2);
        write_signed(writer, dod, 7);
    } else if fits_signed(dod, 9) {
        writer.put_bits(0b110, 3);
        write_signed(writer, dod, 9);
    } else if fits_signed(dod, 12) {
        writer.put_bits(0b1110, 4);
        write_signed(writer, dod, 12);
    } else {
        writer.put_bits(0b1111, 4);
        write_signed(writer, dod, 64);
    }
}

pub fn decode_dod(reader: &mut BitReader) -> Result<i64, BitError> {
    if !reader.read_bit()? {
        return Ok(0);
    }
    if !reader.read_bit()? {
        return read_signed(reader, 7);
    }
    if !reader.read_bit()? {
        return read_signed(reader, 9);
    }
    if !reader.read_bit()? {
        return read_signed(reader, 12);
    }
    read_signed(reader, 64)
}

pub fn encode_timestamp(
    writer: &mut BitWriter,
    timestamp: u64,
    prev_timestamp: u64,
    prev_delta: i64,
) -> i64 {
    let delta = timestamp.wrapping_sub(prev_timestamp) as i64;
    let dod = delta.wrapping_sub(prev_delta);
    encode_dod(writer, dod);
    delta
}

pub fn decode_timestamp(
    reader: &mut BitReader,
    prev_timestamp: u64,
    prev_delta: i64,
) -> Result<(u64, i64), BitError> {
    let dod = decode_dod(reader)?;
    let delta = prev_delta.wrapping_add(dod);
    let timestamp = prev_timestamp.wrapping_add(delta as u64);
    Ok((timestamp, delta))
}
