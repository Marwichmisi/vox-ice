//! eframe App implementation: orchestration, side and central panels.

use super::*;

impl VoxIceApp {
    pub(super) fn render_current_frame(
        &self,
        model: &Model,
        size: u32,
        seed: u64,
    ) -> vox_render::Frame {
        let cam = vox_render::raycast::frame_camera(model, 45.0, 35.0, 50.0);
        if self.render_pt {
            let opts = vox_render::PtOpts {
                spp: self.render_spp,
                seed: 0xC0FFEE ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15),
                ..Default::default()
            };
            return vox_render::render_path(
                model,
                &self.doc.palette,
                &self.doc.materials,
                &cam,
                size,
                size,
                &opts,
            );
        }
        match self.render_shape {
            RenderShape::Cube => vox_render::render_model(
                model,
                &self.doc.palette,
                &cam,
                size,
                size,
                &vox_render::raycast::RenderOpts {
                    ambient: self.prefs.ambient,
                    ..Default::default()
                },
            ),
            RenderShape::Lego => {
                let opts = vox_render::raycast::RenderOpts {
                    cell_inset: 0.12,
                    ..Default::default()
                };
                vox_render::render_model(model, &self.doc.palette, &cam, size, size, &opts)
            }
            RenderShape::MarchingCubes => {
                let mopts = vox_formats::mesh::MeshOptions {
                    y_up: false,
                    ..Default::default()
                };
                let mesh = vox_formats::mc::marching_cubes(model, &self.doc.palette, &mopts);
                vox_render::raster::render_mesh(
                    &mesh.verts,
                    &mesh.faces,
                    &cam,
                    size,
                    size,
                    [-0.45, -0.35, 0.82],
                    0.3,
                )
            }
            RenderShape::Sphere => vox_render::sdf::render_sdf(
                model,
                &self.doc.palette,
                &cam,
                size,
                size,
                &vox_render::raycast::RenderOpts {
                    ambient: self.prefs.ambient,
                    ..Default::default()
                },
                vox_render::sdf::SdfShape::Sphere,
            ),
            RenderShape::Cylinder => vox_render::sdf::render_sdf(
                model,
                &self.doc.palette,
                &cam,
                size,
                size,
                &vox_render::raycast::RenderOpts {
                    ambient: self.prefs.ambient,
                    ..Default::default()
                },
                vox_render::sdf::SdfShape::Cylinder,
            ),
        }
    }

    pub(super) fn save_frame_png(
        &mut self,
        frame: &vox_render::Frame,
        path: &std::path::Path,
        label: &str,
    ) {
        let Some(img) = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
        else {
            self.status = "snap: frame size mismatch".into();
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match img.save(path) {
            Ok(()) => self.status = format!("{label}: wrote {}", path.display()),
            Err(e) => self.status = format!("{label} failed: {e}"),
        }
    }
}

impl eframe::App for VoxIceApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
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
        if let Some(p) = dropped.first() {
            self.load_from(p);
        }
        self.load_icons(ui.ctx());
        self.sync_from_selection();
        // Animation playback advance (UI-time only; core stays deterministic).
        let anim_count = vox_core::scene::parse_scene(&self.doc.raw_chunks)
            .map(|g| vox_core::world::animation_models(&g).len())
            .unwrap_or(0);
        if self.anim_playing && anim_count > 0 {
            let now = std::time::Instant::now();
            if self
                .last_anim
                .map(|t| now.duration_since(t).as_millis() >= 120)
                .unwrap_or(true)
            {
                self.anim_frame = (self.anim_frame + 1) % anim_count;
                self.last_anim = Some(now);
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(120));
        }
        // Autosave every 60 s when dirty (P-05 crash recovery).
        if self.doc.revision != self.last_saved_revision {
            let now = std::time::Instant::now();
            let due = self
                .last_autosave
                .map(|t| now.duration_since(t).as_secs() >= 60)
                .unwrap_or(true);
            if due {
                let target = self
                    .current_path
                    .as_ref()
                    .and_then(|p| p.parent().map(|d| d.join("autosave.vox")))
                    .unwrap_or_else(|| PathBuf::from("autosave.vox"));
                if let Some(bytes) = self.doc_bytes_for(&target) {
                    if std::fs::write(&target, bytes).is_ok() {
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
        // Global shortcuts (parity with hotkey.txt contexts).
        if !editing_text && self.remap_target.is_none() {
            let (ctrl, key_z, key_y, key_s, key_f2) = ui.ctx().input(|i| {
                (
                    i.modifiers.ctrl,
                    i.key_pressed(egui::Key::Z),
                    i.key_pressed(egui::Key::Y),
                    i.key_pressed(egui::Key::S),
                    i.key_pressed(egui::Key::F2),
                )
            });
            if key_f2 {
                self.mode = if self.mode == Mode::Model {
                    Mode::Render
                } else {
                    Mode::Model
                };
            }
            if ctrl && key_y {
                if self.journal.redo(&mut self.doc) {
                    self.status = "redo".into();
                }
            } else if ctrl && key_z {
                let shift = ui.ctx().input(|i| i.modifiers.shift);
                let ok = if shift {
                    self.journal.redo(&mut self.doc)
                } else {
                    self.journal.undo(&mut self.doc)
                };
                if ok {
                    self.status = if shift { "redo".into() } else { "undo".into() };
                }
            }
            if ctrl && key_s {
                if let Some(p) = self.current_path.clone() {
                    self.save_to_path(&p);
                } else if !self.path_text.is_empty() {
                    let p = PathBuf::from(&self.path_text);
                    self.save_to_path(&p);
                }
            }
            if ctrl {
                let (kc, kv, kx) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(egui::Key::C),
                        i.key_pressed(egui::Key::V),
                        i.key_pressed(egui::Key::X),
                    )
                });
                if kc {
                    self.copy_selection();
                } else if kv {
                    self.paste_clipboard();
                } else if kx {
                    self.cut_selection();
                }
            }
            // Tool keys T/R/G and palette stepping 1/2 (model context).
            let (b_attach, b_erase, b_paint) = (
                self.key_for("attach", egui::Key::T),
                self.key_for("erase", egui::Key::R),
                self.key_for("paint", egui::Key::G),
            );
            let (kt, kr, kg, k1, k2) = ui.ctx().input(|i| {
                (
                    i.key_pressed(b_attach),
                    i.key_pressed(b_erase),
                    i.key_pressed(b_paint),
                    i.key_pressed(egui::Key::Num1),
                    i.key_pressed(egui::Key::Num2),
                )
            });
            if kt {
                self.tool = Tool::Attach;
            } else if kr {
                self.tool = Tool::Erase;
            } else if kg {
                self.tool = Tool::Paint;
            } else if k1 {
                self.selected = self.selected.wrapping_sub(1).max(1);
            } else if k2 {
                self.selected = self.selected.saturating_add(1);
            }
            // Brush modes (hotkey parity): V vox, F face, B box, L geo-line, N region select.
            let (b_vox, b_face, b_box, b_geo, b_select) = (
                self.key_for("vox", egui::Key::V),
                self.key_for("face", egui::Key::F),
                self.key_for("box", egui::Key::B),
                self.key_for("geo", egui::Key::L),
                self.key_for("select", egui::Key::N),
            );
            let (kv, kf, kb, kl, kn, k7, k8) = ui.ctx().input(|i| {
                (
                    i.key_pressed(b_vox),
                    i.key_pressed(b_face),
                    i.key_pressed(b_box),
                    i.key_pressed(b_geo),
                    i.key_pressed(b_select),
                    i.key_pressed(egui::Key::Num7),
                    i.key_pressed(egui::Key::Num8),
                )
            });
            if kv {
                self.brush_mode = BrushMode::Vox;
            } else if kf {
                self.brush_mode = BrushMode::Face;
            } else if kb {
                self.brush_mode = BrushMode::Box;
            } else if kl {
                self.brush_mode = BrushMode::GeoLine;
            } else if kn {
                self.brush_mode = BrushMode::Select;
            }
            let (k5, ctrl5) = ui
                .ctx()
                .input(|i| (i.key_pressed(egui::Key::Num5), i.modifiers.ctrl));
            if k5 && ctrl5 {
                self.camera.azimuth_deg = -90.0;
                self.camera.elevation_deg = 0.0;
                self.status = "cam face (front)".into();
            } else if k5 {
                self.camera.target_offset = [0.0; 3];
                self.camera.zoom = 1.0;
                self.status = "cam focus".into();
            }
            if k7 {
                self.cam_slots[self.cam_slot] = Some(self.camera);
                self.status = format!("camera saved to slot {}", self.cam_slot);
            } else if k8 {
                if let Some(cam) = self.cam_slots[self.cam_slot] {
                    self.camera = cam;
                    self.status = format!("camera loaded from slot {}", self.cam_slot);
                }
            }
            // World editor: arrows / PageUp / PageDown nudge the
            // selected transform by one voxel (reference keys).
            if self.world_mode {
                if let Some(id) = self.selected_node {
                    let (ka_l, ka_r, ka_u, ka_d, kpu, kpd) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::ArrowLeft),
                            i.key_pressed(egui::Key::ArrowRight),
                            i.key_pressed(egui::Key::ArrowUp),
                            i.key_pressed(egui::Key::ArrowDown),
                            i.key_pressed(egui::Key::PageUp),
                            i.key_pressed(egui::Key::PageDown),
                        )
                    });
                    let delta = if ka_l {
                        [-1, 0, 0]
                    } else if ka_r {
                        [1, 0, 0]
                    } else if ka_u {
                        [0, 1, 0]
                    } else if ka_d {
                        [0, -1, 0]
                    } else if kpu {
                        [0, 0, 1]
                    } else if kpd {
                        [0, 0, -1]
                    } else {
                        [0, 0, 0]
                    };
                    if delta != [0, 0, 0] {
                        self.apply_scene_op("Nudge object", |g| {
                            vox_core::world::move_transform(g, id, delta)
                        });
                    }
                }
            }
        }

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
                ui.label("Path:");
                ui.add(egui::TextEdit::singleline(&mut self.path_text).desired_width(320.0));
                if self.icon_button(ui, 0, &self.tr("Open")).clicked() {
                    let p = PathBuf::from(&self.path_text);
                    self.load_from(&p);
                }
                if self.icon_button(ui, 1, &self.tr("Save")).clicked() {
                    let p = self
                        .current_path
                        .clone()
                        .unwrap_or_else(|| PathBuf::from(&self.path_text));
                    self.save_to_path(&p);
                }
                if self.icon_button(ui, 2, &self.tr("New")).clicked() {
                    let _ = std::fs::remove_file("autosave.vox");
                    *self = Self::default();
                    self.status = "new document".into();
                }
                if ui.button("Duplicate").clicked() {
                    let src = self
                        .current_path
                        .clone()
                        .unwrap_or_else(|| PathBuf::from(&self.path_text));
                    let stem = src
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "project".into());
                    let ext = src
                        .extension()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "vox".into());
                    let copy = src.with_file_name(format!("{stem}-copy.{ext}"));
                    match self.doc_bytes_for(&copy) {
                        Some(bytes) => match std::fs::write(&copy, &bytes) {
                            Ok(()) => self.status = format!("duplicated -> {}", copy.display()),
                            Err(e) => self.status = format!("duplicate failed: {e}"),
                        },
                        None => self.status = "duplicate: set a .vox/.ice path first".into(),
                    }
                }
                if ui.button("Delete File").clicked() {
                    match &self.current_path {
                        Some(p) => {
                            let trash = std::path::PathBuf::from(".trash");
                            let _ = std::fs::create_dir_all(&trash);
                            let dest = trash.join(p.file_name().unwrap_or_default());
                            match std::fs::rename(p, &dest) {
                                Ok(()) => {
                                    self.status = format!("moved {} to trash", p.display());
                                    self.current_path = None;
                                }
                                Err(e) => self.status = format!("delete failed: {e}"),
                            }
                        }
                        None => self.status = "delete: no file open".into(),
                    }
                }
                ui.separator();
                if self.icon_button(ui, 3, &self.tr("Undo")).clicked()
                    && self.journal.undo(&mut self.doc)
                {
                    self.status = "undo".into();
                }
                if self.icon_button(ui, 4, &self.tr("Redo")).clicked()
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
                    ui.label(">");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.console_text)
                            .desired_width(560.0)
                            .hint_text(
                                "console [F1] — type help, Enter to run, arrows for history",
                            ),
                    );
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
