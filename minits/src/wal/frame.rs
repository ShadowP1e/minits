use crc32fast::Hasher;

pub const MAX_FRAME_LEN: usize = 1024 * 1024; // 1 MB

#[derive(Debug, PartialEq, Eq)]
pub enum FrameError {
    TooLarge,
    Incomplete,
    CrcMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    payload: Vec<u8>,
}

// [crc32 4 bytes | len 4 bytes | payload]
// crc32(len + payload)
impl Frame {
    pub fn new(payload: Vec<u8>) -> Self {
        Self { payload }
    }

    pub fn encode(&self) -> Vec<u8> {
        let len: u32 = self.payload.len() as u32;

        let mut buf = Vec::with_capacity(8 + self.payload.len());
        let crc = Self::hash(len, &self.payload);
        buf.extend_from_slice(&crc);
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&self.payload);
        buf
    }

    pub fn decode(buf: &[u8]) -> Result<(Self, usize), FrameError> {
        if buf.len() < 8 {
            return Err(FrameError::Incomplete);
        }

        let expected_crc: u32 = u32::from_le_bytes(buf[0..4].try_into().unwrap()); // SAFE CHECKING SIZE ABOVE
        let len: usize = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize; // SAFE CHECKING SIZE ABOVE
        if len > MAX_FRAME_LEN {
            return Err(FrameError::TooLarge);
        }

        let total_len = 8 + len;
        if buf.len() < total_len {
            return Err(FrameError::Incomplete);
        }

        let payload = &buf[8..total_len];
        let actual_crc = u32::from_le_bytes(Self::hash(len as u32, payload));

        if actual_crc != expected_crc {
            return Err(FrameError::CrcMismatch);
        }

        Ok((
            Self {
                payload: payload.to_vec(),
            },
            total_len,
        ))
    }

    fn hash(len: u32, payload: &[u8]) -> [u8; 4] {
        let mut hasher = Hasher::new();
        hasher.update(&len.to_le_bytes());
        hasher.update(payload);
        hasher.finalize().to_le_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(payload: &[u8]) -> Frame {
        Frame::new(payload.to_vec())
    }

    #[test]
    fn roundtrip() {
        let f = frame(b"test");
        let bytes = f.encode();

        let (decoded, read) = Frame::decode(&bytes).unwrap();
        assert_eq!(decoded, f);
        assert_eq!(read, bytes.len());
    }

    #[test]
    fn crc_mismatch() {
        let mut bytes = frame(b"test").encode();
        bytes[10] ^= 0xFF;

        assert_eq!(Frame::decode(&bytes), Err(FrameError::CrcMismatch));
    }

    #[test]
    fn len_mismatch() {
        let mut bytes = frame(b"test").encode();
        bytes[4] = 3;

        assert_eq!(Frame::decode(&bytes), Err(FrameError::CrcMismatch));
    }

    #[test]
    fn too_large() {
        let mut bytes = frame(b"x").encode();
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());

        assert_eq!(Frame::decode(&bytes), Err(FrameError::TooLarge));
    }

    #[test]
    fn incomplete() {
        let bytes = frame(b"test").encode();

        assert_eq!(Frame::decode(&bytes[..4]), Err(FrameError::Incomplete));
        assert_eq!(Frame::decode(&bytes[..8]), Err(FrameError::Incomplete));
        assert_eq!(Frame::decode(&bytes[..11]), Err(FrameError::Incomplete));
    }

    #[test]
    fn stream() {
        let f1 = frame(b"test 1");
        let f2 = frame(b"test 2");
        let mut buf = f1.encode();
        buf.extend_from_slice(&f2.encode());

        let (d1, c1) = Frame::decode(&buf).unwrap();
        assert_eq!(d1, f1);
        assert_eq!(c1, 8 + 6);

        let (d2, c2) = Frame::decode(&buf[c1..]).unwrap();
        assert_eq!(d2, f2);
        assert_eq!(c1 + c2, buf.len());
    }
}
