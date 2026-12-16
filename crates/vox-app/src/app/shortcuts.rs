//! Keyboard shortcuts, dispatched by context (global / model /
//! world / renderer) per the reference hotkey.txt. Extracted from
//! ui.rs; behaviour unchanged.

use super::*;

impl VoxIceApp {
    pub(super) fn handle_shortcuts(
        &mut self,
        ui: &mut egui::Ui,
        anim_count: usize,
        editing_text: bool,
    ) {
        if !editing_text && self.remap_target.is_none() {
            self.shortcuts_global(ui, anim_count);
            self.shortcuts_model(ui);
            self.shortcuts_world_render(ui);
        }
    }

    fn shortcuts_global(&mut self, ui: &mut egui::Ui, anim_count: usize) {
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
                        let mut v: Vec<usize> = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                            .map(|g| {
                                g.nodes
                                    .iter()
                                    .filter_map(|n| match n {
                                        vox_core::scene::Node::Shape { models, .. } => {
                                            models.first().and_then(|(m, attrs)| {
                                                attrs
                                                    .iter()
                                                    .find(|(k, _)| k == "_f")
                                                    .and_then(|(_, v)| v.parse::<usize>().ok())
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
    }
}
