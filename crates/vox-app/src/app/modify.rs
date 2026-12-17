//! Transform/Modify sections and the XS shader panel (extracted
//! from side.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    pub(super) fn modify_panel(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr_key(&self.dict, "Full")).clicked() {
                self.exec_console("full");
            }
            if ui.button(tr_key(&self.dict, "Fill")).clicked() {
                self.exec_console("fill");
            }
            if ui.button(tr_key(&self.dict, "Zero")).clicked() {
                self.exec_console("zero");
            }
            if ui.button(tr_key(&self.dict, "Fit")).clicked() {
                self.exec_console("fit");
            }
        });
        ui.heading(tr_key(&self.dict, "Transform"));
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr_key(&self.dict, "Flip X")).clicked() {
                self.apply_transform("Flip X", |m| vox_core::transform::flip(m, 0));
            }
            if ui.button(tr_key(&self.dict, "Flip Z")).clicked() {
                self.apply_transform("Flip Z", |m| vox_core::transform::flip(m, 2));
            }
            if ui.button(tr_key(&self.dict, "Rot90 Z")).clicked() {
                self.apply_transform("Rot90 Z", |m| vox_core::transform::rot90(m, 2, 1));
            }
            if ui.button(tr_key(&self.dict, "Scale2x")).clicked() {
                self.apply_transform("Scale2x", vox_core::transform::scale2x);
            }
            if ui.button(tr_key(&self.dict, "Half")).clicked() {
                self.apply_transform("Half", vox_core::transform::scale_half);
            }
            if ui.button(tr_key(&self.dict, "Dilate")).clicked() {
                self.apply_transform("Dilate", vox_core::transform::dilate);
            }
            if ui.button(tr_key(&self.dict, "Erode")).clicked() {
                self.apply_transform("Erode", vox_core::transform::erode);
            }
            if ui.button(tr_key(&self.dict, "Hull")).clicked() {
                self.apply_transform("Hull", vox_core::transform::hull);
            }
            if ui.button(tr_key(&self.dict, "Flood Fill")).clicked() {
                let midx2 = self.selection_model;
                if let Some(m) = self.doc.models.get(midx2) {
                    let edits = vox_core::ops::flood_fill_interior(m, self.selected);
                    self.apply_edit(midx2, edits);
                }
            }
        });
        // Model resize (M-10): per-axis +/- via the console `size`
        // command (journaled ReplaceModel), plus shrink-to-content.
        ui.horizontal_wrapped(|ui| {
            let midx = self.selection_model;
            let cur = self.doc.models.get(midx).map(|m| m.size());
            if let Some(sz) = cur {
                ui.label(format!("Model size {}x{}x{}", sz[0], sz[1], sz[2]));
                for axis in 0..3 {
                    let an = ["X", "Y", "Z"][axis];
                    if ui.button(format!("{an}-")).clicked() {
                        let mut ns = sz;
                        ns[axis] = ns[axis].saturating_sub(1).max(1);
                        self.exec_console(&format!("size {} {} {}", ns[0], ns[1], ns[2]));
                    }
                    if ui.button(format!("{an}+")).clicked() {
                        let mut ns = sz;
                        ns[axis] = (ns[axis] + 1).min(256);
                        self.exec_console(&format!("size {} {} {}", ns[0], ns[1], ns[2]));
                    }
                }
            }
            if self.size_buf_model != Some(midx) {
                if let Some(sz) = self.doc.models.get(midx).map(|m| m.size()) {
                    self.size_buf = sz;
                    self.size_buf_model = Some(midx);
                }
            }
            ui.add(
                egui::DragValue::new(&mut self.size_buf[0])
                    .range(1..=256)
                    .prefix("SX"),
            );
            ui.add(
                egui::DragValue::new(&mut self.size_buf[1])
                    .range(1..=256)
                    .prefix("SY"),
            );
            ui.add(
                egui::DragValue::new(&mut self.size_buf[2])
                    .range(1..=256)
                    .prefix("SZ"),
            );
            if ui.button(tr_key(&self.dict, "Set Size")).clicked() {
                self.exec_console(&format!(
                    "size {} {} {}",
                    self.size_buf[0], self.size_buf[1], self.size_buf[2]
                ));
            }
            if ui.button(tr_key(&self.dict, "Shrink to content")).clicked() {
                self.exec_console("shrink");
            }
        });
        ui.horizontal_wrapped(|ui| {
            let midx = self.selection_model;
            let prim = |ui: &mut egui::Ui, app: &mut Self, label: &str, kind: &str| {
                if ui.button(label).clicked() {
                    let Some(m) = app.doc.models.get(midx).cloned() else {
                        return;
                    };
                    let s = m.size();
                    let center = [s[0] as f32 / 2.0, s[1] as f32 / 2.0, s[2] as f32 / 2.0];
                    let idx = app.selected;
                    // Radius override (0 = quarter-size default).
                    let pr = if app.prim_radius > 0.0 {
                        app.prim_radius
                    } else {
                        (s[0].min(s[1]).min(s[2]) as f32) / 4.0
                    };
                    let edits = match kind {
                        "elli" => vox_core::ops::ellipsoid_edits(center, [pr, pr, pr], idx, s),
                        "cyli" => vox_core::ops::cylinder_edits(center, 2, pr, idx, s),
                        "pyra" => vox_core::ops::pyramid_edits(
                            [center[0], center[1]],
                            0.5,
                            pr * 4.0 / 3.0,
                            s[2] as f32 * 0.8,
                            idx,
                            s,
                        ),
                        "cone" => vox_core::ops::cone_edits(
                            [center[0], center[1]],
                            0.5,
                            pr * 4.0 / 3.0,
                            s[2] as f32 * 0.8,
                            idx,
                            s,
                        ),
                        _ => {
                            vox_core::ops::noise_edits(&m, 7, (app.brush_size * 2) as f32, 0.6, idx)
                        }
                    };
                    app.apply_edit(midx, edits);
                }
            };
            ui.add(
                egui::Slider::new(&mut self.prim_radius, 0.0..=32.0).text("Prim radius (0=auto)"),
            );
            prim(ui, self, "Ellipsoid", "elli");
            prim(ui, self, "Cylinder", "cyli");
            prim(ui, self, "Pyramid", "pyra");
            prim(ui, self, "Cone", "cone");
            prim(ui, self, "Noise", "noise");
            if ui.button(tr_key(&self.dict, "Rev")).clicked() {
                let idx = self.selected;
                let midx2 = self.selection_model;
                self.apply_transform_on(midx2, "reverse empty", |m| {
                    vox_core::transform::reverse_empty(m, idx)
                });
            }
            if ui.button(tr_key(&self.dict, "Fractal")).clicked() {
                let midx2 = self.selection_model;
                let pat = self.doc.models.get(self.pattern_model).cloned();
                if let (Some(p), Some(m)) = (pat, self.doc.models.get(midx2).cloned()) {
                    let edits = vox_core::ops::fractal_edits(&p, m.size());
                    self.apply_edit(midx2, edits);
                }
            }
            if ui.button(tr_key(&self.dict, "Mask")).clicked() {
                let midx2 = self.selection_model;
                if let (Some(p), Some(m)) = (
                    self.doc.models.get(self.pattern_model).cloned(),
                    self.doc.models.get(midx2).cloned(),
                ) {
                    let edits = vox_core::ops::mask_with_pattern(&m, &p);
                    self.apply_edit(midx2, edits);
                }
            }
            if ui.button(tr_key(&self.dict, "Tex")).clicked() {
                let midx2 = self.selection_model;
                if let (Some(p), Some(m)) = (
                    self.doc.models.get(self.pattern_model).cloned(),
                    self.doc.models.get(midx2).cloned(),
                ) {
                    let edits = vox_core::ops::tex_with_pattern(&m, &p);
                    self.apply_edit(midx2, edits);
                }
            }
            if ui.button(tr_key(&self.dict, "Maze")).clicked() {
                let idx = self.selected;
                let midx2 = self.selection_model;
                self.apply_transform_on(midx2, "maze", |m| {
                    vox_core::ops::maze_model(m.size(), 42, idx)
                        .map_err(vox_core::transform::TransformError::from)
                });
            }
        });
        if !self.selection.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Sel gizmo ({}):", self.selection.len()));
                for (label, kind) in [
                    ("X-", "move_x-"),
                    ("X+", "move_x+"),
                    ("Y-", "move_y-"),
                    ("Y+", "move_y+"),
                    ("Z-", "move_z-"),
                    ("Z+", "move_z+"),
                    ("RotX", "rot_x"),
                    ("RotY", "rot_y"),
                    ("RotZ", "rot_z"),
                    ("Scale2x", "scale2x"),
                    ("Wrap", "wrap"),
                ] {
                    if ui.button(label).clicked() {
                        self.gizmo_selection(kind);
                    }
                }
            });
        }
        ui.separator();
        ui.heading(tr_key(&self.dict, "Voxel Shader (XS)"));
        ui.add(egui::TextEdit::singleline(&mut self.xs_path).desired_width(200.0));
        if ui.button(tr_key(&self.dict, "Execute Shader")).clicked() {
            self.execute_xs();
        }
        ui.separator();
    }
}
