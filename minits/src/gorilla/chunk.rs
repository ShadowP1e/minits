use crate::{
    Point,
    gorilla::{
        bitio::{BitReader, BitWriter},
        timestamp::{decode_timestamp, encode_timestamp},
        value::{decode_value, encode_value},
    },
    varint,
};

#[derive(Debug)]
pub enum ChunkError {
    TrailingBytes,
    UnexpectedEof,
}

pub fn encode_chunk(points: &[Point]) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::new();
    if points.is_empty() {
        varint::put_u64(&mut buf, 0);
        return buf;
    }

    let count: u64 = points.len() as u64;

    varint::put_u64(&mut buf, count);

    let point: &Point = points.first().unwrap(); // SAFE CHECK SIZE ABOVE

    let mut prev_timestamp: i64 = point.timestamp;
    let mut prev_delta: i64 = 0;
    let mut dod_writer: BitWriter = BitWriter::new();
    buf.extend_from_slice(&prev_timestamp.to_le_bytes());

    let v0: f64 = point.value;
    let mut prev_bits: u64 = v0.to_bits();
    let mut prev_leading: u32 = 0;
    let mut prev_trailing: u32 = 0;
    let mut xor_writer: BitWriter = BitWriter::new();
    buf.extend_from_slice(&v0.to_le_bytes());

    for point in &points[1..] {
        prev_delta = encode_timestamp(
            &mut dod_writer,
            point.timestamp as u64,
            prev_timestamp as u64,
            prev_delta,
        );
        prev_timestamp = point.timestamp;

        (prev_bits, prev_leading, prev_trailing) = encode_value(
            &mut xor_writer,
            point.value,
            prev_bits,
            prev_leading,
            prev_trailing,
        );
    }

    buf.extend_from_slice(&dod_writer.into_bytes());
    buf.extend_from_slice(&xor_writer.into_bytes());

    buf
}

pub fn decode_chunk(mut buf: &[u8]) -> Result<Vec<Point>, ChunkError> {
    let (count, read) = varint::get_u64(buf).map_err(|_| ChunkError::UnexpectedEof)?;
    buf = &buf[read..];

    if count == 0 {
        if !buf.is_empty() {
            return Err(ChunkError::TrailingBytes);
        }
        return Ok(Vec::new());
    }

    let (ts_bytes, rem) = buf.split_at_checked(8).ok_or(ChunkError::UnexpectedEof)?;
    let (val_bytes, rem) = rem.split_at_checked(8).ok_or(ChunkError::UnexpectedEof)?;

    let mut reader = BitReader::new(rem);

    let ts0 = i64::from_le_bytes(ts_bytes.try_into().unwrap());
    let v0 = f64::from_le_bytes(val_bytes.try_into().unwrap());

    let mut timestamps: Vec<i64> = Vec::new();
    timestamps.push(ts0);

    let mut prev_ts: i64 = ts0;
    let mut prev_delta: i64 = 0;

    for _ in 1..count {
        let (ts, delta) = decode_timestamp(&mut reader, prev_ts as u64, prev_delta)
            .map_err(|_| ChunkError::UnexpectedEof)?;
        prev_ts = ts as i64;
        prev_delta = delta;
        timestamps.push(prev_ts);
    }

    reader.align();

    let mut values: Vec<f64> = Vec::new();
    values.push(v0);

    let mut prev_bits: u64 = v0.to_bits();
    let mut prev_leading: u32 = 0;
    let mut prev_trailing: u32 = 0;

    for _ in 1..count {
        let (val, bits, leading, trailing) =
            decode_value(&mut reader, prev_bits, prev_leading, prev_trailing)
                .map_err(|_| ChunkError::UnexpectedEof)?;
        prev_bits = bits;
        prev_leading = leading;
        prev_trailing = trailing;

        values.push(val);
    }

    let points: Vec<Point> = timestamps
        .into_iter()
        .zip(values)
        .map(|(timestamp, value)| Point { timestamp, value })
        .collect();

    Ok(points)
}
