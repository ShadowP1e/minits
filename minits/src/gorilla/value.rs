use crate::gorilla::bitio::{BitError, BitReader, BitWriter};

pub fn encode_value(
    writer: &mut BitWriter,
    val: f64,
    prev_bits: u64,
    prev_leading: u32,
    prev_trailing: u32,
) -> (u64, u32, u32) {
    let bits = val.to_bits();
    let xor = bits ^ prev_bits;

    if xor == 0 {
        writer.put_bit(false);
        return (bits, prev_leading, prev_trailing);
    }

    writer.put_bit(true);

    let leading = xor.leading_zeros();
    let trailing = xor.trailing_zeros();

    if leading >= prev_leading && trailing >= prev_trailing {
        writer.put_bit(false);

        let meaningful_bits = 64 - prev_leading - prev_trailing;
        let shifted = xor >> prev_trailing;
        writer.put_bits(shifted, meaningful_bits);

        (bits, prev_leading, prev_trailing)
    } else {
        writer.put_bit(true);

        let clamped_leading = leading.min(31);
        let meaningful_bits = 64 - clamped_leading - trailing;

        writer.put_bits(clamped_leading as u64, 5);
        writer.put_bits(trailing as u64, 6);

        let shifted = xor >> trailing;
        writer.put_bits(shifted, meaningful_bits);

        (bits, clamped_leading, trailing)
    }
}

pub fn decode_value(
    reader: &mut BitReader,
    prev_bits: u64,
    prev_leading: u32,
    prev_trailing: u32,
) -> Result<(f64, u64, u32, u32), BitError> {
    if !reader.read_bit()? {
        return Ok((
            f64::from_bits(prev_bits),
            prev_bits,
            prev_leading,
            prev_trailing,
        ));
    }

    let (leading, trailing) = if !reader.read_bit()? {
        (prev_leading, prev_trailing)
    } else {
        let leading = reader.read_bits(5)? as u32;
        let trailing = reader.read_bits(6)? as u32;
        (leading, trailing)
    };

    let meaningful_bits = 64 - leading - trailing;
    let shifted = reader.read_bits(meaningful_bits)?;
    let xor = shifted << trailing;
    let bits = prev_bits ^ xor;

    Ok((f64::from_bits(bits), bits, leading, trailing))
}
