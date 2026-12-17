use crate::{Label, Memtable, Point, Record, Registry, Series, Wal};

#[derive(Debug)]
pub enum DbError {
    Io,
    Corrupt,
}

pub struct Db {
    registry: Registry,
    wal: Wal,
    memtable: Memtable,
}

impl Db {
    pub fn open(dir: &str) -> Result<Db, DbError> {
        let mut registry: Registry = Registry::new();
        let mut memtable: Memtable = Memtable::new();
        let (wal, records) = Wal::open(dir).map_err(|_| DbError::Io)?;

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

        Ok(Self {
            registry,
            wal,
            memtable,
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
        Ok(())
    }

    pub fn query(&self, labels: Vec<Label>, t0: i64, t1: i64) -> Vec<Point> {
        let series = Series::new(labels);
        match self.registry.find(&series) {
            Some(id) => self.memtable.range(id, t0, t1),
            None => Vec::new(),
        }
    }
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
        let path = dir.path().join("db").to_str().unwrap().to_string();

        let cpu = labels(&[("__name__", "cpu.load"), ("host", "web1")]);
        let mem = labels(&[("__name__", "mem.used"), ("host", "db1")]);

        // open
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

        // reopen
        {
            let mut db = Db::open(&path).unwrap();
            assert_eq!(db.query(cpu.clone(), 0, 10_000).len(), 3);
            assert_eq!(db.query(mem.clone(), 0, 10_000).len(), 2);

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

        // reopen
        {
            let db = Db::open(&path).unwrap();
            let points = db.query(cpu, 0, 10_000);
            assert_eq!(points.len(), 5);
            assert_eq!(points[2], Point::new(3000, 99.0));

            assert!(
                db.query(labels(&[("__name__", "nope")]), 0, 10_000)
                    .is_empty()
            );
        }
    }
}
