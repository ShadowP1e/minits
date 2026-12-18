use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use crate::{
    Label, Memtable, Point, Record, Registry, Series, Wal,
    segment::{self, Segment, SeriesBlock},
};

const FLUSH_THRESHOLD: usize = 65536;

#[derive(Debug)]
pub enum DbError {
    Io,
    Corrupt,
}

pub struct Db {
    dir: PathBuf,
    registry: Registry,
    wal: Wal,
    memtable: Memtable,
    segments: Vec<Segment>, // old -> new
    next_seg_id: u64,
}

impl Db {
    pub fn open(dir: &Path) -> Result<Db, DbError> {
        fs::create_dir_all(dir).map_err(|_| DbError::Io)?;
        let dir = dir.to_path_buf();

        let (segments, next_seg_id) = scan_segments(&dir)?;
        let mut registry = rebuild_registry(&segments)?;
        let mut memtable = Memtable::new();
        let wal = replay_wal(&dir, &mut registry, &mut memtable)?;

        Ok(Self {
            dir,
            registry,
            wal,
            memtable,
            segments,
            next_seg_id,
        })
    }

    pub fn write(&mut self, labels: Vec<Label>, points: Vec<Point>) -> Result<(), DbError> {
        let series = Series::new(labels);
        let (series_id, created) = self.registry.get_or_insert(&series);
        if created {
            self.wal
                .append_series(series_id, &series.labels())
                .map_err(|_| DbError::Io)?;
        }

        self.wal
            .append_points(series_id, &points)
            .map_err(|_| DbError::Io)?;

        for point in points {
            self.memtable.insert(series_id, point);
        }

        if self.memtable.points_count() >= FLUSH_THRESHOLD {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), DbError> {
        let parts = self.memtable.take();
        if parts.is_empty() {
            return Ok(());
        }

        let mut blocks = Vec::with_capacity(parts.len());
        for (series_id, tree) in parts {
            let labels = self.registry.get(series_id).unwrap().labels(); // SAFE (MAYBE), MAYBE NOT :)
            let points: Vec<Point> = tree.into_iter().map(|(ts, v)| Point::new(ts, v)).collect();
            blocks.push(SeriesBlock {
                series_id,
                labels,
                points,
            });
        }

        let path = self.dir.join(format!("seg-{:06}.seg", self.next_seg_id));
        segment::write_segment(&path, &blocks).map_err(|_| DbError::Io)?;
        self.segments
            .push(Segment::open(&path).map_err(|_| DbError::Corrupt)?);
        self.next_seg_id += 1;

        self.wal.truncate().map_err(|_| DbError::Io)?;
        Ok(())
    }

    pub fn query(&self, labels: Vec<Label>, t0: i64, t1: i64) -> Result<Vec<Point>, DbError> {
        let series = Series::new(labels);
        let Some(id) = self.registry.find(&series) else {
            return Ok(Vec::new());
        };

        // old -> new -> memtable
        // Btree -> last win
        let mut merged: BTreeMap<i64, f64> = BTreeMap::new();
        for seg in &self.segments {
            for p in seg.read_range(id, t0, t1).map_err(|_| DbError::Corrupt)? {
                merged.insert(p.timestamp, p.value);
            }
        }
        for p in self.memtable.range(id, t0, t1) {
            merged.insert(p.timestamp, p.value);
        }

        Ok(merged
            .into_iter()
            .map(|(ts, v)| Point::new(ts, v))
            .collect())
    }
}

fn rebuild_registry(segments: &[Segment]) -> Result<Registry, DbError> {
    let mut by_id: BTreeMap<u32, Vec<Label>> = BTreeMap::new();
    for seg in segments {
        for (id, meta) in seg.series_meta() {
            match by_id.get(&id.0) {
                Some(existing) => {
                    if *existing != meta.labels {
                        return Err(DbError::Corrupt);
                    }
                }
                None => {
                    by_id.insert(id.0, meta.labels.clone());
                }
            }
        }
    }

    let mut registry = Registry::new();
    for (id, labels) in by_id {
        registry
            .restore(crate::SeriesId(id), Series::new(labels))
            .map_err(|_| DbError::Corrupt)?;
    }
    Ok(registry)
}

fn replay_wal(
    dir: &Path,
    registry: &mut Registry,
    memtable: &mut Memtable,
) -> Result<Wal, DbError> {
    let (wal, records) = Wal::open(&dir.join("wal")).map_err(|_| DbError::Io)?;

    for record in records {
        match record {
            Record::Series { id, labels } => {
                registry
                    .restore(id, Series::new(labels))
                    .map_err(|_| DbError::Corrupt)?;
            }
            Record::Points { series_id, points } => {
                for point in points {
                    memtable.insert(series_id, point);
                }
            }
        }
    }

    Ok(wal)
}

fn scan_segments(dir: &Path) -> Result<(Vec<Segment>, u64), DbError> {
    let mut ids = Vec::new();

    for entry in fs::read_dir(dir).map_err(|_| DbError::Io)? {
        let entry = entry.map_err(|_| DbError::Io)?;
        let file_name = entry.file_name();
        let Some(id) = file_name
            .to_str()
            .and_then(|s| s.strip_prefix("seg-"))
            .and_then(|s| s.strip_suffix(".seg"))
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        ids.push(id);
    }

    ids.sort();

    let mut segments = Vec::with_capacity(ids.len());
    for &id in &ids {
        let path = dir.join(format!("seg-{id:06}.seg"));
        segments.push(Segment::open(&path).map_err(|_| DbError::Io)?);
    }

    let next_id = ids.last().map_or(0, |id| id + 1);
    Ok((segments, next_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(pairs: &[(&str, &str)]) -> Vec<Label> {
        pairs
            .iter()
            .map(|(k, v)| Label::new(k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");

        let cpu = labels(&[("__name__", "cpu.load"), ("host", "web1")]);
        let mem = labels(&[("__name__", "mem.used"), ("host", "db1")]);

        {
            let mut db = Db::open(&path).unwrap();
            db.write(
                cpu.clone(),
                vec![
                    Point::new(1000, 1.0),
                    Point::new(2000, 2.0),
                    Point::new(3000, 3.0),
                ],
            )
            .unwrap();
            db.write(
                mem.clone(),
                vec![Point::new(1000, 10.0), Point::new(2000, 20.0)],
            )
            .unwrap();
        }

        {
            let mut db = Db::open(&path).unwrap();
            assert_eq!(db.query(cpu.clone(), 0, 10_000).unwrap().len(), 3);
            assert_eq!(db.query(mem.clone(), 0, 10_000).unwrap().len(), 2);

            db.write(
                cpu.clone(),
                vec![
                    Point::new(3000, 99.0),
                    Point::new(4000, 4.0),
                    Point::new(5000, 5.0),
                ],
            )
            .unwrap();
        }

        {
            let db = Db::open(&path).unwrap();
            let points = db.query(cpu, 0, 10_000).unwrap();
            assert_eq!(points.len(), 5);
            assert_eq!(points[2], Point::new(3000, 99.0));

            assert!(
                db.query(labels(&[("__name__", "nope")]), 0, 10_000)
                    .unwrap()
                    .is_empty()
            );
        }
    }
}
