use eframe::egui;
use std::sync::mpsc;
use crate::model::{Note, AppState, Backend, Tag};
use crate::dao::{Dao, JsonDao, SqliteDao};
use crate::api::lancer_fetch_notes;
use std::collections::HashSet;
use std::time::{Instant, Duration};

pub struct NotesApp {
    state: AppState,
    dao: Box<dyn Dao>,

    // Editor state
    title: String,
    content: String,
    tags_string: String,
    edit_id: Option<String>,

    // Async state
    rx_fetch: Option<mpsc::Receiver<Vec<Note>>>,
    
    // UI state
    show_stats: bool,
    dark_mode: bool,
    status_msg: Option<(String, egui::Color32, Instant)>,
}

impl NotesApp {
    pub fn new() -> Self {
        let dao = Box::new(JsonDao) as Box<dyn Dao>;
        let mut state = AppState::new();
        state.notes = dao.load_all();

        Self {
            state,
            dao,
            title: String::new(),
            content: String::new(),
            tags_string: String::new(),
            edit_id: None,
            rx_fetch: None,
            show_stats: false,
            dark_mode: true, // Default to dark mode if we want, or rely on system. Let's force later if checked
            status_msg: None,
        }
    }

    fn export_json(&mut self) {
        let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
        let filename = format!("notes_export_{}.json", timestamp);
        let path = std::env::current_dir().unwrap_or_default().join(&filename);
        
        let json_data = serde_json::to_string_pretty(&self.state.notes).unwrap_or_else(|_| "[]".to_string());
        let expiry = Instant::now() + Duration::from_secs(3);
        if let Err(e) = std::fs::write(&path, json_data) {
            self.status_msg = Some((format!("Erreur d'export: {}", e), egui::Color32::RED, expiry));
        } else {
            self.status_msg = Some((format!("Export réussi: {}", filename), egui::Color32::GREEN, expiry));
        }
    }

    fn reload_notes(&mut self) {
        self.state.notes = self.dao.load_all();
    }

    fn switch_backend(&mut self, backend: Backend) {
        self.state.backend = backend.clone();
        self.dao = match backend {
            Backend::Json => Box::new(JsonDao),
            Backend::Sqlite => Box::new(SqliteDao::new()),
        };
        self.reload_notes();
        self.clear_editor();
    }

    fn clear_editor(&mut self) {
        self.title.clear();
        self.content.clear();
        self.tags_string.clear();
        self.edit_id = None;
    }

    fn select_note(&mut self, note: &Note) {
        self.title = note.title.clone();
        self.content = note.content.clone();
        self.tags_string = note.tags.iter().map(|t| t.0.clone()).collect::<Vec<_>>().join(", ");
        self.edit_id = Some(note.id.clone());
    }

    fn save_note(&mut self) {
        let expiry = Instant::now() + Duration::from_secs(3);
        if self.title.trim().is_empty() {
            self.status_msg = Some(("Le titre ne peut pas être vide.".into(), egui::Color32::RED, expiry));
            return;
        }

        let tags: Vec<Tag> = self.tags_string
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| Tag::from(s))
            .collect();

        if let Some(id) = &self.edit_id {
            // Update
            if let Some(existing) = self.state.notes.iter().find(|n| n.id == *id) {
                let mut updated = existing.clone();
                updated.title = self.title.clone();
                updated.content = self.content.clone();
                updated.tags = tags;
                updated.updated_at = chrono::Utc::now();
                self.dao.update(updated);
            }
        } else {
            // Insert
            let note = Note::new(self.title.clone(), self.content.clone(), tags);
            self.dao.insert(note);
        }

        self.status_msg = Some(("Note sauvegardée avec succès!".into(), egui::Color32::GREEN, Instant::now() + Duration::from_secs(3)));
        self.reload_notes();
        self.clear_editor(); // On vide l'éditeur pour signifier que ça a été pris en compte
    }

    fn delete_note(&mut self, id: String) {
        self.dao.delete(&id);
        if self.edit_id.as_ref() == Some(&id) {
            self.clear_editor();
        }
        self.reload_notes();
    }

    fn handle_async_fetch(&mut self) {
        if let Some(rx) = &self.rx_fetch {
            // Try matching
            match rx.try_recv() {
                Ok(new_notes) => {
                    for note in new_notes {
                        self.dao.insert(note);
                    }
                    self.reload_notes();
                    self.rx_fetch = None;
                    self.status_msg = Some(("Notes importées avec succès!".into(), egui::Color32::GREEN, Instant::now() + Duration::from_secs(4)));
                }
                Err(mpsc::TryRecvError::Empty) => {
                    // Still fetching
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx_fetch = None;
                    self.status_msg = Some(("Erreur lors de la synchronisation REST.".into(), egui::Color32::RED, Instant::now() + Duration::from_secs(4)));
                }
            }
        }
    }
}

impl eframe::App for NotesApp {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // Handle shortcuts
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            self.save_note();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::N)) {
            self.clear_editor();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.clear_editor();
        }

        self.handle_async_fetch();

        let top_frame = egui::Frame::default()
            .fill(ctx.style().visuals.window_fill)
            .inner_margin(egui::Margin::symmetric(16, 12))
            .shadow(egui::Shadow { offset: [0, 2], blur: 4, spread: 0, color: egui::Color32::from_black_alpha(20) });

        // Top panel
        egui::TopBottomPanel::top("top_panel")
            .frame(top_frame)
            .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(egui::RichText::new("Gestionnaire de Notes").strong().size(18.0));
                ui.add_space(20.0);

                // Backend switcher
                let mut current_backend = self.state.backend.clone();
                ui.label(egui::RichText::new("Backend:").strong());
                ui.selectable_value(&mut current_backend, Backend::Json, "JSON");
                ui.selectable_value(&mut current_backend, Backend::Sqlite, "SQLite");
                if current_backend != self.state.backend {
                    self.switch_backend(current_backend);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let theme_btn_text = if self.dark_mode { "☀️ Passer au mode clair" } else { "🌙 Passer au mode sombre" };
                    if ui.button(theme_btn_text).clicked() {
                        self.dark_mode = !self.dark_mode;
                        if self.dark_mode {
                            ctx.set_visuals(egui::Visuals::dark());
                        } else {
                            ctx.set_visuals(egui::Visuals::light());
                        }
                    }

                    ui.add_space(8.0);
                    if ui.button(" Exporter JSON").clicked() {
                        self.export_json();
                    }

                    ui.add_space(8.0);
                    if ui.button("Stats").clicked() {
                        self.show_stats = !self.show_stats;
                    }

                    ui.add_space(8.0);
                    if self.rx_fetch.is_some() {
                        ui.spinner();
                        ui.label("Synchro...");
                    } else {
                        if ui.button("📥 Import REST").clicked() {
                            self.rx_fetch = Some(lancer_fetch_notes());
                        }
                    }
                });
            });
        });

        // Expire notifications
        if let Some((_, _, expiry)) = self.status_msg.clone() {
            if Instant::now() > expiry {
                self.status_msg = None;
            } else {
                ctx.request_repaint_after(expiry.duration_since(Instant::now()));
            }
        }

        // Error banner
        if let Some((msg, color, _)) = &self.status_msg {
            egui::TopBottomPanel::top("status_banner")
                .frame(egui::Frame::default().fill(*color).inner_margin(8))
                .show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(egui::RichText::new(msg).color(egui::Color32::WHITE).strong());
                });
            });
        }

        let bottom_frame = egui::Frame::default()
            .fill(ctx.style().visuals.window_fill)
            .inner_margin(egui::Margin::symmetric(12, 6));

        // Status bar bottom
        egui::TopBottomPanel::bottom("status_bar")
            .frame(bottom_frame)
            .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("Notes totales: {}", self.state.notes.len())).small());
                ui.separator();
                ui.label(egui::RichText::new(match self.state.backend {
                    Backend::Json => "Local JSON",
                    Backend::Sqlite => "Serveur SQLite",
                }).small());
            });
        });

        let side_frame = egui::Frame::default()
            .fill(if self.dark_mode { egui::Color32::from_gray(30) } else { egui::Color32::from_gray(245) })
            .inner_margin(12);

        // Sidebar
        egui::SidePanel::left("sidebar")
            .frame(side_frame)
            .resizable(true)
            .min_width(260.0)
            .show(ctx, |ui| {
            
            ui.add_space(4.0);
            let btn = egui::Button::new(egui::RichText::new("Nouvelle Note (Ctrl+N)").size(15.0).strong())
                .fill(ui.visuals().selection.bg_fill)
                .corner_radius(6)
                .min_size(egui::vec2(ui.available_width(), 36.0));
                
            if ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.clear_editor();
            }
            
            ui.add_space(16.0);
            
            ui.label(egui::RichText::new("Rechercher").strong());
            ui.add(egui::TextEdit::singleline(&mut self.state.filter).hint_text("Mots-clés...").margin(egui::Margin::same(6)));
            
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Filtrer par tag").strong());
            ui.add(egui::TextEdit::singleline(&mut self.state.tag_filter).hint_text("Tag...").margin(egui::Margin::same(6)));

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(8.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                let filtered = self.state.notes_filtrees();
                if filtered.is_empty() {
                    ui.label("Aucune note.");
                } else {
                    for note in filtered {
                        let selected = self.edit_id.as_ref() == Some(&note.id);
                        
                        let fill_color = if selected {
                            ui.visuals().selection.bg_fill
                        } else {
                            ui.visuals().faint_bg_color
                        };

                        let frame = egui::Frame::default()
                            .inner_margin(egui::Margin::same(8))
                            .corner_radius(6)
                            .fill(fill_color);

                        let response = frame.show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(egui::RichText::new(&note.title).strong().size(15.0));

                            let content_preview = if note.content.len() > 30 {
                                format!("{}...", &note.content[..30])
                            } else {
                                note.content.clone()
                            };

                            let date_str = note.updated_at.format("%d/%m %H:%M").to_string();
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(date_str).small().color(egui::Color32::DARK_GRAY));
                                ui.label(egui::RichText::new(content_preview).small().weak());
                            });

                            if !note.tags.is_empty() {
                                ui.add_space(2.0);
                                ui.horizontal_wrapped(|ui| {
                                    for tag in &note.tags {
                                        ui.add(egui::Label::new(
                                            egui::RichText::new(format!(" {} ", tag.0)).small()
                                        ).truncate());
                                    }
                                });
                            }
                        }).response;

                        let interact = ui.interact(response.rect, response.id, egui::Sense::click());
                        if interact.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }

                        if interact.clicked() {
                            self.select_note(&note);
                        }

                        ui.add_space(4.0);
                    }
                }
            });
        });

        // Dashboard Stats Window
        if self.show_stats {
            egui::Window::new("Statistiques")
                .open(&mut self.show_stats)
                .show(ctx, |ui| {
                    let total = self.state.notes.len();
                    ui.label(format!("Total: {} notes", total));
                    
                    let mut unique_tags = HashSet::new();
                    let mut latest_update = None;
                    for note in &self.state.notes {
                        for t in &note.tags {
                            unique_tags.insert(t.0.clone());
                        }
                        if latest_update.is_none() || note.updated_at > latest_update.unwrap() {
                            latest_update = Some(note.updated_at);
                        }
                    }

                    ui.label(format!("Tags uniques: {}", unique_tags.len()));
                    
                    if let Some(date) = latest_update {
                        ui.label(format!("Dernière modification: {}", date.format("%Y-%m-%d %H:%M:%S")));
                    }
                });
        }

        let central_frame = egui::Frame::default()
            .fill(ctx.style().visuals.panel_fill)
            .inner_margin(24);

        // Central Panel (Editor)
        egui::CentralPanel::default().frame(central_frame).show(ctx, |ui| {
            let header_text = if self.edit_id.is_some() {
                "Édition de la note"
            } else {
                "Nouvelle note"
            };
            ui.label(egui::RichText::new(header_text).heading().strong().size(24.0));
            ui.add_space(16.0);

            ui.add(egui::TextEdit::singleline(&mut self.title)
                .hint_text("Titre de la note...")
                .font(egui::TextStyle::Heading)
                .margin(egui::Margin::symmetric(10, 10))
                .desired_width(f32::INFINITY)
            );
            
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Tags").strong());
                ui.add(egui::TextEdit::singleline(&mut self.tags_string)
                    .hint_text("tag1, tag2, tag3")
                    .margin(egui::Margin::symmetric(8, 6))
                    .desired_width(ui.available_width())
                );
            });
            
            ui.add_space(12.0);

            let text_edit_frame = egui::Frame::default()
                .inner_margin(egui::Margin::same(2))
                .corner_radius(6)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke);

            let mut remaining_height = ui.available_height() - 50.0;
            if remaining_height < 100.0 {
                remaining_height = 200.0;
            }

            text_edit_frame.show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.content)
                            .hint_text("Commencez à écrire votre incroyable note ici...")
                            .desired_width(f32::INFINITY)
                            .min_size(egui::vec2(ui.available_width(), remaining_height))
                            .margin(egui::Margin::same(12))
                            .frame(false)
                    );
                });
            });

            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let save_btn = egui::Button::new(egui::RichText::new("Sauvegarder (Ctrl+S)").strong())
                    .fill(egui::Color32::from_rgb(46, 204, 113))
                    .corner_radius(6)
                    .min_size(egui::vec2(150.0, 36.0));
                
                if ui.add(save_btn).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.save_note();
                }

                if let Some(id) = self.edit_id.clone() {
                    ui.add_space(16.0);
                    let del_btn = egui::Button::new(egui::RichText::new("Supprimer").strong().color(egui::Color32::WHITE))
                        .fill(egui::Color32::from_rgb(231, 76, 60))
                        .corner_radius(6)
                        .min_size(egui::vec2(120.0, 36.0));

                    if ui.add(del_btn).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.delete_note(id);
                    }
                }
            });
        });
    }
}