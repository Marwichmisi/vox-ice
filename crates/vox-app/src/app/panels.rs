//! Side panel bottom: palette, notes, material, camera, preferences.

use super::*;

impl VoxIceApp {
    pub(super) fn side_panel_bottom(&mut self, ui: &mut egui::Ui) {
        self.palette_panel(ui);
        ui.separator();
        ui.heading(tr_key(&self.dict, "Camera"));
        ui.horizontal_wrapped(|ui| {
            ui.label(tr_key(&self.dict, "Projection:"));
            ui.selectable_value(
                &mut self.camera.projection,
                crate::camera::ProjMode::Perspective,
                tr_key(&self.dict, "Perspective"),
            );
            ui.selectable_value(
                &mut self.camera.projection,
                crate::camera::ProjMode::Orthographic,
                tr_key(&self.dict, "Ortho"),
            );
            if ui
                .selectable_value(
                    &mut self.camera.projection,
                    crate::camera::ProjMode::Iso,
                    tr_key(&self.dict, "Iso"),
                )
                .clicked()
            {
                self.camera.azimuth_deg = 45.0;
                self.camera.elevation_deg = 35.264;
            }
            ui.selectable_value(
                &mut self.camera.projection,
                crate::camera::ProjMode::Free,
                tr_key(&self.dict, "Free"),
            );
        });
        ui.add(egui::Slider::new(&mut self.camera.azimuth_deg, -180.0..=180.0).text("Yaw (dH)"));
        ui.add(egui::Slider::new(&mut self.camera.elevation_deg, -85.0..=85.0).text("Pitch (dV)"));
        ui.add(egui::Slider::new(&mut self.camera.zoom, 0.15..=8.0).text("Zoom"));
        ui.add(egui::Slider::new(&mut self.camera.fov_deg, 30.0..=90.0).text("FOV"));
        ui.add(egui::Slider::new(&mut self.camera.roll_deg, -180.0..=180.0).text("Roll"));
        ui.add(egui::Slider::new(&mut self.prefs.cam_pan_speed, 0.1..=4.0).text("Pan speed"));
        ui.add(egui::Slider::new(&mut self.prefs.cam_rotate_speed, 0.1..=4.0).text("Rotate speed"));
        ui.add(egui::Slider::new(&mut self.prefs.cam_zoom_speed, 0.1..=4.0).text("Zoom speed"));
        ui.horizontal(|ui| {
            ui.label(tr_key(&self.dict, "Centre:"));
            for axis in 0..3 {
                ui.add(
                    egui::DragValue::new(&mut self.camera.target_offset[axis])
                        .range(-1000.0..=1000.0)
                        .prefix(["X", "Y", "Z"][axis]),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr_key(&self.dict, "Iso")).clicked() {
                self.camera.projection = crate::camera::ProjMode::Iso;
                self.camera.azimuth_deg = 45.0;
                self.camera.elevation_deg = 35.264;
            }
            if ui.button(tr_key(&self.dict, "Front")).clicked() {
                self.camera.azimuth_deg = -90.0;
                self.camera.elevation_deg = 0.0;
            }
            if ui.button(tr_key(&self.dict, "Top")).clicked() {
                self.camera.azimuth_deg = 45.0;
                self.camera.elevation_deg = 85.0;
            }
            if ui.button(tr_key(&self.dict, "Right")).clicked() {
                self.camera.azimuth_deg = 0.0;
                self.camera.elevation_deg = 0.0;
            }
            if ui.button(tr_key(&self.dict, "Focus [5]")).clicked() {
                self.camera.target_offset = [0.0; 3];
                self.camera.zoom = 1.0;
            }
        });
        ui.horizontal_wrapped(|ui| {
            for slot in 0..10 {
                ui.selectable_value(&mut self.cam_slot, slot, slot.to_string());
            }
        });
        ui.horizontal(|ui| {
            if ui.button(tr_key(&self.dict, "Save Slot [7]")).clicked() {
                self.cam_slots[self.cam_slot] = Some(self.camera);
                self.prefs.cam_slots = self.cam_slots;
                let _ = prefs::save(&self.prefs);
                self.status = format!("camera saved to slot {}", self.cam_slot);
            }
            if ui.button(tr_key(&self.dict, "Load Slot [8]")).clicked() {
                if let Some(cam) = self.cam_slots[self.cam_slot] {
                    self.camera = cam;
                    self.status = format!("camera loaded from slot {}", self.cam_slot);
                }
            }
        });
        ui.separator();
        ui.separator();
        ui.heading(tr_key(&self.dict, "Preferences"));
        ui.add(egui::Slider::new(&mut self.prefs.mesh_scale, 0.01..=1.0).text("Mesh export scale"));
        ui.checkbox(
            &mut self.prefs.merge_faces,
            tr_key(&self.dict, "Merge faces (obj/ply)"),
        );
        ui.checkbox(
            &mut self.prefs.io_cw,
            tr_key(&self.dict, "Mesh export CW winding (io cw)"),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.prefs.io_axis)
                .desired_width(90.0)
                .hint_text("io axis (XZ-Y)"),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.prefs.io_mc_axis)
                .desired_width(90.0)
                .hint_text("io mc/cube axis (XYZ)"),
        );
        ui.add(egui::Slider::new(&mut self.prefs.io_2d_size, 1..=32).text("io_2d size"));
        ui.checkbox(&mut self.prefs.io_2d_shadow, "io_2d shadow");
        ui.checkbox(&mut self.prefs.io_2d_outline, "io_2d outline");
        ui.checkbox(&mut self.prefs.io_iso_outline, "io_iso outline");
        ui.add(egui::Slider::new(&mut self.prefs.io_cube_margin, 0.0..=0.9).text("io_cube margin"));
        ui.add(
            egui::TextEdit::singleline(&mut self.prefs.workspace_dir)
                .desired_width(180.0)
                .hint_text("workspace dir ($/vox)"),
        );
        ui.add(egui::Slider::new(&mut self.prefs.ambient, 0.0..=1.0).text("Ambient"));
        ui.add(
            egui::Slider::new(&mut self.prefs.render_buffer, 256..=8192).text("Render buffer px"),
        );
        let mut zoom = self.prefs.ui_scale;
        if ui
            .add(egui::Slider::new(&mut zoom, 0.5..=2.0).text("UI scale"))
            .changed()
        {
            self.prefs.ui_scale = zoom;
            ui.ctx().set_zoom_factor(zoom);
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.prefs.export_dir)
                .desired_width(180.0)
                .hint_text("export dir"),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.prefs.dict_path)
                .desired_width(180.0)
                .hint_text("dict.txt path"),
        );
        ui.label(format!("i18n entries: {}", self.dict.len()));
        if ui.button(tr_key(&self.dict, "Reload Dictionary")).clicked() {
            self.dict = prefs::load_dict(&self.prefs.dict_path.clone());
            self.status = format!("dictionary reloaded ({} entries)", self.dict.len());
        }
        ui.label(tr_key(&self.dict, "Hotkeys (click, then press a key):"));
        for (action, label, default) in [
            ("attach", "Attach", "T"),
            ("erase", "Erase", "R"),
            ("paint", "Paint", "G"),
            ("vox", "Vox mode", "V"),
            ("face", "Face mode", "F"),
            ("box", "Box mode", "B"),
            ("geo", "Line mode", "L"),
            ("select", "Select mode", "N"),
            ("pattern", "Pattern mode", "P"),
            ("marquee", "Marquee mode", "M"),
            ("code", "Code (XS) mode", "C"),
        ] {
            let current = self
                .hotkeys
                .get(action)
                .cloned()
                .unwrap_or_else(|| default.to_string());
            let txt = if self.remap_target.as_deref() == Some(action) {
                format!("{label}: press a key…")
            } else {
                format!("{label}: {current}")
            };
            if ui.button(txt).clicked() {
                self.remap_target = Some(action.to_string());
            }
        }
        if ui.button(tr_key(&self.dict, "Save Preferences")).clicked() {
            match prefs::save(&self.prefs) {
                Ok(()) => {
                    self.status = format!("preferences saved to {}", prefs::config_path().display())
                }
                Err(e) => self.status = format!("preferences save failed: {e}"),
            }
        }
        ui.label(tr_key(
            &self.dict,
            "Camera: right-drag orbit · wheel zoom · WASDQE pan",
        ));
        ui.label(tr_key(
            &self.dict,
            "1/2 prev/next color · Ctrl+Z/Y undo/redo · Ctrl+S save · F2 mode",
        ));
    }
}
