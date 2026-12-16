//! Vox Ice application state and panels (Phase 6 first slice).
//!
//! DA « Clair minéral chaud » (ADR-0001/Q6): warm light mineral surfaces,
//! terracotta accent. All edits go through `vox_core::Command` +
//! journal, so undo/redo, save and load share one code path with the CLI.

use std::path::PathBuf;

use egui::{Color32, PointerButton, Sense};
use vox_core::{Command, Document, Journal, Model, Rgba, VoxelEdit};

use crate::viewport::{basis, paint_scene, ray_for_pointer, OrbitCamera};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Attach,
    Erase,
    Paint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Model,
    Render,
}

pub struct VoxIceApp {
    doc: Document,
    journal: Journal,
    path_text: String,
    current_path: Option<PathBuf>,
    tool: Tool,
    selected: u8,
    mode: Mode,
    camera: OrbitCamera,
    status: String,
    xs_path: String,
    selected_node: Option<i32>,
    render_tex: Option<egui::TextureHandle>,
    render_size: u32,
}

impl Default for VoxIceApp {
    fn default() -> Self {
        let mut doc = Document::default();
        doc.models.push(Model::new([32, 32, 32]).unwrap());
        for (i, c) in [
            (1u8, Rgba::new(214, 90, 46, 255)),
            (2, Rgba::new(217, 142, 50, 255)),
            (3, Rgba::new(240, 203, 105, 255)),
            (4, Rgba::new(122, 160, 84, 255)),
            (5, Rgba::new(84, 130, 140, 255)),
            (6, Rgba::new(70, 90, 120, 255)),
            (7, Rgba::new(120, 80, 110, 255)),
            (8, Rgba::new(245, 240, 230, 255)),
        ] {
            doc.palette.set(i, c);
        }
        let mut app = Self {
            doc,
            journal: Journal::default(),
            path_text: String::new(),
            current_path: None,
            tool: Tool::Attach,
            selected: 1,
            mode: Mode::Model,
            camera: OrbitCamera::default(),
            status:
                "New 32^3 document. Right-drag orbits, wheel zooms, WASDQE pans. Left-click edits."
                    .into(),
            xs_path: "assets/shaders/sphere.ice-xs".into(),
            selected_node: None,
            render_tex: None,
            render_size: 512,
        };
        // Convenience for screenshots/packaging demos: VOX_ICE_OPEN=/path/to/file.vox
        if let Ok(p) = std::env::var("VOX_ICE_OPEN") {
            app.load_from(std::path::Path::new(&p));
        }
        app
    }
}

impl VoxIceApp {
    fn load_from(&mut self, path: &std::path::Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("open failed: {e}");
                return;
            }
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let result: Result<Document, String> = match ext.as_str() {
            "vox" => vox_formats::parse_vox(&bytes)
                .map(|r| r.document)
                .map_err(|e| e.to_string()),
            "ice" => vox_ice::read_ice(&bytes)
                .map(|r| r.document)
                .map_err(|e| e.to_string()),
            _ => Err("unsupported extension (expected .vox or .ice)".into()),
        };
        match result {
            Ok(doc) => {
                self.doc = doc;
                self.journal = Journal::default();
                self.current_path = Some(path.to_path_buf());
                self.path_text = path.display().to_string();
                self.render_tex = None;
                self.status = format!(
                    "opened {} ({} voxels)",
                    path.display(),
                    self.doc.voxel_total()
                );
            }
            Err(e) => self.status = format!("parse failed: {e}"),
        }
    }

    fn save_to_path(&mut self, path: &std::path::Path) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let bytes = match ext.as_str() {
            "vox" => vox_formats::write_vox(&self.doc),
            "ice" => {
                let ice = vox_ice::IceDocument {
                    document: self.doc.clone(),
                    extra_sections: vec![],
                    warnings: vec![],
                };
                vox_ice::write_ice(&ice)
            }
            _ => {
                self.status = "save failed: extension must be .vox or .ice".into();
                return;
            }
        };
        match std::fs::write(path, &bytes) {
            Ok(()) => {
                self.current_path = Some(path.to_path_buf());
                self.path_text = path.display().to_string();
                self.status = format!("saved {} ({} bytes)", path.display(), bytes.len());
            }
            Err(e) => self.status = format!("save failed: {e}"),
        }
    }

    fn apply_replace_model(&mut self, new_model: Model, label: &str) {
        let edits: Vec<VoxelEdit> = new_model
            .voxels()
            .map(|v| VoxelEdit {
                x: v.x,
                y: v.y,
                z: v.z,
                index: v.index,
            })
            .collect();
        let cmd = Command::ReplaceModel {
            model: 0,
            size: new_model.size(),
            voxels: edits,
        };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(_) => {
                self.status = format!("{label} applied (revision {})", self.doc.revision);
                self.render_tex = None;
            }
            Err(e) => self.status = format!("{label} refused: {e}"),
        }
    }

    fn apply_transform(
        &mut self,
        label: &str,
        f: impl FnOnce(&Model) -> Result<Model, vox_core::transform::TransformError>,
    ) {
        let Some(model) = self.doc.models.first() else {
            self.status = "no model".into();
            return;
        };
        match f(model) {
            Ok(new_model) => self.apply_replace_model(new_model, label),
            Err(e) => self.status = format!("{label} refused: {e}"),
        }
    }

    fn execute_xs(&mut self) {
        let src = match std::fs::read_to_string(&self.xs_path) {
            Ok(s) => s,
            Err(e) => {
                self.status = format!("XS shader not readable: {e}");
                return;
            }
        };
        let Some(model) = self.doc.models.first().cloned() else {
            self.status = "no model".into();
            return;
        };
        let params = vox_core::xs::XsParams {
            sels: vec![self.selected],
            color_index: self.selected,
            ..Default::default()
        };
        match vox_core::xs::apply_xs(&model, &self.doc.palette, &src, &params) {
            Ok(out) => self.apply_replace_model(out, "XS shader"),
            Err(e) => self.status = format!("XS refused: {e}"),
        }
    }

    fn apply_scene_op(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut vox_core::scene::SceneGraph) -> bool,
    ) {
        let mut graph = match vox_core::scene::parse_scene(&self.doc.raw_chunks) {
            Ok(g) => g,
            Err(e) => {
                self.status = format!("scene parse failed: {e}");
                return;
            }
        };
        if !f(&mut graph) {
            self.status = format!("{label} refused");
            return;
        }
        let cmd = Command::ReplaceScene { graph };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(_) => {
                self.status = format!("{label} applied (revision {})", self.doc.revision);
                self.render_tex = None;
            }
            Err(e) => self.status = format!("{label} refused: {e}"),
        }
    }

    fn new_object(&mut self) {
        let add = Command::AddModel { size: [16, 16, 16] };
        if let Err(e) = vox_core::apply(&mut self.doc, &mut self.journal, &add) {
            self.status = format!("new object refused: {e}");
            return;
        }
        let model_id = (self.doc.models.len() - 1) as i32;
        self.apply_scene_op("New Object", |g| {
            let tid = vox_core::world::add_object(g, model_id, 0, [8, 8, 8]);
            tid >= 0
        });
    }

    fn apply_edit(&mut self, model: usize, edits: Vec<VoxelEdit>) {
        if edits.is_empty() {
            return;
        }
        let cmd = Command::SetVoxels {
            model,
            voxels: edits,
        };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(n) => {
                if n > 0 {
                    self.status = format!("edit: {n} voxel(s), revision {}", self.doc.revision);
                    self.render_tex = None;
                }
            }
            Err(e) => self.status = format!("edit refused: {e}"),
        }
    }

    fn pick_and_apply(&mut self, rect: egui::Rect, pointer: egui::Pos2) {
        let Some(model) = self.doc.models.first() else {
            return;
        };
        let cam = basis(&self.camera, model, rect);
        let (origin, dir) = ray_for_pointer(&cam, rect, pointer);
        let Some(hit) = vox_render::pick_voxel(model, origin, dir) else {
            return;
        };
        let edit = match self.tool {
            Tool::Erase => VoxelEdit {
                x: hit.cell[0] as u8,
                y: hit.cell[1] as u8,
                z: hit.cell[2] as u8,
                index: 0,
            },
            Tool::Paint => VoxelEdit {
                x: hit.cell[0] as u8,
                y: hit.cell[1] as u8,
                z: hit.cell[2] as u8,
                index: self.selected,
            },
            Tool::Attach => {
                let c = [
                    hit.cell[0] + hit.normal[0] as i32,
                    hit.cell[1] + hit.normal[1] as i32,
                    hit.cell[2] + hit.normal[2] as i32,
                ];
                let s = model.size();
                if c.iter().zip(s).any(|(&v, max)| v < 0 || v as u32 >= max) {
                    self.status = "attach refused: outside model".into();
                    return;
                }
                VoxelEdit {
                    x: c[0] as u8,
                    y: c[1] as u8,
                    z: c[2] as u8,
                    index: self.selected,
                }
            }
        };
        self.apply_edit(0, vec![edit]);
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

        let editing_text = ui.ctx().text_edit_focused();
        // Global shortcuts (parity with hotkey.txt contexts).
        if !editing_text {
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
            // Tool keys T/R/G and palette stepping 1/2 (model context).
            let (kt, kr, kg, k1, k2) = ui.ctx().input(|i| {
                (
                    i.key_pressed(egui::Key::T),
                    i.key_pressed(egui::Key::R),
                    i.key_pressed(egui::Key::G),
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
                if ui.button("Open").clicked() {
                    let p = PathBuf::from(&self.path_text);
                    self.load_from(&p);
                }
                if ui.button("Save").clicked() {
                    let p = self
                        .current_path
                        .clone()
                        .unwrap_or_else(|| PathBuf::from(&self.path_text));
                    self.save_to_path(&p);
                }
                if ui.button("New").clicked() {
                    *self = Self::default();
                }
                ui.separator();
                if ui.button("Undo").clicked() && self.journal.undo(&mut self.doc) {
                    self.status = "undo".into();
                }
                if ui.button("Redo").clicked() && self.journal.redo(&mut self.doc) {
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

        egui::Panel::right("side")
            .default_size(250.0)
            .show(ui, |ui| {
                ui.heading("Brush");
                ui.radio_value(&mut self.tool, Tool::Attach, "Attach [T]");
                ui.radio_value(&mut self.tool, Tool::Erase, "Erase [R]");
                ui.radio_value(&mut self.tool, Tool::Paint, "Paint [G]");
                ui.separator();
                ui.heading("Transform");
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
                ui.separator();
                ui.heading("Voxel Shader (XS)");
                ui.add(egui::TextEdit::singleline(&mut self.xs_path).desired_width(200.0));
                if ui.button("Execute Shader").clicked() {
                    self.execute_xs();
                }
                ui.separator();
                ui.heading("Scene");
                match vox_core::scene::parse_scene(&self.doc.raw_chunks) {
                    Ok(graph) => {
                        egui::ScrollArea::vertical()
                            .max_height(150.0)
                            .show(ui, |ui| {
                                for n in &graph.nodes {
                                    let (kind, label) = match n {
                                        vox_core::scene::Node::Transform { id, .. } => {
                                            ("T", format!("transform {id}"))
                                        }
                                        vox_core::scene::Node::Group { id, .. } => {
                                            ("G", format!("group {id}"))
                                        }
                                        vox_core::scene::Node::Shape { id, models, .. } => (
                                            "S",
                                            format!(
                                                "shape {id} (model {})",
                                                models.first().map(|m| m.0).unwrap_or(-1)
                                            ),
                                        ),
                                    };
                                    let name =
                                        n.name().map(|s| format!(" {s}")).unwrap_or_default();
                                    if ui
                                        .selectable_label(
                                            self.selected_node == Some(n.id()),
                                            format!("[{kind}] {label}{name}"),
                                        )
                                        .clicked()
                                    {
                                        self.selected_node = Some(n.id());
                                    }
                                }
                            });
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("New Object").clicked() {
                                self.new_object();
                            }
                            if ui.button("Delete").clicked() {
                                if let Some(id) = self.selected_node {
                                    let child = match graph.node(id) {
                                        Some(vox_core::scene::Node::Transform {
                                            child_id, ..
                                        }) => Some(*child_id),
                                        _ => None,
                                    };
                                    self.apply_scene_op("Delete node", |g| {
                                        let mut ids = vec![id];
                                        if let Some(c) = child {
                                            ids.push(c);
                                        }
                                        vox_core::world::delete_nodes(g, &ids);
                                        true
                                    });
                                    self.selected_node = None;
                                }
                            }
                            if ui.button("Move +X").clicked() {
                                if let Some(id) = self.selected_node {
                                    self.apply_scene_op("Move +X", |g| {
                                        vox_core::world::move_transform(g, id, [1, 0, 0])
                                    });
                                }
                            }
                            if ui.button("Move +Z").clicked() {
                                if let Some(id) = self.selected_node {
                                    self.apply_scene_op("Move +Z", |g| {
                                        vox_core::world::move_transform(g, id, [0, 0, 1])
                                    });
                                }
                            }
                            if ui.button("Rotate Z").clicked() {
                                if let Some(id) = self.selected_node {
                                    self.apply_scene_op("Rotate Z", |g| {
                                        vox_core::world::rotate_transform(g, id, 2, 1)
                                    });
                                }
                            }
                        });
                    }
                    Err(e) => {
                        ui.label(format!("scene unavailable: {e}"));
                    }
                }
                ui.separator();
                ui.heading("Palette");
                egui::Grid::new("palette_grid")
                    .spacing([2.0, 2.0])
                    .show(ui, |ui| {
                        for i in 1..=255u16 {
                            let idx = i as u8;
                            let c = self.doc.palette.get(idx);
                            let col = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
                            let stroke = if idx == self.selected {
                                egui::Stroke::new(2.0, Color32::from_rgb(196, 90, 46))
                            } else {
                                egui::Stroke::new(0.5, Color32::from_gray(160))
                            };
                            let cell = egui::Button::new("").fill(col).stroke(stroke).small();
                            if ui.add_sized([13.0, 13.0], cell).clicked() {
                                self.selected = idx;
                            }
                            if i % 16 == 0 {
                                ui.end_row();
                            }
                        }
                    });
                ui.label(format!("selected index {}", self.selected));
                ui.separator();
                ui.label("Camera: right-drag orbit · wheel zoom · WASDQE pan");
                ui.label("1/2 prev/next color · Ctrl+Z/Y undo/redo · Ctrl+S save · F2 mode");
            });

        egui::CentralPanel::default().show(ui, |ui| {
            match self.mode {
                Mode::Model => {
                    let avail = ui.available_size();
                    let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
                    if !self.doc.models.is_empty() {
                        paint_scene(ui, rect, &self.doc, &self.camera);
                    }
                    // Orbit with right mouse.
                    if response.dragged_by(PointerButton::Secondary) {
                        let d = response.drag_delta();
                        self.camera.azimuth_deg -= d.x * 0.3;
                        self.camera.elevation_deg =
                            (self.camera.elevation_deg + d.y * 0.3).clamp(-85.0, 85.0);
                    }
                    // Wheel zoom.
                    let scroll = ui.ctx().input(|i| i.smooth_scroll_delta.y);
                    if scroll != 0.0 && response.hovered() {
                        self.camera.zoom =
                            (self.camera.zoom * (1.0 + scroll * 0.02)).clamp(0.15, 8.0);
                    }
                    // WASDQE pan (world axes, z up).
                    if !editing_text && response.hovered() {
                        let pan = ui.ctx().input(|i| {
                            let mut p = [0.0f32; 3];
                            if i.key_down(egui::Key::D) {
                                p[0] += 0.4;
                            }
                            if i.key_down(egui::Key::A) {
                                p[0] -= 0.4;
                            }
                            if i.key_down(egui::Key::W) {
                                p[1] += 0.4;
                            }
                            if i.key_down(egui::Key::S) {
                                p[1] -= 0.4;
                            }
                            if i.key_down(egui::Key::E) {
                                p[2] += 0.4;
                            }
                            if i.key_down(egui::Key::Q) {
                                p[2] -= 0.4;
                            }
                            p
                        });
                        for (offset, p) in self.camera.target_offset.iter_mut().zip(pan) {
                            *offset += p;
                        }
                    }
                    // Left-click / drag editing.
                    if response.clicked_by(PointerButton::Primary)
                        || response.dragged_by(PointerButton::Primary)
                    {
                        if let Some(pos) = response.interact_pointer_pos() {
                            self.pick_and_apply(rect, pos);
                        }
                    }
                }
                Mode::Render => {
                    if self.render_tex.is_none() {
                        if let Some(model) = self.doc.models.first() {
                            let cam = vox_render::raycast::frame_camera(model, 45.0, 35.0, 50.0);
                            let frame = vox_render::render_model(
                                model,
                                &self.doc.palette,
                                &cam,
                                self.render_size,
                                self.render_size,
                                &vox_render::raycast::RenderOpts::default(),
                            );
                            let img = egui::ColorImage::from_rgba_unmultiplied(
                                [frame.width as usize, frame.height as usize],
                                &frame.rgba,
                            );
                            self.render_tex = Some(ui.ctx().load_texture(
                                "render",
                                img,
                                egui::TextureOptions::default(),
                            ));
                        }
                    }
                    if let Some(tex) = &self.render_tex {
                        ui.add(egui::Image::new((tex.id(), egui::vec2(512.0, 512.0))));
                    } else {
                        ui.label("No model to render.");
                    }
                }
            }
        });
    }
}
