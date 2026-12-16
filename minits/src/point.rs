#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub timestamp: i64, // Milliseconds since epoch, UTC
    pub value: f64,
}

impl Point {
    pub fn new(timestamp: i64, value: f64) -> Self {
        Self { timestamp, value }
    }
}
