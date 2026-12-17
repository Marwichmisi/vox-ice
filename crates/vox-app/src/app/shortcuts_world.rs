//! World-editor and renderer shortcut contexts (object ops,
//! olevel, rotations, PT display toggles). Extracted from
//! shortcuts.rs.

use super::*;

impl VoxIceApp {
    pub(super) fn shortcuts_world_render(&mut self, ui: &mut egui::Ui) {
        let ctrl = ui.ctx().input(|i| i.modifiers.ctrl);
        let shift_now = ui.ctx().input(|i| i.modifiers.shift);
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
                // World brush modes M/N/P (+D duplicate).
                let (km2, kn2, kp2, kd2) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(egui::Key::M),
                        i.key_pressed(egui::Key::N),
                        i.key_pressed(egui::Key::P),
                        i.key_pressed(egui::Key::D),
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
                } else if kd2 {
                    self.world_brush = WorldBrush::Duplicate;
                    self.status = "world brush: duplicate".into();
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
            } else if kg4 {
                self.pt_grid = !self.pt_grid;
            } else if ku4 {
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
                    self.synced_node = None;
                }
            }
        }
    }
}
