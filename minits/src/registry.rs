use std::collections::HashMap;

use crate::Series;

#[derive(Debug, PartialEq, Eq)]
pub enum RestoreError {
    IdConflict,
    SeriesConflict,
    Gap,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy, Hash)]
pub struct SeriesId(pub u32);

pub struct Registry {
    series_to_id: HashMap<Series, SeriesId>,
    id_to_series: Vec<Series>, // index = id
}

impl Registry {
    pub fn new() -> Self {
        Self {
            series_to_id: HashMap::<Series, SeriesId>::new(),
            id_to_series: Vec::<Series>::new(),
        }
    }

    pub fn get_or_insert(&mut self, series: &Series) -> (SeriesId, bool) {
        let mut created: bool = false;
        if let Some(&id) = self.series_to_id.get(series) {
            return (id, created);
        }

        let id = SeriesId(self.id_to_series.len() as u32);
        self.id_to_series.push(series.clone());
        self.series_to_id.insert(series.clone(), id);
        created = true;
        (id, created)
    }

    pub fn restore(&mut self, id: SeriesId, series: Series) -> Result<(), RestoreError> {
        let idx = id.0 as usize;

        if let Some(existing) = self.id_to_series.get(idx) {
            return if existing == &series {
                Ok(())
            } else {
                Err(RestoreError::IdConflict)
            };
        }

        if idx > self.id_to_series.len() {
            return Err(RestoreError::Gap);
        }

        if self.series_to_id.contains_key(&series) {
            return Err(RestoreError::SeriesConflict);
        }

        self.id_to_series.push(series.clone());
        self.series_to_id.insert(series, id);
        Ok(())
    }

    pub fn get(&self, id: SeriesId) -> Option<&Series> {
        self.id_to_series.get(id.0 as usize)
    }

    pub fn find(&self, series: &Series) -> Option<SeriesId> {
        self.series_to_id.get(series).cloned()
    }

    pub fn len(&self) -> usize {
        return self.id_to_series.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Label;

    fn make_series(pairs: &[(&str, &str)]) -> Series {
        Series::new(
            pairs
                .iter()
                .map(|(k, v)| Label::new(k.to_string(), v.to_string()))
                .collect(),
        )
    }

    #[test]
    fn same_tags_same_id() {
        let mut reg: Registry = Registry::new();
        let a: Series = make_series(&[("__name__", "cpu.load"), ("host", "web1")]);
        let b: Series = make_series(&[("host", "web1"), ("__name__", "cpu.load")]);

        let (id_a, _) = reg.get_or_insert(&a);
        let (id_b, _) = reg.get_or_insert(&b);

        assert_eq!(id_a, id_b);
    }

    #[test]
    fn diff_tags_diff_ids() {
        let mut reg: Registry = Registry::new();
        let a: Series = make_series(&[("__name__", "cpu.load"), ("host", "web1")]);
        let b: Series = make_series(&[("__name__", "cpu.load"), ("host", "web2")]);

        assert_ne!(reg.get_or_insert(&a), reg.get_or_insert(&b));
    }

    #[test]
    fn dense_ids() {
        let mut reg: Registry = Registry::new();
        let tags: Vec<Series> = (0..5)
            .map(|i: i32| make_series(&[("__name__", "m"), ("i", &i.to_string())]))
            .collect();

        for (expect, series) in tags.iter().enumerate() {
            assert_eq!(reg.get_or_insert(series).0, SeriesId(expect as u32));
        }
        assert_eq!(reg.len(), 5);
    }

    #[test]
    fn get_roundtrip() {
        let mut reg: Registry = Registry::new();
        let series: Series = make_series(&[("__name__", "cpu.load"), ("host", "web1")]);
        let id: SeriesId = reg.get_or_insert(&series).0;

        assert_eq!(reg.get(id), Some(&series));
    }

    #[test]
    fn unknown_id_none() {
        let reg: Registry = Registry::new();
        assert!(reg.get(SeriesId(0)).is_none());
    }

    #[test]
    fn restore_ok() {
        let mut reg: Registry = Registry::new();
        let series: Series = make_series(&[("__name__", "cpu.load"), ("host", "web1")]);

        assert!(reg.restore(SeriesId(0), series.clone()).is_ok());
        assert_eq!(reg.get(SeriesId(0)), Some(&series));
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn restore_then_get_or_insert() {
        let mut reg: Registry = Registry::new();
        let restored: Series = make_series(&[("__name__", "cpu.load"), ("host", "web1")]);
        reg.restore(SeriesId(0), restored.clone()).unwrap();

        let again: Series = make_series(&[("host", "web1"), ("__name__", "cpu.load")]);
        assert_eq!(reg.get_or_insert(&again).0, SeriesId(0));

        let fresh: Series = make_series(&[("__name__", "cpu.load"), ("host", "web2")]);
        assert_eq!(reg.get_or_insert(&fresh).0, SeriesId(1));
    }

    #[test]
    fn restore_idempotent() {
        let mut reg = Registry::new();
        let series = make_series(&[("__name__", "cpu.load"), ("host", "web1")]);

        reg.restore(SeriesId(0), series.clone()).unwrap();
        assert!(reg.restore(SeriesId(0), series).is_ok());
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn id_conflict() {
        let mut reg = Registry::new();
        reg.restore(
            SeriesId(0),
            make_series(&[("__name__", "cpu.load"), ("host", "web1")]),
        )
        .unwrap();

        let other = make_series(&[("__name__", "mem.used"), ("host", "web1")]);
        assert_eq!(
            reg.restore(SeriesId(0), other),
            Err(RestoreError::IdConflict)
        );
    }

    #[test]
    fn series_conflict() {
        let mut reg = Registry::new();
        let series = make_series(&[("__name__", "cpu.load"), ("host", "web1")]);
        reg.restore(SeriesId(0), series.clone()).unwrap();

        assert_eq!(
            reg.restore(SeriesId(1), series),
            Err(RestoreError::SeriesConflict)
        );
    }

    #[test]
    fn gap() {
        let mut reg = Registry::new();
        let series = make_series(&[("__name__", "cpu.load"), ("host", "web1")]);

        assert_eq!(reg.restore(SeriesId(5), series), Err(RestoreError::Gap));
    }
}
