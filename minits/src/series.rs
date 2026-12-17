use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub key: String,
    pub value: String,
}

impl Label {
    pub fn new(key: String, value: String) -> Self {
        Self { key, value }
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Series {
    tags: BTreeMap<String, String>,
}

impl Series {
    pub fn new(labels: Vec<Label>) -> Self {
        // last write wins
        let mut tags = BTreeMap::new();
        for label in labels {
            tags.insert(label.key, label.value);
        }
        Self { tags }
    }

    pub fn labels(&self) -> Vec<Label> {
        let mut labels = Vec::new();
        for (key, value) in &self.tags {
            labels.push(Label {
                key: key.clone(),
                value: value.clone(),
            });
        }
        labels
    }
}
