use serde::{Serialize, Deserialize};
use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(transparent)]
pub struct Tag(pub String);

impl From<&str> for Tag {
    fn from(s: &str) -> Self {
        Tag(s.to_string())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<Tag>,
    pub updated_at: DateTime<Utc>,
}

impl Note {
    pub fn new(title: String, content: String, tags: Vec<Tag>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            title,
            content,
            tags,
            updated_at: Utc::now(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Backend {
    Json,
    Sqlite,
}

#[derive(Clone)]
pub struct AppState {
    pub notes: Vec<Note>,
    pub backend: Backend,
    pub filter: String,
    pub tag_filter: String,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            notes: Vec::new(),
            backend: Backend::Json,
            filter: String::new(),
            tag_filter: String::new(),
        }
    }

    pub fn notes_filtrees(&self) -> Vec<Note> {
        self.notes
            .iter()
            .filter(|n| {
                let match_title = self.filter.is_empty() || n.title.to_lowercase().contains(&self.filter.to_lowercase());
                let match_tag = self.tag_filter.is_empty() || n.tags.iter().any(|t| t.0.to_lowercase() == self.tag_filter.to_lowercase());
                match_title && match_tag
            })
            .cloned()
            .collect()
    }
}
