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
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Full").clicked() {
                self.exec_console("full");
            }
            if ui.button("Fill").clicked() {
                self.exec_console("fill");
            }
            if ui.button("Zero").clicked() {
                self.exec_console("zero");
            }
            if ui.button("Fit").clicked() {
                self.exec_console("fit");
            }
        });
        ui.heading(self.tr("Transform"));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Flip X").clicked() {
                self.apply_transform("Flip X", |m| vox_core::transform::flip(m, 0));
            }
            if ui.button("Flip Z").clicked() {
                self.apply_transform("Flip Z", |m| vox_core::transform::flip(m, 2));
            }
            if ui.button("Rot90 Z").clicked() {
                self.apply_transform("Rot90 Z", |m| vox_core::transform::rot90(m, 2, 1));
            }
            if ui.button("Scale2x").clicked() {
                self.apply_transform("Scale2x", vox_core::transform::scale2x);
            }
            if ui.button("Half").clicked() {
                self.apply_transform("Half", vox_core::transform::scale_half);
            }
            if ui.button("Dilate").clicked() {
                self.apply_transform("Dilate", vox_core::transform::dilate);
            }
            if ui.button("Erode").clicked() {
                self.apply_transform("Erode", vox_core::transform::erode);
            }
            if ui.button("Hull").clicked() {
                self.apply_transform("Hull", vox_core::transform::hull);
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
            if ui.button("Set Size").clicked() {
                self.exec_console(&format!(
                    "size {} {} {}",
                    self.size_buf[0], self.size_buf[1], self.size_buf[2]
                ));
            }
            if ui.button("Shrink to content").clicked() {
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
                    let edits = match kind {
                        "elli" => vox_core::ops::ellipsoid_edits(
                            center,
                            [s[0] as f32 / 4.0, s[1] as f32 / 4.0, s[2] as f32 / 4.0],
                            idx,
                            s,
                        ),
                        "cyli" => vox_core::ops::cylinder_edits(
                            center,
                            2,
                            (s[0].min(s[1]) as f32) / 4.0,
                            idx,
                            s,
                        ),
                        "pyra" => vox_core::ops::pyramid_edits(
                            [center[0], center[1]],
                            0.5,
                            (s[0].min(s[1]) as f32) / 3.0,
                            s[2] as f32 * 0.8,
                            idx,
                            s,
                        ),
                        "cone" => vox_core::ops::cone_edits(
                            [center[0], center[1]],
                            0.5,
                            (s[0].min(s[1]) as f32) / 3.0,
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
            prim(ui, self, "Ellipsoid", "elli");
            prim(ui, self, "Cylinder", "cyli");
            prim(ui, self, "Pyramid", "pyra");
            prim(ui, self, "Cone", "cone");
            prim(ui, self, "Noise", "noise");
            if ui.button("Rev").clicked() {
                let idx = self.selected;
                let midx2 = self.selection_model;
                self.apply_transform_on(midx2, "reverse empty", |m| {
                    vox_core::transform::reverse_empty(m, idx)
                });
            }
            if ui.button("Fractal").clicked() {
                let midx2 = self.selection_model;
                let pat = self.doc.models.get(self.pattern_model).cloned();
                if let (Some(p), Some(m)) = (pat, self.doc.models.get(midx2).cloned()) {
                    let edits = vox_core::ops::fractal_edits(&p, m.size());
                    self.apply_edit(midx2, edits);
                }
            }
            if ui.button("Mask").clicked() {
                let midx2 = self.selection_model;
                if let (Some(p), Some(m)) = (
                    self.doc.models.get(self.pattern_model).cloned(),
                    self.doc.models.get(midx2).cloned(),
                ) {
                    let edits = vox_core::ops::mask_with_pattern(&m, &p);
                    self.apply_edit(midx2, edits);
                }
            }
            if ui.button("Tex").clicked() {
                let midx2 = self.selection_model;
                if let (Some(p), Some(m)) = (
                    self.doc.models.get(self.pattern_model).cloned(),
                    self.doc.models.get(midx2).cloned(),
                ) {
                    let edits = vox_core::ops::tex_with_pattern(&m, &p);
                    self.apply_edit(midx2, edits);
                }
            }
            if ui.button("Maze").clicked() {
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
        ui.heading(self.tr("Voxel Shader (XS)"));
        ui.add(egui::TextEdit::singleline(&mut self.xs_path).desired_width(200.0));
        if ui.button("Execute Shader").clicked() {
            self.execute_xs();
        }
        ui.separator();
    }
}
