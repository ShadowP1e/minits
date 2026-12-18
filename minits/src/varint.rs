// https://en.wikipedia.org/wiki/LEB128
// https://en.wikipedia.org/wiki/Variable-length_integer#Zigzag_encoding

#[derive(Debug, PartialEq, Eq)]
pub enum VarintError {
    UnexpectedEof,
    Overflow,
    InvalidUtf8,
}

pub fn put_u64(buf: &mut Vec<u8>, mut value: u64) {
    let mut byte: u8;

    loop {
        byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if value == 0 {
            break;
        }
    }
}

pub fn get_u64(buf: &[u8]) -> Result<(u64, usize), VarintError> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;

    for (i, &byte) in buf.iter().enumerate() {
        if shift == 63 && byte > 1 {
            return Err(VarintError::Overflow);
        }

        result |= ((byte & 0x7f) as u64) << shift;

        if (byte & 0x80) == 0 {
            return Ok((result, i + 1));
        }

        shift += 7;
    }

    Err(VarintError::UnexpectedEof)
}

pub fn put_i64(buf: &mut Vec<u8>, value: i64) {
    let zigzag = ((value << 1) ^ (value >> 63)) as u64;
    put_u64(buf, zigzag);
}

pub fn get_i64(buf: &[u8]) -> Result<(i64, usize), VarintError> {
    let (zigzag, read) = get_u64(buf)?;
    let value = ((zigzag >> 1) as i64) ^ (-((zigzag & 1) as i64));
    Ok((value, read))
}

pub fn put_str(buf: &mut Vec<u8>, s: &str) {
    put_u64(buf, s.len() as u64);
    buf.extend_from_slice(s.as_bytes());
}

pub fn get_str(buf: &[u8]) -> Result<(String, usize), VarintError> {
    let (len, read) = get_u64(buf)?;
    let len = len as usize;

    let rem = &buf[read..];
    let (bytes, _) = rem
        .split_at_checked(len)
        .ok_or(VarintError::UnexpectedEof)?;

    let s = std::str::from_utf8(bytes)
        .map_err(|_| VarintError::InvalidUtf8)?
        .to_owned();

    Ok((s, read + len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn u64_edge_values() {
        for v in [0u64, 1, 127, 128, 300, 16383, 16384, u64::MAX] {
            let mut buf = Vec::new();
            put_u64(&mut buf, v);
            assert_eq!(get_u64(&buf), Ok((v, buf.len())), "value {v}");
        }
    }

    #[test]
    fn u64_size_buckets() {
        for (v, expect_len) in [
            (0u64, 1),
            (127, 1),
            (128, 2),
            (300, 2),
            (16383, 2),
            (16384, 3),
        ] {
            let mut buf = Vec::new();
            put_u64(&mut buf, v);
            assert_eq!(buf.len(), expect_len, "value {v}");
        }
    }

    #[test]
    fn i64_edge_values() {
        for v in [0i64, 1, -1, 2, -2, -300, i64::MIN, i64::MAX] {
            let mut buf = Vec::new();
            put_i64(&mut buf, v);
            assert_eq!(get_i64(&buf), Ok((v, buf.len())), "value {v}");
        }
    }

    #[test]
    fn zigzag_small_numbers_one_byte() {
        for v in [0i64, -1, 1, -2, 2, -63, 63] {
            let mut buf = Vec::new();
            put_i64(&mut buf, v);
            assert_eq!(buf.len(), 1, "value {v}");
        }
    }

    #[test]
    fn empty_is_eof() {
        assert_eq!(get_u64(&[]), Err(VarintError::UnexpectedEof));
    }

    #[test]
    fn eof() {
        assert_eq!(get_u64(&[0x80]), Err(VarintError::UnexpectedEof));
        assert_eq!(get_u64(&[0xFF, 0x80]), Err(VarintError::UnexpectedEof));
    }

    #[test]
    fn overflow() {
        let buf = [0x80u8; 11];
        assert_eq!(get_u64(&buf), Err(VarintError::Overflow));
    }

    #[test]
    fn stream() {
        let mut buf = Vec::new();
        put_u64(&mut buf, 300);
        put_i64(&mut buf, -7);
        put_u64(&mut buf, 42);

        let (a, c1) = get_u64(&buf).unwrap();
        let (b, c2) = get_i64(&buf[c1..]).unwrap();
        let (c, c3) = get_u64(&buf[c1 + c2..]).unwrap();

        assert_eq!((a, b, c), (300, -7, 42));
        assert_eq!(c1 + c2 + c3, buf.len());
    }
}
