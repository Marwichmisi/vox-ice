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
                ground: self.pt_ground,
                sun_enabled: self.pt_sun,
                transparent_bg: self.pt_transparent,
                ..Default::default()
            };
            let mut frame = vox_render::render_path(
                model,
                &self.doc.palette,
                &self.doc.materials,
                &cam,
                size,
                size,
                &opts,
            );
            if self.pt_edge {
                edge_darken(&mut frame);
            }
            return frame;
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
        self.drain_window_snap();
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
            // Project keys (hotkey.txt global): Ctrl+O open,
            // Ctrl+S save, Ctrl+Shift+S save-as, Ctrl+P new,
            // Ctrl+Shift+P duplicate project.
            let key_o = ui.ctx().input(|i| i.key_pressed(egui::Key::O));
            let key_p = ui.ctx().input(|i| i.key_pressed(egui::Key::P));
            let shift_now = ui.ctx().input(|i| i.modifiers.shift);
            if ctrl && key_o && !shift_now {
                self.open_dialog();
            }
            if ctrl && key_p {
                if shift_now {
                    self.duplicate_project();
                } else {
                    self.new_project();
                }
            }
            if ctrl && key_s {
                if shift_now {
                    self.save_as_dialog();
                } else if let Some(p) = self.current_path.clone() {
                    self.save_to_path(&p);
                } else if !self.path_text.is_empty() {
                    let p = PathBuf::from(&self.path_text);
                    self.save_to_path(&p);
                } else {
                    self.save_as_dialog();
                }
            }
            // F12 `reset`: camera back to the default view.
            if ui.ctx().input(|i| i.key_pressed(egui::Key::F12)) {
                self.camera = crate::camera::OrbitCamera::default();
                self.status = "camera reset".into();
            }
            // Ctrl+PLUS/MINUS `ui inc`: interface scale ±0.125.
            if ctrl {
                let (kplus, kminus) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(egui::Key::Plus),
                        i.key_pressed(egui::Key::Minus),
                    )
                });
                if kplus || kminus {
                    let d = if kplus { 0.125 } else { -0.125 };
                    self.prefs.ui_scale = (self.prefs.ui_scale + d).clamp(0.5, 2.5);
                    ui.ctx().set_pixels_per_point(self.prefs.ui_scale);
                    self.status = format!("ui scale {:.3}", self.prefs.ui_scale);
                }
            }
            // Animation stepping (hotkey.txt global): ','/'.' step
            // time, Ctrl+','/'.' step keyframes, Ctrl+Shift first/last.
            {
                let (kcomma, kperiod) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(egui::Key::Comma),
                        i.key_pressed(egui::Key::Period),
                    )
                });
                if (kcomma || kperiod) && anim_count > 0 {
                    let dir: i32 = if kperiod { 1 } else { -1 };
                    if ctrl && shift_now {
                        self.anim_frame = if dir > 0 { anim_count - 1 } else { 0 };
                    } else if ctrl {
                        let frames: Vec<usize> = {
                            let mut v: Vec<usize> =
                                vox_core::scene::parse_scene(&self.doc.raw_chunks)
                                    .map(|g| {
                                        g.nodes
                                            .iter()
                                            .filter_map(|n| match n {
                                                vox_core::scene::Node::Shape { models, .. } => {
                                                    models.first().and_then(|(m, attrs)| {
                                                        attrs
                                                            .iter()
                                                            .find(|(k, _)| k == "_f")
                                                            .and_then(|(_, v)| {
                                                                v.parse::<usize>().ok()
                                                            })
                                                            .map(|f| (f, *m as usize))
                                                    })
                                                }
                                                _ => None,
                                            })
                                            .collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default()
                                    .into_iter()
                                    .map(|(f, _)| f)
                                    .collect();
                            v.sort_unstable();
                            v.dedup();
                            v
                        };
                        if !frames.is_empty() {
                            let pos = frames
                                .iter()
                                .position(|f| *f >= self.anim_frame)
                                .unwrap_or(frames.len() - 1);
                            let idx = if dir > 0 {
                                (pos + 1).min(frames.len() - 1)
                            } else {
                                pos.saturating_sub(1)
                            };
                            self.anim_frame = frames[idx];
                        }
                    } else {
                        self.anim_frame =
                            ((self.anim_frame as i32 + dir).rem_euclid(anim_count as i32)) as usize;
                    }
                    self.status = format!("anim frame {}/{anim_count}", self.anim_frame + 1);
                }
            }
            if ctrl {
                let (kc, kv, kx, kr) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(egui::Key::C),
                        i.key_pressed(egui::Key::V),
                        i.key_pressed(egui::Key::X),
                        i.key_pressed(egui::Key::R),
                    )
                });
                if self.mode == Mode::Render {
                    // Renderer context: material clipboard.
                    if kc {
                        self.material_copy();
                    } else if kv {
                        self.material_paste();
                    } else if kr {
                        self.material_reset();
                    }
                } else if self.world_mode {
                    // World-editor context: object clipboard.
                    if kc {
                        self.world_copy_object(!shift_now);
                    } else if kv {
                        self.world_paste_object();
                    } else if kx {
                        self.world_cut_object();
                    }
                } else {
                    // Model-editor context: voxel clipboard.
                    if kc {
                        self.copy_selection();
                    } else if kv {
                        self.paste_clipboard();
                    } else if kx {
                        self.cut_selection();
                    }
                }
            }
            // Palette stepping (hotkey.txt global): '1' = index -1,
            // '2' = index -2. Ctrl+1/2/3 toggle mirror planes
            // (supplemental, no reference binding conflicts here).
            let (k1, k2, k3) = ui.ctx().input(|i| {
                (
                    i.key_pressed(egui::Key::Num1),
                    i.key_pressed(egui::Key::Num2),
                    i.key_pressed(egui::Key::Num3),
                )
            });
            if ctrl {
                if k1 {
                    self.mirror_x = !self.mirror_x;
                    self.status = format!("mirror X {}", self.mirror_x);
                } else if k2 {
                    self.mirror_y = !self.mirror_y;
                    self.status = format!("mirror Y {}", self.mirror_y);
                } else if k3 {
                    self.mirror_z = !self.mirror_z;
                    self.status = format!("mirror Z {}", self.mirror_z);
                }
            } else {
                // Model-editor context only (world G is ground).
                let (b_attach, b_erase, b_paint) = (
                    self.key_for("attach", egui::Key::T),
                    self.key_for("erase", egui::Key::R),
                    self.key_for("paint", egui::Key::G),
                );
                let (kt, kr, kg) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(b_attach),
                        i.key_pressed(b_erase),
                        i.key_pressed(b_paint),
                    )
                });
                if !self.world_mode {
                    if kt {
                        self.tool = Tool::Attach;
                    } else if kr {
                        self.tool = Tool::Erase;
                    } else if kg {
                        self.tool = Tool::Paint;
                    }
                }
                if k1 {
                    self.selected = self.selected.saturating_sub(1).max(1);
                } else if k2 {
                    self.selected = self.selected.saturating_sub(2).max(1);
                }
            }
            // Brush modes + selection/edit keys (model-editor context).
            if self.mode == Mode::Model && !self.world_mode {
                let (b_vox, b_face, b_box, b_geo, b_select) = (
                    self.key_for("vox", egui::Key::V),
                    self.key_for("face", egui::Key::F),
                    self.key_for("box", egui::Key::B),
                    self.key_for("geo", egui::Key::L),
                    self.key_for("select", egui::Key::N),
                );
                let (kv, kf, kb, kl, kc_key, kp_key, km_key, kn_key) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(b_vox),
                        i.key_pressed(b_face),
                        i.key_pressed(b_box),
                        i.key_pressed(b_geo),
                        i.key_pressed(egui::Key::C),
                        i.key_pressed(egui::Key::P),
                        i.key_pressed(egui::Key::M),
                        i.key_pressed(b_select),
                    )
                });
                if !ctrl {
                    if kv {
                        self.brush_mode = BrushMode::Vox;
                    } else if kf {
                        self.brush_mode = BrushMode::Face;
                    } else if kb {
                        self.brush_mode = BrushMode::Box;
                    } else if kl {
                        self.brush_mode = BrushMode::GeoLine;
                    } else if kc_key {
                        self.brush_mode = BrushMode::Code;
                    } else if kp_key {
                        self.brush_mode = BrushMode::Pattern;
                    } else if km_key {
                        self.brush_mode = BrushMode::Marquee;
                    } else if kn_key {
                        self.brush_mode = BrushMode::Select;
                    }
                }
                // Selection keys Ctrl+A/D/I (sel_all/sel_none/sel_inv).
                if ctrl {
                    let (ka, kd, ki) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::A),
                            i.key_pressed(egui::Key::D),
                            i.key_pressed(egui::Key::I),
                        )
                    });
                    if ka || kd || ki {
                        if let Some(model) = self.doc.models.get(self.selection_model) {
                            if kd {
                                self.selection.clear();
                            } else if ka {
                                self.selection = model.voxels().map(|v| (v.x, v.y, v.z)).collect();
                            } else {
                                let all: std::collections::HashSet<(u8, u8, u8)> =
                                    model.voxels().map(|v| (v.x, v.y, v.z)).collect();
                                self.selection = all.difference(&self.selection).copied().collect();
                            }
                            self.status = format!("selected {} voxel(s)", self.selection.len());
                        }
                    }
                }
                // Edit keys U full / I fill / Delete+Backspace zero
                // (reference console commands, reused verbatim).
                if !ctrl {
                    let (ku, ki_key, kdel, kback) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::U),
                            i.key_pressed(egui::Key::I),
                            i.key_pressed(egui::Key::Delete),
                            i.key_pressed(egui::Key::Backspace),
                        )
                    });
                    if ku {
                        self.exec_console("full");
                    } else if ki_key {
                        self.exec_console("fill");
                    } else if kdel || kback {
                        self.exec_console("zero");
                    }
                }
                // Pattern mode keys: -/+ rotate, 0/9 reset-ish,
                // arrows/Page move the stamp offset, Home resets.
                if self.brush_mode == BrushMode::Pattern && !ctrl {
                    let (kminus, kplus, kzero, knine, khome) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::Minus),
                            i.key_pressed(egui::Key::Plus),
                            i.key_pressed(egui::Key::Num0),
                            i.key_pressed(egui::Key::Num9),
                            i.key_pressed(egui::Key::Home),
                        )
                    });
                    if kminus {
                        self.pattern_rot = (self.pattern_rot + 3) % 4;
                    } else if kplus || knine {
                        self.pattern_rot = (self.pattern_rot + 1) % 4;
                    } else if kzero || khome {
                        self.pattern_rot = 0;
                        self.pattern_offset = [0; 3];
                    }
                    let (kal, kar, kau, kad, kapu, kapd) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::ArrowLeft),
                            i.key_pressed(egui::Key::ArrowRight),
                            i.key_pressed(egui::Key::ArrowUp),
                            i.key_pressed(egui::Key::ArrowDown),
                            i.key_pressed(egui::Key::PageUp),
                            i.key_pressed(egui::Key::PageDown),
                        )
                    });
                    if kal {
                        self.pattern_offset[0] -= 1;
                    } else if kar {
                        self.pattern_offset[0] += 1;
                    } else if kau {
                        self.pattern_offset[1] += 1;
                    } else if kad {
                        self.pattern_offset[1] -= 1;
                    } else if kapu {
                        self.pattern_offset[2] += 1;
                    } else if kapd {
                        self.pattern_offset[2] -= 1;
                    }
                } else if !ctrl && self.brush_mode != BrushMode::Pattern {
                    // Brush resize [-/+]: Voxel Size 1..64.
                    let (kminus, kplus) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::Minus),
                            i.key_pressed(egui::Key::Plus),
                        )
                    });
                    if kminus {
                        self.brush_size = self.brush_size.saturating_sub(1).max(1);
                    } else if kplus {
                        self.brush_size = (self.brush_size + 1).min(64);
                    }
                }
                // Display toggles Ctrl+E/G/F/B/W (model view options).
                if ctrl {
                    let (ke, kg2, kf2, kb2, kw) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::E),
                            i.key_pressed(egui::Key::G),
                            i.key_pressed(egui::Key::F),
                            i.key_pressed(egui::Key::B),
                            i.key_pressed(egui::Key::W),
                        )
                    });
                    if ke {
                        self.paint_opts.edges = !self.paint_opts.edges;
                    } else if kg2 {
                        self.paint_opts.grid = !self.paint_opts.grid;
                    } else if kf2 {
                        self.paint_opts.frame = !self.paint_opts.frame;
                    } else if kb2 {
                        self.paint_opts.bg_objects = !self.paint_opts.bg_objects;
                    } else if kw {
                        self.paint_opts.shadow = !self.paint_opts.shadow;
                    }
                }
            }
            let (k5, k6, k7, k8, ctrl_now) = ui.ctx().input(|i| {
                (
                    i.key_pressed(egui::Key::Num5),
                    i.key_pressed(egui::Key::Num6),
                    i.key_pressed(egui::Key::Num7),
                    i.key_pressed(egui::Key::Num8),
                    i.modifiers.ctrl,
                )
            });
            if k5 && ctrl_now {
                self.camera.azimuth_deg = -90.0;
                self.camera.elevation_deg = 0.0;
                self.status = "cam face (front)".into();
            } else if k5 {
                self.camera.target_offset = [0.0; 3];
                self.camera.zoom = 1.0;
                self.status = "cam focus".into();
            }
            if k6 {
                if ctrl_now {
                    self.snap_window(ui.ctx());
                } else {
                    self.snap_scene_png();
                }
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
            // NUMPAD0-9 `set cam_slot N`: egui merges numpad and
            // number-row digits, so 1/2 (index), 5 (focus), 6 (snap)
            // and 7/8 (save/load) keep their bindings; the remaining
            // digits (0/3/4/9) select the slot here, the rest via the
            // camera panel selector.
            if !ctrl_now {
                let slot_key = ui.ctx().input(|i| {
                    [
                        (egui::Key::Num0, 0usize),
                        (egui::Key::Num3, 3),
                        (egui::Key::Num4, 4),
                        (egui::Key::Num9, 9),
                    ]
                    .iter()
                    .find_map(|(k, n)| i.key_pressed(*k).then_some(*n))
                });
                if let Some(n) = slot_key {
                    self.cam_slot = n;
                    self.status = format!("cam slot {n}");
                }
            }
            // World-editor keys (hotkey.txt world-editor context).
            if self.mode == Mode::Model && self.world_mode {
                let (kg_plain, khide, knew, kdel2, kback2, kgroup, ktab) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(egui::Key::G),
                        i.key_pressed(egui::Key::H),
                        i.key_pressed(egui::Key::N),
                        i.key_pressed(egui::Key::Delete),
                        i.key_pressed(egui::Key::Backspace),
                        i.key_pressed(egui::Key::R),
                        i.key_pressed(egui::Key::Tab),
                    )
                });
                if ctrl && khide {
                    self.world_hide_toggle();
                }
                if ctrl && knew {
                    self.new_object();
                }
                if !ctrl && (kdel2 || kback2) {
                    self.world_delete_selected();
                }
                if ctrl && kgroup {
                    if shift_now {
                        self.world_ungroup_selected();
                    } else {
                        self.world_group_selected();
                    }
                }
                if kg_plain && !ctrl {
                    self.world_ground_selected();
                }
                if ktab {
                    if shift_now {
                        self.olevel_leave();
                    } else {
                        self.olevel_enter();
                    }
                }
                if ctrl {
                    let (kda, kdi, kdt) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::A),
                            i.key_pressed(egui::Key::I),
                            i.key_pressed(egui::Key::T),
                        )
                    });
                    if kda {
                        self.osel_all(if shift_now { 1 } else { 0 });
                    } else if kdi {
                        self.osel_inv(if shift_now { 1 } else { 0 });
                    } else if kdt {
                        self.world_ref2obj(if shift_now { 1 } else { 0 });
                    }
                    if ui.ctx().input(|i| i.key_pressed(egui::Key::D)) {
                        self.osel_none();
                    }
                    // Display: Ctrl+E edges, Ctrl+G grid,
                    // Ctrl+B bg-objects, Ctrl+M wireframe.
                    let (ke3, kg3, kb3, km3) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::E),
                            i.key_pressed(egui::Key::G),
                            i.key_pressed(egui::Key::B),
                            i.key_pressed(egui::Key::M),
                        )
                    });
                    if ke3 {
                        self.paint_opts.edges = !self.paint_opts.edges;
                    } else if kg3 {
                        self.paint_opts.grid = !self.paint_opts.grid;
                    } else if kb3 {
                        self.paint_opts.bg_objects = !self.paint_opts.bg_objects;
                    } else if km3 {
                        self.paint_opts.wireframe = !self.paint_opts.wireframe;
                    }
                } else {
                    // Rotate: PLUS = z-1, MINUS = z+1, 9/0 = x -/+.
                    let (kplus2, kminus2, k9, k0) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::Plus),
                            i.key_pressed(egui::Key::Minus),
                            i.key_pressed(egui::Key::Num9),
                            i.key_pressed(egui::Key::Num0),
                        )
                    });
                    if let Some(id) = self.selected_node {
                        if kplus2 {
                            self.apply_scene_op("orot z -1", |g| {
                                vox_core::world::rotate_transform(g, id, 2, -1)
                            });
                        } else if kminus2 {
                            self.apply_scene_op("orot z +1", |g| {
                                vox_core::world::rotate_transform(g, id, 2, 1)
                            });
                        } else if k9 {
                            self.apply_scene_op("orot x -1", |g| {
                                vox_core::world::rotate_transform(g, id, 0, -1)
                            });
                        } else if k0 {
                            self.apply_scene_op("orot x +1", |g| {
                                vox_core::world::rotate_transform(g, id, 0, 1)
                            });
                        }
                    }
                    // World brush modes M/N/P.
                    let (km2, kn2, kp2) = ui.ctx().input(|i| {
                        (
                            i.key_pressed(egui::Key::M),
                            i.key_pressed(egui::Key::N),
                            i.key_pressed(egui::Key::P),
                        )
                    });
                    if km2 {
                        self.world_brush = WorldBrush::Marquee;
                        self.status = "world brush: marquee select".into();
                    } else if kn2 {
                        self.world_brush = WorldBrush::Wrap;
                        self.status = "world brush: wrap".into();
                    } else if kp2 {
                        self.world_brush = WorldBrush::Pattern;
                        self.status = "world brush: pattern".into();
                    }
                }
            }
            // Renderer-context display keys: Ctrl+E edges, Ctrl+G
            // grids, Ctrl+U ground, Ctrl+W shadow, Ctrl+B bg color.
            // (Ground and grids share one PT flag today; see pt.rs.)
            if self.mode == Mode::Render && ctrl {
                let (ke4, kg4, ku4, kw4, kb4) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(egui::Key::E),
                        i.key_pressed(egui::Key::G),
                        i.key_pressed(egui::Key::U),
                        i.key_pressed(egui::Key::W),
                        i.key_pressed(egui::Key::B),
                    )
                });
                if ke4 {
                    self.pt_edge = !self.pt_edge;
                } else if kg4 || ku4 {
                    self.pt_ground = !self.pt_ground;
                } else if kw4 {
                    self.pt_sun = !self.pt_sun;
                } else if kb4 {
                    self.pt_transparent = !self.pt_transparent;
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
                    if p.is_file() {
                        self.load_from(&p);
                    } else {
                        self.open_dialog();
                    }
                }
                if self.icon_button(ui, 1, &self.tr("Save")).clicked() {
                    let p = self
                        .current_path
                        .clone()
                        .unwrap_or_else(|| PathBuf::from(&self.path_text));
                    self.save_to_path(&p);
                }
                if self.icon_button(ui, 2, &self.tr("New")).clicked() {
                    self.new_project();
                }
                if ui.button("Duplicate").clicked() {
                    self.duplicate_project();
                }
                if ui.button("Delete File").clicked() {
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

/// Renderer `pt_b_edge` display: darken pixels on strong luminance
/// gradients (Sobel magnitude), approximating the reference edge
/// overlay pass in the CPU preview/snap path.
fn edge_darken(frame: &mut vox_render::Frame) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if w < 3 || h < 3 {
        return;
    }
    let lum = |x: usize, y: usize| -> f32 {
        let o = (y * w + x) * 4;
        (frame.rgba[o] as f32 * 0.299
            + frame.rgba[o + 1] as f32 * 0.587
            + frame.rgba[o + 2] as f32 * 0.114)
            / 255.0
    };
    let mut src = frame.rgba.clone();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let gx = lum(x + 1, y - 1) + 2.0 * lum(x + 1, y) + lum(x + 1, y + 1)
                - lum(x - 1, y - 1)
                - 2.0 * lum(x - 1, y)
                - lum(x - 1, y + 1);
            let gy = lum(x - 1, y + 1) + 2.0 * lum(x, y + 1) + lum(x + 1, y + 1)
                - lum(x - 1, y - 1)
                - 2.0 * lum(x, y - 1)
                - lum(x + 1, y - 1);
            let mag = (gx * gx + gy * gy).sqrt();
            if mag > 0.08 {
                let o = (y * w + x) * 4;
                for c in &mut src[o..o + 3] {
                    *c = (*c as f32 * (1.0 - mag.min(1.0) * 0.85)).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    frame.rgba = src;
}
