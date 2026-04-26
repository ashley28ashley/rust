mod model;
mod dao;
mod app;
mod api;

use eframe::egui;

use app::NotesApp;

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 700.0])
            .with_title("Gestionnaire de Notes"),
        ..Default::default()
    };

    eframe::run_native(
        "Notes App",
        options,
        Box::new(|_| Ok(Box::new(NotesApp::new()))),
    )
}