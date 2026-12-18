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

    pub fn range(&self, series_id: SeriesId, t0: i64, t1: i64) -> Vec<Point> {
        let mut points = Vec::new();

        let Some(tree) = self.data.get(&series_id) else {
            return Vec::new();
        };

        for (&timestamp, &value) in tree.range(t0..=t1) {
            points.push(Point { timestamp, value });
        }

        points
    }

    pub fn take(&mut self) -> HashMap<SeriesId, BTreeMap<i64, f64>> {
        self.len = 0;
        std::mem::take(&mut self.data)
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
    fn range() {
        let mut mt = Memtable::new();
        mt.insert(SeriesId(0), Point::new(1000, 1.0));
        mt.insert(SeriesId(0), Point::new(2000, 2.0));
        mt.insert(SeriesId(0), Point::new(3000, 3.0));

        assert_eq!(mt.range(SeriesId(0), 1000, 3000).len(), 3);
        assert_eq!(mt.range(SeriesId(0), 1500, 2500).len(), 1);
        assert_eq!(mt.range(SeriesId(0), 0, 999).len(), 0);
        assert_eq!(mt.range(SeriesId(9), 0, 9999).len(), 0);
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
