use crate::{Label, Point, SeriesId, varint};

#[derive(Debug, PartialEq, Eq)]
pub enum RecordError {
    UnexpectedEof,
    InvalidType,
    InvalidUtf8,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordType {
    Series = 0,
    Points = 1,
}

impl TryFrom<u8> for RecordType {
    type Error = RecordError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(RecordType::Series),
            1 => Ok(RecordType::Points),
            _ => Err(RecordError::InvalidType),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Record {
    // [type_id u8 | series_id u64 | count u64 | count * [klen u64 | key bytes | vlen u64 | val bytes] ]
    Series {
        id: SeriesId,
        labels: Vec<Label>,
    },
    // [type_id u8 | series_id u64 | count u64 | count * [timestamp i64 | value f64] ]
    Points {
        series_id: SeriesId,
        points: Vec<Point>,
    },
}

impl Record {
    pub fn encode(&self, buf: &mut Vec<u8>) {
        match self {
            Record::Series { id, labels } => {
                buf.push(self.record_type() as u8);
                varint::put_u64(buf, id.0 as u64);
                varint::put_u64(buf, labels.len() as u64);

                for label in labels {
                    varint::put_u64(buf, label.key.len() as u64);
                    buf.extend_from_slice(label.key.as_bytes());
                    varint::put_u64(buf, label.value.len() as u64);
                    buf.extend_from_slice(label.value.as_bytes());
                }
            }
            Record::Points { series_id, points } => {
                buf.push(self.record_type() as u8);
                varint::put_u64(buf, series_id.0 as u64);
                varint::put_u64(buf, points.len() as u64);

                for point in points {
                    varint::put_i64(buf, point.timestamp);
                    buf.extend_from_slice(&point.value.to_le_bytes());
                }
            }
        }
    }

    pub fn decode(mut buf: &[u8]) -> Result<(Self, usize), RecordError> {
        let start_len: usize = buf.len();

        let (&raw_record, rem) = buf.split_first().ok_or(RecordError::UnexpectedEof)?;
        buf = rem;
        let record_type = RecordType::try_from(raw_record)?;

        let (series_id, read) = varint::get_u64(buf).map_err(|_| RecordError::UnexpectedEof)?;
        buf = &buf[read..];

        let (count, read) = varint::get_u64(buf).map_err(|_| RecordError::UnexpectedEof)?;
        buf = &buf[read..];

        let record = match record_type {
            RecordType::Series => {
                let mut labels: Vec<Label> = Vec::new();

                for _ in 0..count {
                    let (key, read) = Record::read_string(buf)?;
                    buf = &buf[read..];

                    let (value, read) = Record::read_string(buf)?;
                    buf = &buf[read..];

                    labels.push(Label { key, value });
                }

                Record::Series {
                    id: SeriesId(series_id as u32),
                    labels,
                }
            }
            RecordType::Points => {
                let mut points: Vec<Point> = Vec::new();

                for _ in 0..count {
                    let (timestamp, read) =
                        varint::get_i64(buf).map_err(|_| RecordError::UnexpectedEof)?;
                    buf = &buf[read..];

                    let (bytes, rem) = buf.split_at_checked(8).ok_or(RecordError::UnexpectedEof)?;
                    buf = rem;
                    let value = f64::from_le_bytes(bytes.try_into().unwrap());

                    points.push(Point { timestamp, value });
                }

                Record::Points {
                    series_id: SeriesId(series_id as u32),
                    points,
                }
            }
        };

        Ok((record, start_len - buf.len()))
    }

    fn read_string(mut buf: &[u8]) -> Result<(String, usize), RecordError> {
        let start_len = buf.len();

        let (len, read) = varint::get_u64(buf).map_err(|_| RecordError::UnexpectedEof)?;
        buf = &buf[read..];

        let (bytes, buf) = buf
            .split_at_checked(len as usize)
            .ok_or(RecordError::UnexpectedEof)?;

        let s = std::str::from_utf8(bytes)
            .map_err(|_| RecordError::InvalidUtf8)?
            .to_owned();

        Ok((s, start_len - buf.len()))
    }

    pub fn record_type(&self) -> RecordType {
        match self {
            Record::Series { id: _, labels: _ } => RecordType::Series,
            Record::Points {
                series_id: _,
                points: _,
            } => RecordType::Points,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_roundtrip() {
        let rec = Record::Series {
            id: SeriesId(3),
            labels: vec![
                Label::new("__name__".to_string(), "cpu.load".to_string()),
                Label::new("host".to_string(), "web1".to_string()),
            ],
        };

        let mut buf = Vec::new();
        rec.encode(&mut buf);

        let (decoded, consumed) = Record::decode(&buf).unwrap();
        assert_eq!(decoded, rec);
        assert_eq!(consumed, buf.len());
    }

    #[test]
    fn points_roundtrip() {
        let rec = Record::Points {
            series_id: SeriesId(7),
            points: vec![
                Point::new(1_700_000_000_000, 0.75),
                Point::new(1_700_000_005_000, -12.5),
                Point::new(1_700_000_010_000, 0.0),
            ],
        };

        let mut buf = Vec::new();
        rec.encode(&mut buf);

        let (decoded, consumed) = Record::decode(&buf).unwrap();
        assert_eq!(decoded, rec);
        assert_eq!(consumed, buf.len());
    }
}
