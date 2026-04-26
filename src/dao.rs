use std::path::PathBuf;
use rusqlite::{params, Connection};
use crate::model::{Note, Tag};

pub trait Dao {
    fn load_all(&self) -> Vec<Note>;
    fn save_all(&self, notes: &[Note]);
    fn insert(&self, note: Note);
    fn update(&self, note: Note);
    fn delete(&self, id: &str);
}

pub struct JsonDao;

impl Dao for JsonDao {
    fn load_all(&self) -> Vec<Note> {
        std::fs::read_to_string("notes.json")
            .ok()
            .and_then(|data| serde_json::from_str(&data).ok())
            .unwrap_or_default()
    }

    fn save_all(&self, notes: &[Note]) {
        let _ = std::fs::write(
            "notes.json",
            serde_json::to_string_pretty(notes).unwrap_or_default(),
        );
    }

    fn insert(&self, note: Note) {
        let mut notes = self.load_all();
        notes.push(note);
        self.save_all(&notes);
    }

    fn update(&self, note: Note) {
        let mut notes = self.load_all();
        if let Some(n) = notes.iter_mut().find(|x| x.id == note.id) {
            *n = note;
        }
        self.save_all(&notes);
    }

    fn delete(&self, id: &str) {
        let mut notes = self.load_all();
        notes.retain(|n| n.id != id);
        self.save_all(&notes);
    }
}

pub struct SqliteDao {
    path: PathBuf,
}

impl SqliteDao {
    pub fn new() -> Self {
        let path = std::env::current_dir()
            .ok()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("notes.db");

        let dao = Self { path };
        dao.ensure_table();
        dao
    }

    fn connection(&self) -> rusqlite::Result<Connection> {
        Connection::open(&self.path)
    }

    fn ensure_table(&self) {
        if let Ok(conn) = self.connection() {
            let _ = conn.execute(
                "CREATE TABLE IF NOT EXISTS notes (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    content TEXT NOT NULL,
                    tags TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                )",
                [],
            );
        }
    }

    fn tags_to_json(&self, tags: &[Tag]) -> String {
        serde_json::to_string(tags).unwrap_or_else(|_| "[]".to_string())
    }

    fn json_to_tags(&self, json: &str) -> Vec<Tag> {
        serde_json::from_str(json).unwrap_or_default()
    }
}

impl Dao for SqliteDao {
    fn load_all(&self) -> Vec<Note> {
        let mut notes = Vec::new();
        if let Ok(conn) = self.connection() {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT id, title, content, tags, updated_at FROM notes ORDER BY updated_at DESC",
            ) {
                let rows = stmt.query_map([], |row| {
                    let tags_json: String = row.get(3)?;
                    let updated_at_str: String = row.get(4)?;
                    let updated_at = chrono::DateTime::parse_from_rfc3339(&updated_at_str)
                        .map_err(|_| rusqlite::Error::InvalidColumnType(4, "updated_at".to_string(), rusqlite::types::Type::Text))?
                        .into();
                    Ok(Note {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        content: row.get(2)?,
                        tags: self.json_to_tags(&tags_json),
                        updated_at,
                    })
                });

                if let Ok(rows) = rows {
                    for row in rows {
                        if let Ok(note) = row {
                            notes.push(note);
                        }
                    }
                }
            }
        }

        notes
    }

    fn save_all(&self, notes: &[Note]) {
        if let Ok(mut conn) = self.connection() {
            if let Ok(tx) = conn.transaction() {
                let _ = tx.execute("DELETE FROM notes", []);
                if let Ok(mut stmt) = tx.prepare(
                    "INSERT INTO notes (id, title, content, tags, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                ) {
                    for note in notes {
                        let _ = stmt.execute(params![
                            note.id,
                            note.title,
                            note.content,
                            self.tags_to_json(&note.tags),
                            note.updated_at.to_rfc3339(),
                        ]);
                    }
                }
                let _ = tx.commit();
            }
        }
    }

    fn insert(&self, note: Note) {
        if let Ok(conn) = self.connection() {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO notes (id, title, content, tags, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    note.id,
                    note.title,
                    note.content,
                    self.tags_to_json(&note.tags),
                    note.updated_at.to_rfc3339(),
                ],
            );
        }
    }

    fn update(&self, note: Note) {
        if let Ok(conn) = self.connection() {
            let _ = conn.execute(
                "UPDATE notes SET title = ?1, content = ?2, tags = ?3, updated_at = ?4 WHERE id = ?5",
                params![
                    note.title,
                    note.content,
                    self.tags_to_json(&note.tags),
                    note.updated_at.to_rfc3339(),
                    note.id,
                ],
            );
        }
    }

    fn delete(&self, id: &str) {
        if let Ok(conn) = self.connection() {
            let _ = conn.execute("DELETE FROM notes WHERE id = ?1", params![id]);
        }
    }
}
