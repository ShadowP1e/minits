use crate::{Label, Memtable, Point, Record, Registry, Series, Wal};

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
}
