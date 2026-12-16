//! Model-editor shortcut context (brush modes, selection, edit,
//! pattern and display keys). Extracted from shortcuts.rs.

use super::*;

impl VoxIceApp {
    pub(super) fn shortcuts_model(&mut self, ui: &mut egui::Ui) {
        let ctrl = ui.ctx().input(|i| i.modifiers.ctrl);
        let shift_now = ui.ctx().input(|i| i.modifiers.shift);
        let _ = shift_now;
        // Brush modes + selection/edit keys (model-editor context).
        if self.mode == Mode::Model && !self.world_mode {
            let (b_vox, b_face, b_box, b_geo, b_select, b_code, b_pattern, b_marquee) = (
                self.key_for("vox", egui::Key::V),
                self.key_for("face", egui::Key::F),
                self.key_for("box", egui::Key::B),
                self.key_for("geo", egui::Key::L),
                self.key_for("select", egui::Key::N),
                self.key_for("code", egui::Key::C),
                self.key_for("pattern", egui::Key::P),
                self.key_for("marquee", egui::Key::M),
            );
            let (kv, kf, kb, kl, kc_key, kp_key, km_key, kn_key) = ui.ctx().input(|i| {
                (
                    i.key_pressed(b_vox),
                    i.key_pressed(b_face),
                    i.key_pressed(b_box),
                    i.key_pressed(b_geo),
                    i.key_pressed(b_code),
                    i.key_pressed(b_pattern),
                    i.key_pressed(b_marquee),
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
            self.prefs.cam_slots = self.cam_slots;
            let _ = prefs::save(&self.prefs);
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
    }
}
