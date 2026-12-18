use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

use crate::{Frame, Label, Point, Record, SeriesId};

pub struct Wal {
    file: File,
}

impl Wal {
    pub fn open(path: &Path) -> io::Result<(Self, Vec<Record>)> {
        if !Path::new(path).exists() {
            let file = OpenOptions::new().create(true).append(true).open(path)?;

            return Ok((Self { file }, Vec::new()));
        }

        let buf = fs::read(path)?;
        let (records, valid_len) = Self::replay(&buf);

        let file = OpenOptions::new().write(true).append(true).open(path)?;

        file.set_len(valid_len as u64)?;
        file.sync_data()?;

        Ok((Self { file }, records))
    }

    fn replay(buf: &[u8]) -> (Vec<Record>, usize) {
        let mut pos = 0;
        let mut records = Vec::new();

        loop {
            let Ok((frame, read)) = Frame::decode(&buf[pos..]) else {
                break;
            };

            let Ok((rec, _)) = Record::decode(&frame.payload) else {
                break;
            };

            records.push(rec);
            pos += read;
        }

        (records, pos)
    }

    pub fn append(&mut self, rec: &Record) -> io::Result<()> {
        let mut payload = Vec::new();
        rec.encode(&mut payload);
        self.append_payload(payload)
    }

    pub fn append_series(&mut self, id: SeriesId, labels: &[Label]) -> io::Result<()> {
        let mut payload = Vec::new();
        Record::encode_series(&mut payload, id, labels);
        self.append_payload(payload)
    }

    pub fn append_points(&mut self, id: SeriesId, points: &[Point]) -> io::Result<()> {
        let mut payload = Vec::new();
        Record::encode_points(&mut payload, id, points);
        self.append_payload(payload)
    }

    fn append_payload(&mut self, payload: Vec<u8>) -> io::Result<()> {
        let frame_bytes = Frame::new(payload).encode();
        self.file.write_all(&frame_bytes)
    }

    pub fn sync(&mut self) -> io::Result<()> {
        self.file.sync_data()
    }

    pub fn truncate(&mut self) -> io::Result<()> {
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        self.sync()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Label, Point, SeriesId};

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wal");

        let (mut wal, recovered) = Wal::open(&path).unwrap();
        assert!(recovered.is_empty());

        wal.append(&Record::Series {
            id: SeriesId(0),
            labels: vec![
                Label::new("__name__".to_string(), "cpu.load".to_string()),
                Label::new("host".to_string(), "web1".to_string()),
            ],
        })
        .unwrap();

        wal.append(&Record::Points {
            series_id: SeriesId(0),
            points: vec![
                Point::new(1_700_000_000_000, 0.75),
                Point::new(1_700_000_005_000, 0.81),
            ],
        })
        .unwrap();

        wal.sync().unwrap();
        drop(wal);

        let (_wal, recovered) = Wal::open(&path).unwrap();
        assert_eq!(recovered.len(), 2);
        assert_eq!(
            recovered[0],
            Record::Series {
                id: SeriesId(0),
                labels: vec![
                    Label::new("__name__".to_string(), "cpu.load".to_string()),
                    Label::new("host".to_string(), "web1".to_string()),
                ],
            }
        );
        assert_eq!(
            recovered[1],
            Record::Points {
                series_id: SeriesId(0),
                points: vec![
                    Point::new(1_700_000_000_000, 0.75),
                    Point::new(1_700_000_005_000, 0.81),
                ],
            }
        );
    }
}
