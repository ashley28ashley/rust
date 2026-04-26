use std::sync::mpsc;
use std::thread;
use crate::model::Note;

pub fn lancer_fetch_notes() -> mpsc::Receiver<Vec<Note>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if let Ok(resp) = reqwest::blocking::get("https://jsonplaceholder.typicode.com/posts") {
            if let Ok(json) = resp.json::<Vec<serde_json::Value>>() {
                let notes: Vec<Note> = json.into_iter().take(10).map(|n| {
                    Note::new(
                        n["title"].as_str().unwrap_or("").to_string(),
                        n["body"].as_str().unwrap_or("").to_string(),
                        vec!["import".into()],
                    )
                }).collect();

                let _ = tx.send(notes);
            }
        }
    });
    rx
}