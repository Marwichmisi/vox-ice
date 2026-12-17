//! eframe App implementation: orchestration, side and central panels.

use super::*;

/// Drag-&-drop routing (P-03): project files open directly in model
/// mode; model files become the active pattern (and are placed in
/// world mode). Pure helper so the routing table is unit-testable
/// without an egui drop event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DropAction {
    /// Open as the current project (model mode `.vox`/`.ice`).
    OpenProject,
    /// Load as pattern; `place` also adds a scene object (world mode).
    LoadPattern { place: bool },
    /// Unsupported extension.
    Ignore,
}

pub(super) fn classify_drop(ext: &str, world_mode: bool) -> DropAction {
    let ext = ext.to_lowercase();
    match ext.as_str() {
        "vox" | "ice" if !world_mode => DropAction::OpenProject,
        "vox" | "ice" | "obj" | "png" | "jpg" | "jpeg" | "qb" | "xraw" | "slab" => {
            DropAction::LoadPattern { place: world_mode }
        }
        _ => DropAction::Ignore,
    }
}

impl eframe::App for VoxIceApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Track hover pointer for drop placement (events carry none).
        self.last_pointer_pos = ui.ctx().input(|i| i.pointer.hover_pos());
        // Drag & drop files.
        let dropped: Vec<PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| {
                    let p = f.path();
                    (!p.as_os_str().is_empty()).then(|| p.to_path_buf())
                })
                .collect()
        });
        for p in &dropped {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            match classify_drop(&ext, self.world_mode) {
                DropAction::OpenProject => {
                    self.load_from(p);
                    break;
                }
                DropAction::LoadPattern { .. } => {
                    // Model drop: load as pattern; in world mode
                    // also place it into the scene (reference
                    // pattern preview drag & drop).
                    self.pattern_path = p.display().to_string();
                    let before = self.pattern_model;
                    self.load_pattern_file_from(p);
                    if self.world_mode && self.pattern_model != before {
                        let mid = self.pattern_model as i32;
                        let layer = self.selected_layer;
                        // egui drop events carry no pointer position:
                        // place at the last hover point's ground cell
                        // (inside the viewport), else its centre,
                        // else the origin.
                        let trans = self
                            .last_central_rect
                            .and_then(|r| {
                                let pos = self
                                    .last_pointer_pos
                                    .filter(|p| r.contains(*p))
                                    .unwrap_or_else(|| r.center());
                                self.ray_at(r, pos)
                            })
                            .and_then(|(o, d)| Self::ground_point(o, d))
                            .unwrap_or([0, 0, 0]);
                        self.apply_scene_op("Drop model into scene", |gr| {
                            vox_core::world::add_object(gr, mid, layer, trans) >= 0
                        });
                    }
                }
                DropAction::Ignore => {
                    self.status = format!("drop ignored: unsupported .{ext}");
                }
            }
        }
        self.drain_window_snap();
        self.drain_screen_pick(ui.ctx());
        if let Some(f) = self.denoise_pending.take() {
            // Before/after pair (R-08): build the "before" texture
            // alongside the drained "after" frame.
            if let Some(before) = self.denoise_before.clone() {
                let bimg = egui::ColorImage::from_rgba_unmultiplied(
                    [before.width as usize, before.height as usize],
                    &before.rgba,
                );
                self.denoise_before_tex = Some(ui.ctx().load_texture(
                    "denoise-before",
                    bimg,
                    egui::TextureOptions::default(),
                ));
            }
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [f.width as usize, f.height as usize],
                &f.rgba,
            );
            self.render_tex = Some(ui.ctx().load_texture(
                "render",
                img,
                egui::TextureOptions::default(),
            ));
        }
        self.load_icons(ui.ctx());
        self.sync_from_selection();
        // Animation playback advance (UI-time only; core stays deterministic).
        let (anim_count, anim_loop) = vox_core::scene::parse_scene(&self.doc.raw_chunks)
            .map(|g| {
                let count = vox_core::world::animation_models(&g).len();
                let looping = g.nodes.iter().any(|n| {
                    matches!(n, vox_core::scene::Node::Shape { attrs, .. } if vox_core::scene::dict_get(attrs, "_loop") == Some("1"))
                });
                (count, looping)
            })
            .unwrap_or((0, true));
        if self.anim_playing && anim_count > 0 {
            let interval_ms = (120.0 / self.anim_speed.max(0.05)) as u128;
            let (lo, hi) = self
                .anim_range
                .map(|(a, b)| (a.min(anim_count - 1), b.min(anim_count - 1)))
                .unwrap_or((0, anim_count - 1));
            let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
            if self.anim_frame < lo || self.anim_frame > hi {
                self.anim_frame = lo;
            }
            let now = std::time::Instant::now();
            if self
                .last_anim
                .map(|t| now.duration_since(t).as_millis() >= interval_ms)
                .unwrap_or(true)
            {
                if self.anim_frame >= hi && !anim_loop {
                    // _loop = 0: playback stops at the last frame.
                    self.anim_playing = false;
                } else {
                    self.anim_frame = if self.anim_frame >= hi {
                        lo
                    } else {
                        self.anim_frame + 1
                    };
                }
                self.last_anim = Some(now);
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(interval_ms as u64));
        }
        // Autosave every 60 s when dirty (P-05 crash recovery).
        if self.doc.revision != self.last_saved_revision {
            let now = std::time::Instant::now();
            let due = self
                .last_autosave
                .map(|t| now.duration_since(t).as_secs() >= 60)
                .unwrap_or(true);
            if due {
                let target = self.autosave_path();
                if let Some(bytes) = self.doc_bytes_for(&target) {
                    if super::project::write_autosave(&bytes, &target) {
                        self.last_autosave = Some(now);
                    }
                }
            }
        }

        if ui.ctx().input(|i| i.key_pressed(egui::Key::F1)) {
            self.console_visible = !self.console_visible;
            self.console_focus_next = self.console_visible;
        }
        // Hotkey remap capture: next pressed key binds the target action.
        if let Some(action) = self.remap_target.clone() {
            let pressed = ui.ctx().input(|i| {
                i.events.iter().find_map(|e| {
                    if let egui::Event::Key {
                        key, pressed: true, ..
                    } = e
                    {
                        Some(*key)
                    } else {
                        None
                    }
                })
            });
            if let Some(k) = pressed {
                if k == egui::Key::Escape {
                    self.remap_target = None;
                    self.status = "hotkey remap cancelled".into();
                } else {
                    let name = key_name_of(k);
                    self.hotkeys.insert(action.clone(), name.clone());
                    let _ = prefs::save_hotkeys(&self.hotkeys);
                    self.remap_target = None;
                    self.status = format!("hotkey {action} = {name}");
                }
            }
        }
        let editing_text = ui.ctx().text_edit_focused();
        self.handle_shortcuts(ui, anim_count, editing_text);

        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Vox Ice");
                if ui
                    .selectable_label(self.mode == Mode::Model, "Model [F2]")
                    .clicked()
                {
                    self.mode = Mode::Model;
                }
                if ui
                    .selectable_label(self.mode == Mode::Render, "Render")
                    .clicked()
                {
                    self.mode = Mode::Render;
                }
                ui.separator();
                ui.label(tr_key(&self.dict, "Path:"));
                ui.add(egui::TextEdit::singleline(&mut self.path_text).desired_width(320.0));
                if self
                    .icon_button(ui, 0, &tr_key(&self.dict, "Open"))
                    .clicked()
                {
                    let p = PathBuf::from(&self.path_text);
                    if p.is_file() {
                        self.load_from(&p);
                    } else {
                        self.open_dialog();
                    }
                }
                if self
                    .icon_button(ui, 1, &tr_key(&self.dict, "Save"))
                    .clicked()
                {
                    let p = self
                        .current_path
                        .clone()
                        .unwrap_or_else(|| PathBuf::from(&self.path_text));
                    self.save_to_path(&p);
                }
                if self
                    .icon_button(ui, 2, &tr_key(&self.dict, "New"))
                    .clicked()
                {
                    self.new_project();
                }
                if ui.button(tr_key(&self.dict, "Duplicate")).clicked() {
                    self.duplicate_project();
                }
                if ui.button(tr_key(&self.dict, "Delete File")).clicked() {
                    match &self.current_path {
                        Some(p) => {
                            let trash = std::path::PathBuf::from(".trash");
                            let _ = std::fs::create_dir_all(&trash);
                            let dest = trash.join(p.file_name().unwrap_or_default());
                            match std::fs::rename(p, &dest) {
                                Ok(()) => {
                                    let msg = format!("moved {} to trash", p.display());
                                    self.new_project();
                                    self.status = msg;
                                }
                                Err(e) => self.status = format!("delete failed: {e}"),
                            }
                        }
                        None => self.status = "delete: no file open".into(),
                    }
                }
                ui.separator();
                if self
                    .icon_button(ui, 3, &tr_key(&self.dict, "Undo"))
                    .clicked()
                    && self.journal.undo(&mut self.doc)
                {
                    self.status = "undo".into();
                }
                if self
                    .icon_button(ui, 4, &tr_key(&self.dict, "Redo"))
                    .clicked()
                    && self.journal.redo(&mut self.doc)
                {
                    self.status = "redo".into();
                }
            });
        });

        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(format!(
                "{} · {} voxels · revision {} · model size {:?}",
                self.status,
                self.doc.voxel_total(),
                self.doc.revision,
                self.doc.models.first().map(|m| m.size()).unwrap_or([0; 3])
            ));
        });

        if self.console_visible {
            egui::Panel::bottom("console").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr_key(&self.dict, ">"));
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.console_text)
                            .desired_width(560.0)
                            .hint_text(
                                "console [F1] — type help, Enter to run, arrows for history",
                            ),
                    );
                    // Reference console line limit: 512 characters.
                    if self.console_text.chars().count() > 512 {
                        let cut = self
                            .console_text
                            .char_indices()
                            .nth(512)
                            .map(|(i, _)| i)
                            .unwrap_or(self.console_text.len());
                        self.console_text.truncate(cut);
                    }
                    if self.console_focus_next {
                        resp.request_focus();
                        self.console_focus_next = false;
                    }
                    if resp.has_focus() {
                        let (up, down) = ui.ctx().input(|i| {
                            (
                                i.key_pressed(egui::Key::ArrowUp),
                                i.key_pressed(egui::Key::ArrowDown),
                            )
                        });
                        if up && !self.console_history.is_empty() {
                            let n = self.console_history.len();
                            let idx = self
                                .console_history
                                .iter()
                                .position(|h| h == &self.console_text)
                                .map(|p| p.saturating_sub(1))
                                .unwrap_or(n - 1);
                            self.console_text = self.console_history[idx].clone();
                        } else if down && !self.console_history.is_empty() {
                            match self
                                .console_history
                                .iter()
                                .position(|h| h == &self.console_text)
                            {
                                Some(p) if p + 1 < self.console_history.len() => {
                                    self.console_text = self.console_history[p + 1].clone();
                                }
                                _ => self.console_text.clear(),
                            }
                        }
                    }
                    if resp.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                        let line = std::mem::take(&mut self.console_text);
                        if !line.trim().is_empty() {
                            self.console_history.push(line.clone());
                            self.exec_console(&line);
                        }
                        ui.ctx().memory_mut(|m| m.request_focus(resp.id));
                    }
                });
            });
        }

        egui::Panel::right("side")
            .default_size(250.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.side_panel_top(ui);
                    self.side_panel_scene(ui);
                    self.side_panel_bottom(ui);
                });
            });

        self.central_panel(ui, anim_count, editing_text);
    }
}
