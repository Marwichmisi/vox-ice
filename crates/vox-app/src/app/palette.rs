//! Palette grid, notes and material panels (extracted from
//! panels.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    pub(super) fn palette_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr_key(&self.dict, "Palette"));
        egui::Grid::new("palette_grid")
            .spacing([2.0, 2.0])
            .show(ui, |ui| {
                for i in 0..=255u16 {
                    let idx = i as u8;
                    let c = self.doc.palette.get(idx);
                    let col = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
                    let in_range = self
                        .palette_range
                        .map(|(a, b)| idx >= a.min(b) && idx <= a.max(b))
                        .unwrap_or(false);
                    let stroke = if idx == self.selected {
                        egui::Stroke::new(2.0, Color32::from_rgb(196, 90, 46))
                    } else if in_range {
                        egui::Stroke::new(1.5, Color32::from_rgb(230, 200, 90))
                    } else {
                        egui::Stroke::new(0.5, Color32::from_gray(160))
                    };
                    let cell = egui::Button::new("").fill(col).stroke(stroke).small();
                    if ui.add_sized([13.0, 13.0], cell).clicked() {
                        let mods = ui.ctx().input(|i| i.modifiers);
                        let shift = mods.shift;
                        if mods.alt && !mods.ctrl {
                            // Pick Screen Color [ALT] (PA-02).
                            self.selected = idx;
                            let ctx = ui.ctx().clone();
                            self.arm_screen_pick(&ctx);
                        } else if mods.ctrl && mods.alt {
                            // Gradient [CTRL+ALT]: range anchor -> idx.
                            let anchor =
                                self.palette_range.map(|(a, _)| a).unwrap_or(self.selected);
                            self.palette_range = Some((anchor, idx));
                            self.selected = idx;
                            self.gradient_over_range();
                        } else if shift || mods.ctrl {
                            match self.swap_first {
                                Some(first) if first != idx => {
                                    self.palette_range = Some((first.min(idx), first.max(idx)));
                                    let mut entries: Vec<[u8; 4]> = self
                                        .doc
                                        .palette
                                        .entries()
                                        .iter()
                                        .map(|c| [c.r, c.g, c.b, c.a])
                                        .collect();
                                    entries.swap(first as usize, idx as usize);
                                    self.swap_first = None;
                                    self.apply_palette_entries(entries, "Swap colors");
                                }
                                _ => self.swap_first = Some(idx),
                            }
                        } else {
                            self.palette_range = Some((idx, idx));
                        }
                        self.selected = idx;
                    }
                    if i % 16 == 15 {
                        ui.end_row();
                    }
                }
            });
        ui.label(format!("selected index {}", self.selected));
        ui.horizontal(|ui| {
            ui.label(tr_key(&self.dict, "Picker:"));
            let mut rgb = [
                self.picker_color.r(),
                self.picker_color.g(),
                self.picker_color.b(),
            ];
            if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                self.picker_color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                self.commit_picker();
            }
            if ui.button(tr_key(&self.dict, "Pick Screen")).clicked() {
                let ctx = ui.ctx().clone();
                self.arm_screen_pick(&ctx);
            }
            if self.screen_pick_armed {
                ui.spinner();
            }
        });
        ui.horizontal(|ui| {
            let mut rgb = [
                self.picker_color.r(),
                self.picker_color.g(),
                self.picker_color.b(),
            ];
            let mut changed = false;
            for ch in 0..3 {
                if ui
                    .add(
                        egui::DragValue::new(&mut rgb[ch])
                            .range(0..=255)
                            .prefix(["R", "G", "B"][ch]),
                    )
                    .changed()
                {
                    changed = true;
                }
            }
            if changed {
                self.picker_color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                self.commit_picker();
            }
            let hex_resp = ui.add(
                egui::TextEdit::singleline(&mut self.hex_buf)
                    .desired_width(70.0)
                    .hint_text("RRGGBB"),
            );
            if hex_resp.lost_focus() {
                let text = self.hex_buf.trim().trim_start_matches('#');
                if text.len() == 6 {
                    if let Ok(v) = u32::from_str_radix(text, 16) {
                        self.picker_color = Color32::from_rgb(
                            ((v >> 16) & 0xFF) as u8,
                            ((v >> 8) & 0xFF) as u8,
                            (v & 0xFF) as u8,
                        );
                        self.commit_picker();
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for i in 0..4 {
                if ui.button(format!("Pal{i}")).clicked() {
                    // Prefer a shipped palette PNG (reference
                    // `$/palette/pal{i}.png`); fall back to the
                    // generated starter palette.
                    let ws = std::path::PathBuf::from(&self.prefs.workspace_dir);
                    let candidates = [
                        ws.join("../palette").join(format!("pal{i}.png")),
                        ws.join("palette").join(format!("pal{i}.png")),
                        std::path::PathBuf::from("palette").join(format!("pal{i}.png")),
                    ];
                    let loaded = candidates.iter().find_map(|path| {
                        std::fs::read(path).ok().and_then(|bytes| {
                            vox_formats::palette_png::parse_palette_png(&bytes).ok()
                        })
                    });
                    let pal = loaded
                        .unwrap_or_else(|| vox_core::palette::generated_palettes()[i].clone());
                    let entries: Vec<[u8; 4]> =
                        pal.entries().iter().map(|c| [c.r, c.g, c.b, c.a]).collect();
                    self.apply_palette_entries(entries, &format!("Palette {i}"));
                }
            }
            if ui.button(tr_key(&self.dict, "Sort Hue")).clicked() {
                let mut entries: Vec<[u8; 4]> = self
                    .doc
                    .palette
                    .entries()
                    .iter()
                    .enumerate()
                    .skip(1)
                    .map(|(_, c)| [c.r, c.g, c.b, c.a])
                    .collect();
                let hue = |e: &[u8; 4]| -> f32 {
                    let (r, g, b) = (
                        e[0] as f32 / 255.0,
                        e[1] as f32 / 255.0,
                        e[2] as f32 / 255.0,
                    );
                    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
                    if mx == mn || e[3] == 0 {
                        return 999.0;
                    }
                    let d = mx - mn;
                    if mx == r {
                        (60.0 * ((g - b) / d) % 360.0 + 360.0) % 360.0
                    } else if mx == g {
                        60.0 * ((b - r) / d) + 120.0
                    } else {
                        60.0 * ((r - g) / d) + 240.0
                    }
                };
                entries.sort_by(|a, b| {
                    hue(a)
                        .partial_cmp(&hue(b))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let mut full = vec![[0u8; 4]];
                full.extend(entries);
                self.apply_palette_entries(full, "Palette sort by hue");
            }
            if ui.button(tr_key(&self.dict, "Mask Unused")).clicked() {
                let mut used = [false; 256];
                for m in &self.doc.models {
                    for v in m.voxels() {
                        used[v.index as usize] = true;
                    }
                }
                let entries: Vec<[u8; 4]> = self
                    .doc
                    .palette
                    .entries()
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        if i > 0 && !used[i] {
                            [0, 0, 0, 0]
                        } else {
                            [c.r, c.g, c.b, c.a]
                        }
                    })
                    .collect();
                self.apply_palette_entries(entries, "Mask unused colors");
            }
            if ui.button(tr_key(&self.dict, "Random")).clicked() {
                let mut state = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0x5EED)
                    ^ self.doc.revision.wrapping_mul(0x9E37_79B9);
                let mut next = || {
                    state = state
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    (state >> 33) as u8
                };
                let mut entries = vec![[0u8; 4]];
                for _ in 1..256 {
                    entries.push([next(), next(), next(), 255]);
                }
                self.apply_palette_entries(entries, "Random palette");
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr_key(&self.dict, "Gradient")).clicked() {
                if self.palette_range.map(|(a, b)| a != b).unwrap_or(false) {
                    self.gradient_over_range();
                } else {
                    let from = self.doc.palette.get(self.selected);
                    let to_idx = ((self.selected as usize + 16) % 255 + 1) as u8;
                    let to = self.doc.palette.get(to_idx);
                    let mut entries: Vec<[u8; 4]> = self
                        .doc
                        .palette
                        .entries()
                        .iter()
                        .map(|c| [c.r, c.g, c.b, c.a])
                        .collect();
                    for step in 0..16u8 {
                        let t = step as f32 / 15.0;
                        let idx = ((self.selected as usize + step as usize - 1) % 255 + 1) as u8;
                        entries[idx as usize] = [
                            (from.r as f32 + (to.r as f32 - from.r as f32) * t).round() as u8,
                            (from.g as f32 + (to.g as f32 - from.g as f32) * t).round() as u8,
                            (from.b as f32 + (to.b as f32 - from.b as f32) * t).round() as u8,
                            255,
                        ];
                    }
                    self.apply_palette_entries(entries, "Gradient");
                }
            }
            ui.label(tr_key(
                &self.dict,
                "Ctrl swap · Ctrl+Alt gradient · Alt screen pick",
            ));
            if ui.button(tr_key(&self.dict, "Select by Color")).clicked() {
                let midx = self.selection_model;
                if let Some(m) = self.doc.models.get(midx) {
                    self.selection = m
                        .voxels()
                        .filter(|v| v.index == self.selected)
                        .map(|v| (v.x, v.y, v.z))
                        .collect();
                    self.status = format!(
                        "selected {} voxel(s) of color {}",
                        self.selection.len(),
                        self.selected
                    );
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.palette_path)
                    .desired_width(150.0)
                    .hint_text("palette.png/.act/.vox"),
            );
            if ui.button(tr_key(&self.dict, "Load Palette")).clicked() {
                let p = std::path::PathBuf::from(&self.palette_path);
                match std::fs::read(&p) {
                    Ok(bytes) => {
                        let parsed = match p.extension().and_then(|e| e.to_str()) {
                            Some("act") => {
                                vox_formats::act::parse_act(&bytes).map_err(|e| e.to_string())
                            }
                            Some("vox") => vox_formats::parse_vox(&bytes)
                                .map(|r| r.document.palette)
                                .map_err(|e| e.to_string()),
                            _ => vox_formats::palette_png::parse_palette_png(&bytes)
                                .map_err(|e| e.to_string()),
                        };
                        match parsed {
                            Ok(pal) => {
                                let entries: Vec<[u8; 4]> =
                                    pal.entries().iter().map(|c| [c.r, c.g, c.b, c.a]).collect();
                                self.apply_palette_entries(entries, "Load palette");
                            }
                            Err(e) => self.status = format!("palette load failed: {e}"),
                        }
                    }
                    Err(e) => self.status = format!("palette load failed: {e}"),
                }
            }
            if ui.button(tr_key(&self.dict, "Save Palette")).clicked() {
                let p = std::path::PathBuf::from(&self.palette_path);
                let bytes: Option<Vec<u8>> = match p.extension().and_then(|e| e.to_str()) {
                    Some("act") => {
                        Some(vox_formats::act::palette_to_act(&self.doc.palette).to_vec())
                    }
                    Some("vox") => {
                        let mut tmp = vox_core::Document {
                            palette: self.doc.palette.clone(),
                            ..Default::default()
                        };
                        if tmp.models.is_empty() {
                            if let Ok(m) = vox_core::Model::new([1, 1, 1]) {
                                tmp.models.push(m);
                            }
                        }
                        Some(vox_formats::write_vox(&tmp))
                    }
                    _ => vox_formats::palette_png::palette_to_png(&self.doc.palette).ok(),
                };
                match bytes {
                    Some(b) => match std::fs::write(&p, &b) {
                        Ok(()) => self.status = format!("palette saved to {}", p.display()),
                        Err(e) => self.status = format!("palette save failed: {e}"),
                    },
                    None => self.status = "palette encode failed".into(),
                }
            }
        });
        egui::CollapsingHeader::new("Palette Notes")
            .id_salt("palette_notes")
            .show(ui, |ui| {
                for i in 0..32 {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.notes_buf[i]).desired_width(220.0),
                    );
                    if resp.lost_focus() {
                        let text = self.notes_buf[i].clone();
                        let cmd = Command::SetNote { index: i, text };
                        if let Err(e) = vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
                            self.status = format!("note refused: {e}");
                        } else {
                            self.render_tex = None;
                        }
                    }
                }
                if ui.button(tr_key(&self.dict, "Clear All Notes")).clicked() {
                    let mut cleared = true;
                    for i in 0..32 {
                        let cmd = Command::SetNote {
                            index: i,
                            text: String::new(),
                        };
                        if let Err(e) = vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
                            self.status = format!("clear notes refused: {e}");
                            cleared = false;
                            break;
                        }
                    }
                    if cleared {
                        self.notes_buf = vec![String::new(); 32];
                        self.status = "notes cleared".into();
                        self.render_tex = None;
                    }
                }
            });
        ui.separator();
        ui.heading(tr_key(&self.dict, "Material"));
        ui.horizontal(|ui| {
            ui.label(tr_key(&self.dict, "Type:"));
            for (label, val) in [
                ("Diffuse", ""),
                ("Metal", "_metal"),
                ("Glass", "_glass"),
                ("Emit", "_emit"),
                ("Plastic", "_plastic"),
                ("Media", "_media"),
            ] {
                ui.selectable_value(&mut self.mat_type, val.to_string(), label);
            }
        });
        ui.add(egui::Slider::new(&mut self.rough_v, 0.0..=1.0).text("Roughness"));
        ui.add(egui::Slider::new(&mut self.metal_v, 0.0..=1.0).text("Metallic"));
        ui.add(egui::Slider::new(&mut self.emit_v, 0.0..=10.0).text("Emit"));
        ui.add(egui::Slider::new(&mut self.ior_v, 0.0..=2.5).text("IOR (_ior)"));
        ui.add(egui::Slider::new(&mut self.ri_v, 0.0..=2.5).text("RI (_ri legacy)"));
        if self.mat_type == "_media" {
            ui.add(egui::Slider::new(&mut self.density_v, 0.0..=1.0).text("Media density"));
        }
        if ui.button(tr_key(&self.dict, "Apply Material")).clicked() {
            self.commit_material();
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr_key(&self.dict, "Copy Material")).clicked() {
                self.material_copy();
            }
            if ui.button(tr_key(&self.dict, "Paste Material")).clicked() {
                self.material_paste();
            }
            if ui.button(tr_key(&self.dict, "Reset Material")).clicked() {
                self.material_reset();
            }
        });
    }

    /// Gradient across the current palette range, endpoints kept
    /// (reference `pal grad`).
    pub(super) fn gradient_over_range(&mut self) {
        let Some((a, b)) = self.palette_range.filter(|(a, b)| a != b) else {
            return;
        };
        let (lo, hi) = (a.min(b), a.max(b));
        let from = self.doc.palette.get(lo);
        let to = self.doc.palette.get(hi);
        let mut entries: Vec<[u8; 4]> = self
            .doc
            .palette
            .entries()
            .iter()
            .map(|c| [c.r, c.g, c.b, c.a])
            .collect();
        let steps = (hi - lo) as u32;
        for step in 0..=steps {
            let t = step as f32 / steps.max(1) as f32;
            let idx = lo + step as u8;
            entries[idx as usize] = [
                (from.r as f32 + (to.r as f32 - from.r as f32) * t).round() as u8,
                (from.g as f32 + (to.g as f32 - from.g as f32) * t).round() as u8,
                (from.b as f32 + (to.b as f32 - from.b as f32) * t).round() as u8,
                255,
            ];
        }
        self.apply_palette_entries(entries, "Gradient (range)");
    }
}
