//! Side panel top: projects browser, brush modes, transforms, XS.

use super::*;

impl VoxIceApp {
    /// `.vox`/`.ice` files in a directory, sorted (project and
    /// pattern-library lists share this reference `$/vox` listing).
    pub(super) fn list_vox_files(dir: &str) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        matches!(p.extension().and_then(|e| e.to_str()), Some("vox" | "ice"))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn side_panel_top(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Projects (workspace)")
            .id_salt("projects")
            .show(ui, |ui| {
                let dir = self.prefs.workspace_dir.clone();
                let mut names = Self::list_vox_files(&dir);
                names.sort();
                let any_files = !names.is_empty();
                for p in names {
                    let label = p
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if ui.button(label).clicked() {
                        self.load_from(&p);
                    }
                }
                if !any_files {
                    ui.label("no .vox/.ice files here");
                }
            });
        ui.heading(self.tr("Brush"));
        ui.radio_value(&mut self.tool, Tool::Attach, "Attach [T]");
        ui.radio_value(&mut self.tool, Tool::Erase, "Erase [R]");
        ui.radio_value(&mut self.tool, Tool::Paint, "Paint [G]");
        ui.checkbox(&mut self.world_mode, "World Edit (click selects object)");
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.mirror_x, "Mirror X");
            ui.checkbox(&mut self.mirror_y, "Mirror Y");
            ui.checkbox(&mut self.mirror_z, "Mirror Z");
            if ui.button("Reset Mirror").clicked() {
                self.mirror_x = false;
                self.mirror_y = false;
                self.mirror_z = false;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Axis:");
            ui.checkbox(&mut self.axis_x, "X");
            ui.checkbox(&mut self.axis_y, "Y");
            ui.checkbox(&mut self.axis_z, "Z");
            if ui.button("Reset Axis").clicked() {
                self.axis_x = false;
                self.axis_y = false;
                self.axis_z = false;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.paint_opts.edges, "Edges");
            ui.checkbox(&mut self.paint_opts.grid, "Grid");
            ui.checkbox(&mut self.paint_opts.frame, "Frame");
            ui.checkbox(&mut self.paint_opts.wireframe, "Wireframe");
            ui.checkbox(&mut self.paint_opts.constant_shading, "Constant");
            ui.checkbox(&mut self.paint_opts.axes, "Axes");
            ui.checkbox(&mut self.paint_opts.ruler, "Ruler");
            ui.checkbox(&mut self.paint_opts.bg_objects, "BG Objects");
            ui.checkbox(&mut self.paint_opts.shadow, "Shadow");
            ui.checkbox(&mut self.paint_opts.ao, "AO");
            ui.checkbox(&mut self.paint_opts.fade, "Fade");
        });
        ui.label("Brush mode:");
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.brush_mode, BrushMode::Vox, "Vox [V]");
            ui.selectable_value(&mut self.brush_mode, BrushMode::Box, "Box [B]");
            ui.selectable_value(&mut self.brush_mode, BrushMode::Face, "Face [F]");
            ui.selectable_value(&mut self.brush_mode, BrushMode::GeoLine, "Line [L]");
            ui.selectable_value(&mut self.brush_mode, BrushMode::GeoSquare, "Square");
            ui.selectable_value(&mut self.brush_mode, BrushMode::GeoCircle, "Circle");
            ui.selectable_value(&mut self.brush_mode, BrushMode::Code, "Code [C]");
            ui.selectable_value(&mut self.brush_mode, BrushMode::Select, "Select [N]");
            ui.selectable_value(&mut self.brush_mode, BrushMode::Pattern, "Pattern [P]");
            ui.selectable_value(&mut self.brush_mode, BrushMode::Marquee, "Marquee [M]");
        });
        ui.add(egui::Slider::new(&mut self.brush_size, 1..=64).text("Brush size"));
        ui.checkbox(&mut self.sphere_brush, "Sphere brush stamp");
        ui.checkbox(&mut self.brush_2d, "2D brush shape");
        if self.brush_mode == BrushMode::Pattern {
            ui.horizontal(|ui| {
                ui.label("Pattern model:");
                let max_m = (self.doc.models.len().saturating_sub(1)) as u32;
                let mut pm = self.pattern_model as u32;
                if ui
                    .add(egui::DragValue::new(&mut pm).range(0..=max_m))
                    .changed()
                {
                    self.pattern_model = pm as usize;
                }
                if ui.button("Rot -").clicked() {
                    self.pattern_rot = (self.pattern_rot + 3) % 4;
                }
                if ui.button("Rot +").clicked() {
                    self.pattern_rot = (self.pattern_rot + 1) % 4;
                }
                ui.label(format!("rot {}x90deg", self.pattern_rot));
            });
            ui.horizontal(|ui| {
                ui.label(format!(
                    "pattern offset {:?} (arrows/Page move, Home resets)",
                    self.pattern_offset
                ));
                if ui.button("Reset Offset").clicked() {
                    self.pattern_offset = [0; 3];
                }
            });
            if ui.button("Create Pattern from Selection").clicked() {
                self.create_pattern_from_selection();
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.pattern_path)
                    .desired_width(180.0)
                    .hint_text("pattern.vox/.obj/.png"),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("Load Pattern File").clicked() {
                    self.load_pattern_file();
                }
                if ui.button("Match Palette").clicked() {
                    self.match_pattern_palette();
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Ref Pattern from Object").clicked() {
                    // s_patt 1: reference the selected object's model
                    // (no copy) as the active pattern.
                    let bound = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                        .ok()
                        .and_then(|g| {
                            let tid = self.selected_node?;
                            let vox_core::scene::Node::Transform { child_id, .. } = g.node(tid)?
                            else {
                                return None;
                            };
                            let vox_core::scene::Node::Shape { models, .. } = g.node(*child_id)?
                            else {
                                return None;
                            };
                            models.first().map(|m| m.0 as usize)
                        });
                    match bound {
                        Some(mid) => {
                            self.pattern_model = mid;
                            self.status = format!("pattern references model {mid}");
                        }
                        None => self.status = "ref pattern: select an object first".into(),
                    }
                }
                if ui.button("Add Pattern to Scene").clicked() {
                    // onewpatt: place the pattern model as a new object.
                    let mid = self.pattern_model as i32;
                    self.apply_scene_op("Add pattern to scene", |g| {
                        vox_core::world::add_object(g, mid, 0, [0, 0, 0]) >= 0
                    });
                }
            });
            // Pattern preview (raycast thumbnail of the active pattern).
            if self.pattern_tex_model != Some(self.pattern_model) {
                if let Some(m) = self.doc.models.get(self.pattern_model).cloned() {
                    let f = self.render_current_frame(&m, 96, 0);
                    let img = egui::ColorImage::from_rgba_unmultiplied(
                        [f.width as usize, f.height as usize],
                        &f.rgba,
                    );
                    self.pattern_tex = Some(ui.ctx().load_texture(
                        "pattern_preview",
                        img,
                        egui::TextureOptions::default(),
                    ));
                    self.pattern_tex_model = Some(self.pattern_model);
                }
            }
            if let Some(tex) = &self.pattern_tex {
                ui.add(egui::Image::new((tex.id(), egui::vec2(96.0, 96.0))));
            }
            // Pattern library: workspace .vox/.ice files (i_patt).
            egui::CollapsingHeader::new("Pattern Library")
                .id_salt("pattern_library")
                .show(ui, |ui| {
                    let dir = self.prefs.workspace_dir.clone();
                    let files = Self::list_vox_files(&dir);
                    if files.is_empty() {
                        ui.label("no pattern files in workspace");
                    }
                    for f in files.iter().take(64) {
                        let label = f
                            .file_name()
                            .map(|x| x.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if ui.button(label).clicked() {
                            self.pattern_path = f.display().to_string();
                            self.load_pattern_file_from(f);
                        }
                    }
                });
        }
        if self.brush_mode == BrushMode::Marquee {
            ui.horizontal_wrapped(|ui| {
                ui.label("Marquee:");
                ui.selectable_value(&mut self.marquee_mode, MarqueeMode::Rect, "Rect");
                ui.selectable_value(&mut self.marquee_mode, MarqueeMode::Brush, "Brush");
                ui.selectable_value(&mut self.marquee_mode, MarqueeMode::Box, "Box");
            });
        }
        if self.brush_mode == BrushMode::Select {
            ui.horizontal_wrapped(|ui| {
                ui.label("Region:");
                ui.selectable_value(&mut self.region_mode, RegionMode::SameColor, "Same Color");
                ui.selectable_value(&mut self.region_mode, RegionMode::Connected, "Connected");
            });
            if self.region_mode == RegionMode::Connected {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.region_geo, "Geo (not Color)");
                    ui.checkbox(&mut self.region_8, "8-neighbour");
                });
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Region Remove").clicked() {
                    let edits: Vec<VoxelEdit> = self
                        .selection
                        .iter()
                        .map(|&(x, y, z)| VoxelEdit { x, y, z, index: 0 })
                        .collect();
                    let m = self.selection_model;
                    self.apply_edit(m, edits);
                    self.selection.clear();
                }
                if ui.button("Region Replace").clicked() {
                    let cmd = Command::ReplaceIndex {
                        model: self.selection_model,
                        from: self.region_seed,
                        to: self.selected,
                    };
                    match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
                        Ok(n) => self.status = format!("region replaced: {n} voxel(s)"),
                        Err(e) => self.status = format!("region replace refused: {e}"),
                    }
                }
            });
            ui.label(format!("selection: {} voxel(s)", self.selection.len()));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Fill Sel").clicked() {
                    let edits: Vec<VoxelEdit> = self
                        .selection
                        .iter()
                        .map(|&(x, y, z)| VoxelEdit {
                            x,
                            y,
                            z,
                            index: self.selected,
                        })
                        .collect();
                    let m = self.selection_model;
                    self.apply_edit(m, edits);
                }
                if ui.button("Erase Sel").clicked() {
                    let edits: Vec<VoxelEdit> = self
                        .selection
                        .iter()
                        .map(|&(x, y, z)| VoxelEdit { x, y, z, index: 0 })
                        .collect();
                    let m = self.selection_model;
                    self.apply_edit(m, edits);
                }
                if ui.button("Clear Sel").clicked() {
                    self.selection.clear();
                }
            });
        }
        self.modify_panel(ui);
    }
}
