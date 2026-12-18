use std::collections::HashMap;
use std::path::Path;

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;

use minits::{Db as CoreDb, Label, Point};

fn to_py_err(e: minits::DbError) -> PyErr {
    PyErr::new::<PyRuntimeError, _>(format!("{e:?}"))
}

fn to_labels(dict: HashMap<String, String>) -> Vec<Label> {
    dict.into_iter().map(|(k, v)| Label::new(k, v)).collect()
}

#[pymodule]
mod _core {
    use super::*;

    #[pyclass]
    struct Db {
        db: CoreDb,
    }

    #[pymethods]
    impl Db {
        #[new]
        fn new(path: &str) -> PyResult<Self> {
            let db = CoreDb::open(Path::new(path)).map_err(to_py_err)?;
            Ok(Self { db })
        }

        /// write(labels: dict[str, str], points: list[tuple[int, float]]) -> None
        fn write(
            &mut self,
            py: Python<'_>,
            labels: HashMap<String, String>,
            points: Vec<(i64, f64)>,
        ) -> PyResult<()> {
            let labels = to_labels(labels);
            let points: Vec<Point> = points
                .into_iter()
                .map(|(ts, v)| Point::new(ts, v))
                .collect();

            py.detach(move || self.db.write(labels, points))
                .map_err(to_py_err)
        }

        /// query(labels: dict[str, str], t0: int, t1: int) -> list[tuple[int, float]]
        fn query(
            &self,
            py: Python<'_>,
            labels: HashMap<String, String>,
            t0: i64,
            t1: i64,
        ) -> PyResult<Vec<(i64, f64)>> {
            let labels = to_labels(labels);

            let points = py
                .detach(move || self.db.query(labels, t0, t1))
                .map_err(to_py_err)?;

            Ok(points.into_iter().map(|p| (p.timestamp, p.value)).collect())
        }
    }
}
