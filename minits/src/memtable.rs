use std::collections::{BTreeMap, HashMap};

use crate::{Point, SeriesId};

pub struct Memtable {
    data: HashMap<SeriesId, BTreeMap<i64, f64>>,
    len: usize,
}

impl Memtable {
    pub fn new() -> Self {
        Self {
            data: HashMap::new(),
            len: 0,
        }
    }

    pub fn insert(&mut self, series_id: SeriesId, point: Point) {
        let series_tree: &mut BTreeMap<i64, f64> = self.data.entry(series_id).or_default();
        if series_tree.insert(point.timestamp, point.value).is_none() {
            self.len += 1;
        }
    }

    pub fn points_count(&self) -> usize {
        self.len
    }

    pub fn series_count(&self) -> usize {
        self.data.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_count() {
        let mut mt = Memtable::new();
        mt.insert(SeriesId(0), Point::new(1000, 1.0));
        mt.insert(SeriesId(0), Point::new(2000, 2.0));

        assert_eq!(mt.points_count(), 2);
        assert_eq!(mt.series_count(), 1);
    }

    #[test]
    fn dedup_last_wins() {
        let mut mt = Memtable::new();
        mt.insert(SeriesId(0), Point::new(1000, 1.0));
        mt.insert(SeriesId(0), Point::new(1000, 9.0));

        assert_eq!(mt.points_count(), 1,);
    }

    #[test]
    fn two_series() {
        let mut mt = Memtable::new();
        mt.insert(SeriesId(0), Point::new(1000, 1.0));
        mt.insert(SeriesId(1), Point::new(1000, 2.0));

        assert_eq!(mt.points_count(), 2);
        assert_eq!(mt.series_count(), 2);
    }
}
