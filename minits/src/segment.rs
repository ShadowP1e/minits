// Segment format
// Blocks:
//   Series block:
//   [varint u64 series_id]
//   [varint u64 n_labels]
//   n_labels * [[varint u64 klen][key bytes][varint u64 vlen][val bytes]]
//   [varint i64 tmin]
//   [varint i64 tmax]
//   [varint u64 n_chunks]
//   n_chunks * [[varint u64 chunk_len][encode_chunk(payload)]]

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::{Label, Point, SeriesId, gorilla, varint};

const CHUNK_SIZE: usize = 120;

#[derive(Debug)]
pub enum SegmentError {
    Io,
    Corrupt,
}

pub struct SeriesBlock {
    pub series_id: SeriesId,
    pub labels: Vec<Label>,
    pub points: Vec<Point>,
}

pub struct SeriesMeta {
    pub labels: Vec<Label>,
    pub tmin: i64,
    pub tmax: i64,
    pub chunks_offset: usize, // -> [varint n_chunks] в Segment data
}

pub struct Segment {
    data: Vec<u8>,
    series: HashMap<SeriesId, SeriesMeta>,
}

pub fn write_segment(path: &Path, blocks: &[SeriesBlock]) -> io::Result<()> {
    let mut buf = Vec::new();

    for block in blocks {
        if block.points.is_empty() {
            continue;
        }

        varint::put_u64(&mut buf, block.series_id.0 as u64);
        varint::put_u64(&mut buf, block.labels.len() as u64);

        for label in &block.labels {
            varint::put_str(&mut buf, &label.key);
            varint::put_str(&mut buf, &label.value);
        }

        let tmin = block.points.first().unwrap().timestamp;
        let tmax = block.points.last().unwrap().timestamp;
        varint::put_i64(&mut buf, tmin);
        varint::put_i64(&mut buf, tmax);

        let chunks: Vec<&[Point]> = block.points.chunks(CHUNK_SIZE).collect();
        varint::put_u64(&mut buf, chunks.len() as u64);

        for chunk in chunks {
            let encoded = gorilla::encode_chunk(chunk);
            varint::put_u64(&mut buf, encoded.len() as u64);
            buf.extend_from_slice(&encoded);
        }
    }

    let tmp_path = tmp_path_for(path);
    {
        let mut file = File::create(&tmp_path)?;
        file.write_all(&buf)?;
        file.sync_all()?;
    }
    fs::rename(&tmp_path, path)?;

    Ok(())
}

fn tmp_path_for(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".tmp");
    PathBuf::from(os)
}

impl Segment {
    pub fn open(path: &Path) -> Result<Self, SegmentError> {
        let data = fs::read(path).map_err(|_| SegmentError::Io)?;
        let mut series = HashMap::new();

        let mut buf: &[u8] = &data;

        while !buf.is_empty() {
            let (series_id, read) = varint::get_u64(buf).map_err(|_| SegmentError::Corrupt)?;
            buf = &buf[read..];

            let (n_labels, read) = varint::get_u64(buf).map_err(|_| SegmentError::Corrupt)?;
            buf = &buf[read..];

            let mut labels = Vec::new();
            for _ in 0..n_labels {
                let (key, read) = varint::get_str(buf).map_err(|_| SegmentError::Corrupt)?;
                buf = &buf[read..];

                let (value, read) = varint::get_str(buf).map_err(|_| SegmentError::Corrupt)?;
                buf = &buf[read..];

                labels.push(Label { key, value });
            }

            let (tmin, read) = varint::get_i64(buf).map_err(|_| SegmentError::Corrupt)?;
            buf = &buf[read..];

            let (tmax, read) = varint::get_i64(buf).map_err(|_| SegmentError::Corrupt)?;
            buf = &buf[read..];

            // -> chunks_offset [varint n_chunks]
            let chunks_offset = data.len() - buf.len();

            let (n_chunks, read) = varint::get_u64(buf).map_err(|_| SegmentError::Corrupt)?;
            buf = &buf[read..];

            for _ in 0..n_chunks {
                let (chunk_len, read) = varint::get_u64(buf).map_err(|_| SegmentError::Corrupt)?;
                buf = &buf[read..];

                let (_, rem) = buf
                    .split_at_checked(chunk_len as usize)
                    .ok_or(SegmentError::Corrupt)?;
                buf = rem;
            }

            if series
                .insert(
                    SeriesId(series_id as u32),
                    SeriesMeta {
                        labels,
                        tmin,
                        tmax,
                        chunks_offset,
                    },
                )
                .is_some()
            {
                return Err(SegmentError::Corrupt);
            }
        }

        Ok(Self { data, series })
    }

    pub fn series_meta(&self) -> &HashMap<SeriesId, SeriesMeta> {
        &self.series
    }

    pub fn read_range(
        &self,
        series_id: SeriesId,
        t0: i64,
        t1: i64,
    ) -> Result<Vec<Point>, SegmentError> {
        let Some(meta) = self.series.get(&series_id) else {
            return Ok(Vec::new());
        };

        if t1 < meta.tmin || t0 > meta.tmax {
            return Ok(Vec::new());
        }

        let mut buf = &self.data[meta.chunks_offset..];

        let (n_chunks, read) = varint::get_u64(buf).map_err(|_| SegmentError::Corrupt)?;
        buf = &buf[read..];

        let mut result = Vec::new();

        for _ in 0..n_chunks {
            let (chunk_len, read) = varint::get_u64(buf).map_err(|_| SegmentError::Corrupt)?;
            buf = &buf[read..];

            let (chunk_bytes, rem) = buf
                .split_at_checked(chunk_len as usize)
                .ok_or(SegmentError::Corrupt)?;
            buf = rem;

            let points = gorilla::decode_chunk(chunk_bytes).map_err(|_| SegmentError::Corrupt)?;
            result.extend(
                points
                    .into_iter()
                    .filter(|p| p.timestamp >= t0 && p.timestamp <= t1),
            );
        }

        Ok(result)
    }
}
