#[derive(Debug, PartialEq)]
pub enum BitError {
    UnexpectedEof,
}

pub struct BitWriter {
    buf: Vec<u8>,
    cur: u8,
    nbits: u8,
}

impl BitWriter {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            cur: 0,
            nbits: 0,
        }
    }

    pub fn put_bit(&mut self, bit: bool) {
        self.cur = (self.cur << 1) | u8::from(bit);
        self.nbits += 1;
        if self.nbits == 8 {
            self.buf.push(self.cur);
            self.cur = 0;
            self.nbits = 0;
        }
    }

    pub fn put_bits(&mut self, value: u64, nbits: u32) {
        for i in (0..nbits).rev() {
            self.put_bit((value >> i) & 1 == 1);
        }
    }

    pub fn align(&mut self) {
        if self.nbits > 0 {
            self.cur <<= 8 - self.nbits;
            self.buf.push(self.cur);
            self.cur = 0;
            self.nbits = 0;
        }
    }

    pub fn into_bytes(mut self) -> Vec<u8> {
        self.align();
        self.buf
    }
}

pub struct BitReader<'a> {
    buf: &'a [u8],
    pos: usize,
    nbits: u8,
}

impl<'a> BitReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self {
            buf,
            pos: 0,
            nbits: 0,
        }
    }

    pub fn read_bit(&mut self) -> Result<bool, BitError> {
        if self.pos >= self.buf.len() {
            return Err(BitError::UnexpectedEof);
        }
        let byte = self.buf[self.pos];
        let bit_in_byte = 7 - self.nbits;
        self.nbits += 1;
        if self.nbits == 8 {
            self.nbits = 0;
            self.pos += 1;
        }
        Ok((byte >> bit_in_byte) & 1 == 1)
    }

    pub fn read_bits(&mut self, nbits: u32) -> Result<u64, BitError> {
        let mut value: u64 = 0;
        for _ in 0..nbits {
            value = (value << 1) | u64::from(self.read_bit()?);
        }
        Ok(value)
    }

    pub fn align(&mut self) {
        if self.nbits > 0 {
            self.pos += 1;
            self.nbits = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_bits() {
        let mut w = BitWriter::new();
        w.put_bits(1, 1);
        w.put_bits(0, 1);
        w.put_bits(1, 1);

        let bytes = w.into_bytes();
        let mut r = BitReader::new(&bytes);
        assert_eq!(r.read_bits(3), Ok(0b101));
    }

    #[test]
    fn roundtrip() {
        let cases: &[(u64, u32)] = &[
            (0, 1),
            (1, 1),
            (0b101, 3),
            (0xFF, 8),
            (0x1FF, 9),
            (0b1011010010101, 13),
            (0xDEAD_BEEF, 32),
            (u64::MAX, 64),
            (0, 64),
        ];

        let mut w = BitWriter::new();
        for &(v, n) in cases {
            w.put_bits(v, n);
        }

        let bytes = w.into_bytes();
        let mut r = BitReader::new(&bytes);
        for &(v, n) in cases {
            assert_eq!(r.read_bits(n), Ok(v));
        }
    }
}
