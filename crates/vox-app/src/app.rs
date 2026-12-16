//! Vox Ice application state and panels (Phase 6 first slice).
//!
//! DA « Clair minéral chaud » (ADR-0001/Q6): warm light mineral surfaces,
//! terracotta accent. All edits go through `vox_core::Command` +
//! journal, so undo/redo, save and load share one code path with the CLI.

use std::path::PathBuf;

use egui::{Color32, PointerButton, Sense};
use vox_core::{Command, Document, Journal, Model, Rgba, VoxelEdit};

use crate::viewport::{basis, paint_scene, ray_for_pointer, OrbitCamera};

mod console;
pub mod prefs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Attach,
    Erase,
    Paint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrushMode {
    Vox,
    Box,
    Face,
    GeoLine,
    GeoCircle,
    Select,
    Pattern,
    Marquee,
}

/// Result of a viewport pick (model index + local hit + owning transform).
struct Pick {
    midx: usize,
    hit: vox_render::Hit,
    transform_id: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RenderShape {
    Cube,
    Lego,
    MarchingCubes,
    Sphere,
    Cylinder,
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
    brush_mode: BrushMode,
    pending: Option<[u32; 3]>,
    brush_size: u32,
    selection: std::collections::HashSet<(u8, u8, u8)>,
    selection_model: usize,
    pattern_model: usize,
    pattern_rot: u8,
    pattern_path: String,
    pattern_palette: Option<vox_core::Palette>,
    marquee_start: Option<egui::Pos2>,
    sphere_brush: bool,
    swap_first: Option<u8>,
    palette_path: String,
    mat_clipboard: Option<Vec<(String, String)>>,
    copied_transform: Option<([[i32; 3]; 3], [i32; 3])>,
    collapsed_groups: std::collections::HashSet<i32>,
    pos_buf: [i32; 3],
    synced_node: Option<i32>,
    icon_texs: Option<Vec<egui::TextureHandle>>,
    cam_slots: [Option<OrbitCamera>; 10],
    cam_slot: usize,
    anim_frame: usize,
    anim_playing: bool,
    frame_multi: Vec<usize>,
    world_mode: bool,
    mirror_x: bool,
    mirror_y: bool,
    mirror_z: bool,
    paint_opts: crate::viewport::PaintOpts,
    prefs: prefs::Prefs,
    dict: std::collections::HashMap<String, String>,
    multi_sel: Vec<i32>,
    selected_layer: i32,
    layer_name_buf: String,
    console_visible: bool,
    console_focus_next: bool,
    console_text: String,
    console_history: Vec<String>,
    clipboard: Vec<VoxelEdit>,
    last_anim: Option<std::time::Instant>,
    synced_selected: u8,
    picker_color: Color32,
    rough_v: f32,
    metal_v: f32,
    emit_v: f32,
    mat_type: String,
    notes_buf: Vec<String>,
    render_tex: Option<egui::TextureHandle>,
    render_size: u32,
    render_shape: RenderShape,
    render_pt: bool,
    render_spp: u32,
    last_saved_revision: u64,
    last_autosave: Option<std::time::Instant>,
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
            brush_mode: BrushMode::Vox,
            pending: None,
            brush_size: 2,
            selection: std::collections::HashSet::new(),
            selection_model: 0,
            pattern_model: 0,
            pattern_rot: 0,
            pattern_path: "pattern.vox".into(),
            pattern_palette: None,
            marquee_start: None,
            sphere_brush: false,
            swap_first: None,
            palette_path: "palette.act".into(),
            mat_clipboard: None,
            copied_transform: None,
            collapsed_groups: std::collections::HashSet::new(),
            pos_buf: [0; 3],
            synced_node: None,
            icon_texs: None,
            cam_slots: [None; 10],
            cam_slot: 0,
            anim_frame: 0,
            anim_playing: false,
            frame_multi: Vec::new(),
            world_mode: false,
            mirror_x: false,
            mirror_y: false,
            mirror_z: false,
            paint_opts: crate::viewport::PaintOpts::default(),
            prefs: prefs::load(),
            dict: std::collections::HashMap::new(),
            multi_sel: Vec::new(),
            selected_layer: 0,
            layer_name_buf: String::new(),
            console_visible: false,
            console_focus_next: false,
            console_text: String::new(),
            console_history: Vec::new(),
            clipboard: Vec::new(),
            last_anim: None,
            synced_selected: 0,
            picker_color: Color32::from_rgb(214, 90, 46),
            rough_v: 0.1,
            metal_v: 0.0,
            emit_v: 0.0,
            mat_type: String::new(),
            notes_buf: vec![String::new(); 32],
            render_tex: None,
            render_size: 512,
            render_shape: RenderShape::Cube,
            render_pt: false,
            render_spp: 16,
            last_saved_revision: 0,
            last_autosave: None,
        };
        app.dict = prefs::load_dict(&app.prefs.dict_path.clone());
        // Convenience for screenshots/packaging demos: VOX_ICE_OPEN=/path/to/file.vox
        if let Ok(p) = std::env::var("VOX_ICE_OPEN") {
            app.load_from(std::path::Path::new(&p));
        } else if std::path::Path::new("autosave.vox").exists() {
            // Crash recovery (P-05): offer the autosave from a previous session.
            app.load_from(std::path::Path::new("autosave.vox"));
            app.status = "recovered autosave.vox — Save to keep, delete the file to dismiss".into();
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
                self.last_saved_revision = doc.revision;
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

    fn doc_bytes_for(&self, path: &std::path::Path) -> Option<Vec<u8>> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        match ext.as_str() {
            "vox" => Some(vox_formats::write_vox(&self.doc)),
            "ice" => {
                let ice = vox_ice::IceDocument {
                    document: self.doc.clone(),
                    extra_sections: vec![],
                    warnings: vec![],
                };
                Some(vox_ice::write_ice(&ice))
            }
            _ => None,
        }
    }

    fn save_to_path(&mut self, path: &std::path::Path) {
        let Some(bytes) = self.doc_bytes_for(path) else {
            self.status = "save failed: extension must be .vox or .ice".into();
            return;
        };
        match std::fs::write(path, &bytes) {
            Ok(()) => {
                self.current_path = Some(path.to_path_buf());
                self.path_text = path.display().to_string();
                self.last_saved_revision = self.doc.revision;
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
        self.apply_transform_on(0, label, f);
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

    /// Reload picker/material widgets from document state when the
    /// selected palette index changed.
    fn sync_from_selection(&mut self) {
        if self.synced_selected == self.selected && self.selected != 0 {
            return;
        }
        self.synced_selected = self.selected;
        let c = self.doc.palette.get(self.selected);
        self.picker_color = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
        if let Some(m) = self
            .doc
            .materials
            .get((self.selected as usize).saturating_sub(1))
        {
            self.rough_v = m.get("_rough").and_then(|s| s.parse().ok()).unwrap_or(0.1);
            self.metal_v = m.get("_metal").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            self.emit_v = m.get("_emit").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            self.mat_type = m.kind().unwrap_or("").to_string();
        }
        self.notes_buf = (0..32)
            .map(|i| self.doc.notes.get(i).cloned().unwrap_or_default())
            .collect();
    }

    fn commit_picker(&mut self) {
        let c = self.picker_color;
        let cmd = Command::SetPalette {
            index: self.selected,
            rgba: [c.r(), c.g(), c.b(), c.a()],
        };
        if let Ok(n) = vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            if n > 0 {
                self.render_tex = None;
            }
        }
    }

    fn commit_material(&mut self) {
        let id = self.selected as u16;
        if !(1..=255).contains(&id) {
            self.status = "material applies to palette indices 1..255".into();
            return;
        }
        let mut props = self.doc.materials[(id - 1) as usize].props.clone();
        let set = |props: &mut Vec<(String, String)>, k: &str, v: String| {
            if let Some(slot) = props.iter_mut().find(|(kk, _)| kk == k) {
                slot.1 = v;
            } else {
                props.push((k.to_string(), v));
            }
        };
        if self.mat_type.is_empty() {
            props.retain(|(k, _)| k != "_type");
        } else {
            set(&mut props, "_type", self.mat_type.clone());
        }
        set(&mut props, "_rough", format!("{}", self.rough_v));
        if self.metal_v > 0.0 || self.mat_type == "_metal" {
            set(&mut props, "_metal", format!("{}", self.metal_v));
        }
        if self.emit_v > 0.0 || self.mat_type == "_emit" {
            set(&mut props, "_emit", format!("{}", self.emit_v));
        }
        let cmd = Command::SetMaterial { id, props };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(_) => {
                self.status = format!("material {id} updated (revision {})", self.doc.revision);
                self.render_tex = None;
            }
            Err(e) => self.status = format!("material refused: {e}"),
        }
    }

    /// Apply edits plus their mirror images across enabled mirror
    /// planes (reference Mirror 1/2/3), as one journaled command.
    fn apply_edit_mirrored(&mut self, midx: usize, edits: Vec<VoxelEdit>) {
        if !(self.mirror_x || self.mirror_y || self.mirror_z) {
            self.apply_edit(midx, edits);
            return;
        }
        let Some(model) = self.doc.models.get(midx) else {
            self.apply_edit(midx, edits);
            return;
        };
        let s = model.size();
        let mut all = edits.clone();
        for mask in 1..8u8 {
            if (mask & 1 != 0 && !self.mirror_x)
                || (mask & 2 != 0 && !self.mirror_y)
                || (mask & 4 != 0 && !self.mirror_z)
            {
                continue;
            }
            for e in &edits {
                all.push(VoxelEdit {
                    x: if mask & 1 != 0 {
                        (s[0] - 1) as u8 - e.x
                    } else {
                        e.x
                    },
                    y: if mask & 2 != 0 {
                        (s[1] - 1) as u8 - e.y
                    } else {
                        e.y
                    },
                    z: if mask & 4 != 0 {
                        (s[2] - 1) as u8 - e.z
                    } else {
                        e.z
                    },
                    index: e.index,
                });
            }
        }
        self.apply_edit(midx, all);
    }

    fn apply_palette_entries(&mut self, entries: Vec<[u8; 4]>, label: &str) {
        let cmd = Command::ReplacePalette { entries };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(_) => {
                self.status = format!("{label} applied");
                self.synced_selected = 0;
                self.render_tex = None;
            }
            Err(e) => self.status = format!("{label} refused: {e}"),
        }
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

    /// Marquee select: voxels of the picked model whose projected
    /// centres fall inside the dragged screen rectangle.
    fn finish_marquee(&mut self, rect: egui::Rect, start: egui::Pos2, end: egui::Pos2) {
        let Some(pick) = self.pick_at(rect, start) else {
            return;
        };
        let midx = pick.midx;
        let graph = vox_core::scene::parse_scene(&self.doc.raw_chunks).ok();
        let has_scene = graph.as_ref().map(|g| !g.nodes.is_empty()).unwrap_or(false);
        let b = if has_scene {
            crate::viewport::scene_basis(&self.camera, rect, &self.doc, graph.as_ref().unwrap())
        } else {
            basis(&self.camera, &self.doc.models[midx], rect)
        };
        // World transform of the picked model (shape's parent transform).
        let (mut rot, mut trans) = ([[1, 0, 0], [0, 1, 0], [0, 0, 1]], [0i32; 3]);
        if let Some(g) = &graph {
            for n in &g.nodes {
                if let vox_core::scene::Node::Shape { id, models, .. } = n {
                    if models.first().map(|m| m.0) == Some(midx as i32) {
                        for m in &g.nodes {
                            if let vox_core::scene::Node::Transform {
                                child_id, frames, ..
                            } = m
                            {
                                if child_id == id {
                                    if let Some(f) = frames.first() {
                                        rot = f.rotation;
                                        trans = f.translation;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let (x0, x1) = (start.x.min(end.x), start.x.max(end.x));
        let (y0, y1) = (start.y.min(end.y), start.y.max(end.y));
        let model = &self.doc.models[midx];
        let mut sel = std::collections::HashSet::new();
        for v in model.voxels() {
            let local = [v.x as f32 + 0.5, v.y as f32 + 0.5, v.z as f32 + 0.5];
            let world = [
                rot[0][0] as f32 * local[0]
                    + rot[0][1] as f32 * local[1]
                    + rot[0][2] as f32 * local[2]
                    + trans[0] as f32,
                rot[1][0] as f32 * local[0]
                    + rot[1][1] as f32 * local[1]
                    + rot[1][2] as f32 * local[2]
                    + trans[1] as f32,
                rot[2][0] as f32 * local[0]
                    + rot[2][1] as f32 * local[1]
                    + rot[2][2] as f32 * local[2]
                    + trans[2] as f32,
            ];
            let (pos, _) = crate::viewport::project(&b, rect, world);
            if pos.x >= x0 && pos.x <= x1 && pos.y >= y0 && pos.y <= y1 {
                sel.insert((v.x, v.y, v.z));
            }
        }
        self.selection_model = midx;
        self.selection = sel;
        self.status = format!(
            "marquee: selected {} voxel(s) on model {midx}",
            self.selection.len()
        );
    }

    /// Snapshot the current selection (on selection_model) as a new
    /// pattern model and select it as the active pattern.
    fn create_pattern_from_selection(&mut self) {
        if self.selection.is_empty() {
            self.status = "pattern: selection is empty".into();
            return;
        }
        let midx = self.selection_model;
        let Some(src) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let mut lo = [u8::MAX; 3];
        let mut hi = [0u8; 3];
        for &(x, y, z) in &self.selection {
            lo[0] = lo[0].min(x);
            lo[1] = lo[1].min(y);
            lo[2] = lo[2].min(z);
            hi[0] = hi[0].max(x);
            hi[1] = hi[1].max(y);
            hi[2] = hi[2].max(z);
        }
        let size = [
            (hi[0] - lo[0] + 1) as u32,
            (hi[1] - lo[1] + 1) as u32,
            (hi[2] - lo[2] + 1) as u32,
        ];
        let edits: Vec<VoxelEdit> = self
            .selection
            .iter()
            .filter_map(|&(x, y, z)| {
                src.get(x as u32, y as u32, z as u32)
                    .ok()
                    .filter(|&i| i != 0)
                    .map(|index| VoxelEdit {
                        x: x - lo[0],
                        y: y - lo[1],
                        z: z - lo[2],
                        index,
                    })
            })
            .collect();
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::AddModel { size },
        );
        let new_id = self.doc.models.len() - 1;
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::ReplaceModel {
                model: new_id,
                size,
                voxels: edits,
            },
        );
        self.pattern_model = new_id;
        self.status = format!("pattern created from selection (model {new_id})");
    }

    /// Local size of the model bound to transform `tid` (for align ops).
    fn selected_model_size(&self, graph: &vox_core::scene::SceneGraph, tid: i32) -> [u32; 3] {
        let mid = graph.node(tid).and_then(|n| {
            if let vox_core::scene::Node::Transform { child_id, .. } = n {
                graph.node(*child_id).and_then(|s| {
                    if let vox_core::scene::Node::Shape { models, .. } = s {
                        models.first().map(|m| m.0)
                    } else {
                        None
                    }
                })
            } else {
                None
            }
        });
        mid.and_then(|m| self.doc.models.get(m as usize))
            .map(|mm| mm.size())
            .unwrap_or([1, 1, 1])
    }

    fn render_current_frame(&self, model: &Model, size: u32) -> vox_render::Frame {
        let cam = vox_render::raycast::frame_camera(model, 45.0, 35.0, 50.0);
        if self.render_pt {
            let opts = vox_render::PtOpts {
                spp: self.render_spp,
                ..Default::default()
            };
            return vox_render::render_path(
                model,
                &self.doc.palette,
                &self.doc.materials,
                &cam,
                size,
                size,
                &opts,
            );
        }
        match self.render_shape {
            RenderShape::Cube => vox_render::render_model(
                model,
                &self.doc.palette,
                &cam,
                size,
                size,
                &vox_render::raycast::RenderOpts::default(),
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
                &vox_render::raycast::RenderOpts::default(),
                vox_render::sdf::SdfShape::Sphere,
            ),
            RenderShape::Cylinder => vox_render::sdf::render_sdf(
                model,
                &self.doc.palette,
                &cam,
                size,
                size,
                &vox_render::raycast::RenderOpts::default(),
                vox_render::sdf::SdfShape::Cylinder,
            ),
        }
    }

    fn save_frame_png(&mut self, frame: &vox_render::Frame, path: &std::path::Path, label: &str) {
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

    /// i18n lookup (reference dict.txt semantics: missing/empty = key).
    fn tr(&self, key: &str) -> String {
        self.dict
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// Load a pattern file (vox/obj/png/jpg) as a new pattern model.
    fn load_pattern_file(&mut self) {
        let path = std::path::PathBuf::from(&self.pattern_path);
        let Ok(bytes) = std::fs::read(&path) else {
            self.status = format!("pattern: cannot read {}", path.display());
            return;
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let loaded: Result<(Model, Option<vox_core::Palette>), String> = match ext.as_str() {
            "vox" => vox_formats::parse_vox(&bytes)
                .map(|r| {
                    let pal = r.document.palette.clone();
                    (
                        r.document
                            .models
                            .into_iter()
                            .next()
                            .unwrap_or_else(|| Model::new([1, 1, 1]).unwrap()),
                        Some(pal),
                    )
                })
                .map_err(|e| e.to_string()),
            "obj" => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                vox_formats::obj_import::import_obj_voxelize(
                    &text,
                    &vox_formats::mesh::MeshOptions::default(),
                    &self.doc.palette,
                )
                .map(|m| (m, None))
                .map_err(|e| e.to_string())
            }
            "png" | "jpg" | "jpeg" => {
                let mut pal = self.doc.palette.clone();
                let fmt = if ext == "png" {
                    image::ImageFormat::Png
                } else {
                    image::ImageFormat::Jpeg
                };
                vox_formats::sprite::parse_sprite(&bytes, fmt, &mut pal)
                    .map(|m| (m, Some(pal)))
                    .map_err(|e| e.to_string())
            }
            _ => Err(format!("unsupported pattern extension .{ext}")),
        };
        match loaded {
            Ok((model, pal)) => {
                let size = model.size();
                let voxels: Vec<VoxelEdit> = model
                    .voxels()
                    .map(|v| VoxelEdit {
                        x: v.x,
                        y: v.y,
                        z: v.z,
                        index: v.index,
                    })
                    .collect();
                let _ = vox_core::apply(
                    &mut self.doc,
                    &mut self.journal,
                    &Command::AddModel { size },
                );
                let new_id = self.doc.models.len() - 1;
                let _ = vox_core::apply(
                    &mut self.doc,
                    &mut self.journal,
                    &Command::ReplaceModel {
                        model: new_id,
                        size,
                        voxels,
                    },
                );
                if let Some(p) = pal {
                    if ext == "png" || ext == "jpg" || ext == "jpeg" {
                        // Sprite import appended colors into the cloned
                        // palette: adopt it so indices stay valid.
                        let entries: Vec<[u8; 4]> =
                            p.entries().iter().map(|c| [c.r, c.g, c.b, c.a]).collect();
                        self.apply_palette_entries(entries, "sprite palette");
                    } else {
                        self.pattern_palette = Some(p);
                    }
                }
                self.pattern_model = new_id;
                self.status = format!("pattern loaded from {} (model {new_id})", path.display());
            }
            Err(e) => self.status = format!("pattern load failed: {e}"),
        }
    }

    /// Remap pattern model indices to nearest colors in the doc palette.
    fn match_pattern_palette(&mut self) {
        let Some(src_pal) = self.pattern_palette.clone() else {
            self.status = "match: no source palette stored (load a .vox pattern first)".into();
            return;
        };
        let midx = self.pattern_model;
        let Some(m) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let mut edits = Vec::new();
        for v in m.voxels() {
            let sc = src_pal.get(v.index);
            let mut best = 1u8;
            let mut best_d = u32::MAX;
            for i in 1..=255u16 {
                let c = self.doc.palette.get(i as u8);
                if c.a == 0 {
                    continue;
                }
                let d = (c.r as i32 - sc.r as i32).pow(2)
                    + (c.g as i32 - sc.g as i32).pow(2)
                    + (c.b as i32 - sc.b as i32).pow(2);
                if (d as u32) < best_d {
                    best_d = d as u32;
                    best = i as u8;
                }
            }
            if best != v.index {
                edits.push(VoxelEdit {
                    x: v.x,
                    y: v.y,
                    z: v.z,
                    index: best,
                });
            }
        }
        self.apply_edit(midx, edits);
        self.status = "pattern palette matched".into();
    }

    fn load_icons(&mut self, ctx: &egui::Context) {
        if self.icon_texs.is_some() {
            return;
        }
        let files: &[&[u8]] = &[
            include_bytes!("../../../assets/icons/open.png"),
            include_bytes!("../../../assets/icons/save.png"),
            include_bytes!("../../../assets/icons/new.png"),
            include_bytes!("../../../assets/icons/undo.png"),
            include_bytes!("../../../assets/icons/redo.png"),
        ];
        let mut texs = Vec::new();
        for (i, bytes) in files.iter().enumerate() {
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                let color = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba.into_raw());
                texs.push(ctx.load_texture(
                    format!("icon{i}"),
                    color,
                    egui::TextureOptions::default(),
                ));
            }
        }
        self.icon_texs = Some(texs);
    }

    fn icon_button(&self, ui: &mut egui::Ui, idx: usize, label: &str) -> egui::Response {
        match self.icon_texs.as_ref().and_then(|v| v.get(idx)) {
            Some(tex) => ui
                .add(egui::Button::image((tex.id(), egui::vec2(16.0, 16.0))))
                .on_hover_text(label),
            None => ui.button(label),
        }
    }

    fn pick_at(&self, rect: egui::Rect, pointer: egui::Pos2) -> Option<Pick> {
        if self.doc.models.is_empty() {
            return None;
        }
        let graph = vox_core::scene::parse_scene(&self.doc.raw_chunks).ok();
        let has_scene = graph.as_ref().map(|g| !g.nodes.is_empty()).unwrap_or(false);
        let cam = if has_scene {
            crate::viewport::scene_basis(&self.camera, rect, &self.doc, graph.as_ref().unwrap())
        } else {
            basis(&self.camera, &self.doc.models[0], rect)
        };
        let (origin, dir) = ray_for_pointer(&cam, rect, pointer);
        let anim_count = graph
            .as_ref()
            .map(|g| vox_core::world::animation_models(g).len())
            .unwrap_or(0);
        let frame_arg = (anim_count > 0).then_some(self.anim_frame as i32);
        if has_scene {
            let sh = crate::viewport::pick_scene(
                &self.doc,
                graph.as_ref().unwrap(),
                origin,
                dir,
                frame_arg,
            )?;
            return Some(Pick {
                midx: sh.model_id,
                hit: sh.local,
                transform_id: Some(sh.transform_id),
            });
        }
        let h = vox_render::pick_voxel(&self.doc.models[0], origin, dir)?;
        Some(Pick {
            midx: 0,
            hit: h,
            transform_id: None,
        })
    }

    fn pick_and_apply(
        &mut self,
        rect: egui::Rect,
        pointer: egui::Pos2,
        alt: bool,
        shift: bool,
        dragging: bool,
    ) {
        let Some(pick) = self.pick_at(rect, pointer) else {
            return;
        };
        if alt {
            self.selected = pick.hit.index;
            self.status = format!("picked color {}", pick.hit.index);
            return;
        }
        if self.world_mode {
            if let Some(t) = pick.transform_id {
                self.selected_node = Some(t);
                self.status = format!("world: selected transform {t} (model {})", pick.midx);
            } else {
                self.status = "world: clicked empty space".into();
            }
            return;
        }
        let midx = pick.midx;
        let hit = pick.hit;
        let model_owned = self.doc.models[midx].clone();
        let model = &model_owned;
        let cell = [hit.cell[0] as u32, hit.cell[1] as u32, hit.cell[2] as u32];
        // Shift temporarily swaps Attach<->Erase (reference behaviour).
        let eff_tool = if shift {
            match self.tool {
                Tool::Attach => Tool::Erase,
                Tool::Erase => Tool::Attach,
                Tool::Paint => Tool::Paint,
            }
        } else {
            self.tool
        };
        let paint_index = if eff_tool == Tool::Erase {
            0
        } else {
            self.selected
        };
        match self.brush_mode {
            BrushMode::Vox => {}
            BrushMode::Box => {
                match self.pending.take() {
                    None => {
                        self.pending = Some(cell);
                        self.status = "box: first corner set, click opposite corner".into();
                    }
                    Some(a) => {
                        let mn = [
                            a[0].min(cell[0]) as u8,
                            a[1].min(cell[1]) as u8,
                            a[2].min(cell[2]) as u8,
                        ];
                        let mx = [
                            a[0].max(cell[0]) as u8,
                            a[1].max(cell[1]) as u8,
                            a[2].max(cell[2]) as u8,
                        ];
                        let cmd = Command::FillBox {
                            model: midx,
                            min: mn,
                            max: mx,
                            index: paint_index,
                        };
                        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
                            Ok(n) => {
                                self.status = format!("box filled: {n} voxel(s)");
                                self.render_tex = None;
                            }
                            Err(e) => self.status = format!("box refused: {e}"),
                        }
                    }
                }
                return;
            }
            BrushMode::Face => {
                let normal = [
                    hit.normal[0] as i32,
                    hit.normal[1] as i32,
                    hit.normal[2] as i32,
                ];
                let edits = vox_core::ops::extrude_face(
                    model,
                    cell,
                    normal,
                    1,
                    paint_index,
                    true,
                    model.size(),
                );
                self.apply_edit_mirrored(midx, edits);
                return;
            }
            BrushMode::GeoLine => {
                match self.pending.take() {
                    None => {
                        self.pending = Some(cell);
                        self.status = "line: start set, click end".into();
                    }
                    Some(a) => {
                        let edits = vox_core::ops::line_edits(a, cell, paint_index, model.size());
                        self.apply_edit_mirrored(midx, edits);
                    }
                }
                return;
            }
            BrushMode::GeoCircle => {
                let axis = (0..3)
                    .max_by(|&x, &y| {
                        hit.normal[x]
                            .abs()
                            .partial_cmp(&hit.normal[y].abs())
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .unwrap_or(2);
                let edits = vox_core::ops::disc_edits(
                    cell,
                    axis,
                    self.brush_size,
                    false,
                    paint_index,
                    model.size(),
                );
                self.apply_edit_mirrored(midx, edits);
                return;
            }
            BrushMode::Select => {
                self.selection_model = midx;
                if dragging {
                    // Brush-select stroke: add the picked cell.
                    self.selection
                        .insert((cell[0] as u8, cell[1] as u8, cell[2] as u8));
                } else {
                    let region = vox_core::ops::flood_region(model, cell, true);
                    self.selection = region.into_iter().collect();
                }
                self.status = format!("selected {} voxel(s)", self.selection.len());
                return;
            }
            BrushMode::Pattern => {
                let Some(pattern) = self.doc.models.get(self.pattern_model).cloned() else {
                    self.status = "pattern: no such model".into();
                    return;
                };
                let ps = pattern.size();
                let (rw, rh) = if self.pattern_rot % 2 == 1 {
                    (ps[1], ps[0])
                } else {
                    (ps[0], ps[1])
                };
                let offset = [
                    cell[0] as i32 - (rw / 2) as i32,
                    cell[1] as i32 - (rh / 2) as i32,
                    cell[2] as i32,
                ];
                let edits = vox_core::ops::pattern_stamp(
                    &pattern,
                    offset,
                    self.pattern_rot,
                    eff_tool == Tool::Erase,
                    model.size(),
                );
                self.apply_edit_mirrored(midx, edits);
                return;
            }
            BrushMode::Marquee => {
                // Handled by drag start/stop in the central panel.
                return;
            }
        }
        // Voxel stamp honoring brush size/shape (cube or sphere).
        let stamp = |center: [u32; 3], index: u8| -> Vec<VoxelEdit> {
            if self.brush_size <= 1 {
                return vec![VoxelEdit {
                    x: center[0] as u8,
                    y: center[1] as u8,
                    z: center[2] as u8,
                    index,
                }];
            }
            if self.sphere_brush {
                vox_core::ops::sphere_edits(
                    [
                        center[0] as f32 + 0.5,
                        center[1] as f32 + 0.5,
                        center[2] as f32 + 0.5,
                    ],
                    self.brush_size as f32 / 2.0,
                    index,
                    model.size(),
                )
            } else {
                let h = self.brush_size / 2;
                let lo = [
                    center[0].saturating_sub(h),
                    center[1].saturating_sub(h),
                    center[2].saturating_sub(h),
                ];
                let hi = [
                    (lo[0] + self.brush_size - 1).min(model.size()[0] - 1),
                    (lo[1] + self.brush_size - 1).min(model.size()[1] - 1),
                    (lo[2] + self.brush_size - 1).min(model.size()[2] - 1),
                ];
                vox_core::ops::box_edits(lo, hi, index, model.size())
            }
        };
        let edits = match eff_tool {
            Tool::Erase => stamp(cell, 0),
            Tool::Paint => stamp(cell, self.selected),
            Tool::Attach => {
                let c = [
                    hit.cell[0] + hit.normal[0] as i32,
                    hit.cell[1] + hit.normal[1] as i32,
                    hit.cell[2] + hit.normal[2] as i32,
                ];
                let sz = model.size();
                if c.iter().zip(sz).any(|(&v, max)| v < 0 || v as u32 >= max) {
                    self.status = "attach refused: outside model".into();
                    return;
                }
                stamp([c[0] as u32, c[1] as u32, c[2] as u32], self.selected)
            }
        };
        self.apply_edit_mirrored(midx, edits);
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
            if ctrl {
                let (kc, kv, kx) = ui.ctx().input(|i| {
                    (
                        i.key_pressed(egui::Key::C),
                        i.key_pressed(egui::Key::V),
                        i.key_pressed(egui::Key::X),
                    )
                });
                if kc {
                    self.copy_selection();
                } else if kv {
                    self.paste_clipboard();
                } else if kx {
                    self.cut_selection();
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
            // Brush modes (hotkey parity): V vox, F face, B box, L geo-line, N region select.
            let (kv, kf, kb, kl, kn, k7, k8) = ui.ctx().input(|i| {
                (
                    i.key_pressed(egui::Key::V),
                    i.key_pressed(egui::Key::F),
                    i.key_pressed(egui::Key::B),
                    i.key_pressed(egui::Key::L),
                    i.key_pressed(egui::Key::N),
                    i.key_pressed(egui::Key::Num7),
                    i.key_pressed(egui::Key::Num8),
                )
            });
            if kv {
                self.brush_mode = BrushMode::Vox;
            } else if kf {
                self.brush_mode = BrushMode::Face;
            } else if kb {
                self.brush_mode = BrushMode::Box;
            } else if kl {
                self.brush_mode = BrushMode::GeoLine;
            } else if kn {
                self.brush_mode = BrushMode::Select;
            }
            let (k5, ctrl5) = ui
                .ctx()
                .input(|i| (i.key_pressed(egui::Key::Num5), i.modifiers.ctrl));
            if k5 && ctrl5 {
                self.camera.azimuth_deg = -90.0;
                self.camera.elevation_deg = 0.0;
                self.status = "cam face (front)".into();
            } else if k5 {
                self.camera.target_offset = [0.0; 3];
                self.camera.zoom = 1.0;
                self.status = "cam focus".into();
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
                if self.icon_button(ui, 0, "Open").clicked() {
                    let p = PathBuf::from(&self.path_text);
                    self.load_from(&p);
                }
                if self.icon_button(ui, 1, "Save").clicked() {
                    let p = self
                        .current_path
                        .clone()
                        .unwrap_or_else(|| PathBuf::from(&self.path_text));
                    self.save_to_path(&p);
                }
                if self.icon_button(ui, 2, "New").clicked() {
                    let _ = std::fs::remove_file("autosave.vox");
                    *self = Self::default();
                    self.status = "new document".into();
                }
                if ui.button("Duplicate").clicked() {
                    let src = self
                        .current_path
                        .clone()
                        .unwrap_or_else(|| PathBuf::from(&self.path_text));
                    let stem = src
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "project".into());
                    let ext = src
                        .extension()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "vox".into());
                    let copy = src.with_file_name(format!("{stem}-copy.{ext}"));
                    match self.doc_bytes_for(&copy) {
                        Some(bytes) => match std::fs::write(&copy, &bytes) {
                            Ok(()) => self.status = format!("duplicated -> {}", copy.display()),
                            Err(e) => self.status = format!("duplicate failed: {e}"),
                        },
                        None => self.status = "duplicate: set a .vox/.ice path first".into(),
                    }
                }
                if ui.button("Delete File").clicked() {
                    match &self.current_path {
                        Some(p) => {
                            let trash = std::path::PathBuf::from(".trash");
                            let _ = std::fs::create_dir_all(&trash);
                            let dest = trash.join(p.file_name().unwrap_or_default());
                            match std::fs::rename(p, &dest) {
                                Ok(()) => {
                                    self.status = format!("moved {} to trash", p.display());
                                    self.current_path = None;
                                }
                                Err(e) => self.status = format!("delete failed: {e}"),
                            }
                        }
                        None => self.status = "delete: no file open".into(),
                    }
                }
                ui.separator();
                if self.icon_button(ui, 3, "Undo").clicked() && self.journal.undo(&mut self.doc) {
                    self.status = "undo".into();
                }
                if self.icon_button(ui, 4, "Redo").clicked() && self.journal.redo(&mut self.doc) {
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
                    egui::CollapsingHeader::new("Projects (current folder)")
                        .id_salt("projects")
                        .show(ui, |ui| {
                            let mut names: Vec<PathBuf> = std::fs::read_dir(".")
                                .map(|rd| {
                                    rd.flatten()
                                        .map(|e| e.path())
                                        .filter(|p| {
                                            matches!(
                                                p.extension().and_then(|e| e.to_str()),
                                                Some("vox" | "ice")
                                            )
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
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
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.paint_opts.edges, "Edges");
                        ui.checkbox(&mut self.paint_opts.grid, "Grid");
                        ui.checkbox(&mut self.paint_opts.frame, "Frame");
                        ui.checkbox(&mut self.paint_opts.wireframe, "Wireframe");
                        ui.checkbox(&mut self.paint_opts.constant_shading, "Constant");
                        ui.checkbox(&mut self.paint_opts.axes, "Axes");
                    });
                    ui.label("Brush mode:");
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut self.brush_mode, BrushMode::Vox, "Vox [V]");
                        ui.selectable_value(&mut self.brush_mode, BrushMode::Box, "Box [B]");
                        ui.selectable_value(&mut self.brush_mode, BrushMode::Face, "Face [F]");
                        ui.selectable_value(&mut self.brush_mode, BrushMode::GeoLine, "Line [L]");
                        ui.selectable_value(&mut self.brush_mode, BrushMode::GeoCircle, "Circle");
                        ui.selectable_value(&mut self.brush_mode, BrushMode::Select, "Select [N]");
                        ui.selectable_value(
                            &mut self.brush_mode,
                            BrushMode::Pattern,
                            "Pattern [P]",
                        );
                        ui.selectable_value(&mut self.brush_mode, BrushMode::Marquee, "Marquee");
                    });
                    ui.add(egui::Slider::new(&mut self.brush_size, 1..=16).text("Brush size"));
                    ui.checkbox(&mut self.sphere_brush, "Sphere brush stamp");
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
                    }
                    if self.brush_mode == BrushMode::Select {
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
                    ui.heading(self.tr("Transform"));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Flip X").clicked() {
                            self.apply_transform("Flip X", |m| vox_core::transform::flip(m, 0));
                        }
                        if ui.button("Flip Z").clicked() {
                            self.apply_transform("Flip Z", |m| vox_core::transform::flip(m, 2));
                        }
                        if ui.button("Rot90 Z").clicked() {
                            self.apply_transform("Rot90 Z", |m| {
                                vox_core::transform::rot90(m, 2, 1)
                            });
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
                    ui.horizontal_wrapped(|ui| {
                        let midx = self.selection_model;
                        let prim = |ui: &mut egui::Ui, app: &mut Self, label: &str, kind: &str| {
                            if ui.button(label).clicked() {
                                let Some(m) = app.doc.models.get(midx).cloned() else {
                                    return;
                                };
                                let s = m.size();
                                let center =
                                    [s[0] as f32 / 2.0, s[1] as f32 / 2.0, s[2] as f32 / 2.0];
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
                                    _ => vox_core::ops::noise_edits(
                                        &m,
                                        7,
                                        (app.brush_size * 2) as f32,
                                        0.6,
                                        idx,
                                    ),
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
                    ui.separator();
                    ui.heading("Voxel Shader (XS)");
                    ui.add(egui::TextEdit::singleline(&mut self.xs_path).desired_width(200.0));
                    if ui.button("Execute Shader").clicked() {
                        self.execute_xs();
                    }
                    ui.separator();
                    ui.heading(self.tr("Scene"));
                    match vox_core::scene::parse_scene(&self.doc.raw_chunks) {
                        Ok(graph) => {
                            egui::ScrollArea::vertical()
                                .max_height(150.0)
                                .show(ui, |ui| {
                                    // Hierarchical outline: roots first, depth-indented,
                                    // collapsed groups hide their subtree.
                                    let mut flat: Vec<(&vox_core::scene::Node, usize)> = Vec::new();
                                    {
                                        use std::collections::HashSet;
                                        fn walk<'a>(
                                            graph: &'a vox_core::scene::SceneGraph,
                                            id: i32,
                                            depth: usize,
                                            collapsed: &HashSet<i32>,
                                            visited: &mut HashSet<i32>,
                                            out: &mut Vec<(&'a vox_core::scene::Node, usize)>,
                                        ) {
                                            if !visited.insert(id) {
                                                return;
                                            }
                                            let Some(node) = graph.node(id) else { return };
                                            out.push((node, depth));
                                            if !collapsed.contains(&id) {
                                                for c in graph.children_of(id) {
                                                    walk(
                                                        graph,
                                                        c,
                                                        depth + 1,
                                                        collapsed,
                                                        visited,
                                                        out,
                                                    );
                                                }
                                            }
                                        }
                                        let mut visited: HashSet<i32> = HashSet::new();
                                        let roots: Vec<i32> = graph
                                            .nodes
                                            .iter()
                                            .filter(|n| graph.root_id() == Some(n.id()))
                                            .map(|n| n.id())
                                            .collect();
                                        for r in &roots {
                                            walk(
                                                &graph,
                                                *r,
                                                0,
                                                &self.collapsed_groups,
                                                &mut visited,
                                                &mut flat,
                                            );
                                        }
                                        for n in &graph.nodes {
                                            walk(
                                                &graph,
                                                n.id(),
                                                0,
                                                &self.collapsed_groups,
                                                &mut visited,
                                                &mut flat,
                                            );
                                        }
                                    }
                                    for (n, depth) in flat {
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
                                        let shift = ui.ctx().input(|i| i.modifiers.shift);
                                        let in_multi = self.multi_sel.contains(&n.id());
                                        ui.horizontal(|ui| {
                                            ui.label("  ".repeat(depth));
                                            if matches!(n, vox_core::scene::Node::Group { .. }) {
                                                let is_collapsed =
                                                    self.collapsed_groups.contains(&n.id());
                                                if ui
                                                    .button(if is_collapsed { ">" } else { "v" })
                                                    .clicked()
                                                {
                                                    if is_collapsed {
                                                        self.collapsed_groups.remove(&n.id());
                                                    } else {
                                                        self.collapsed_groups.insert(n.id());
                                                    }
                                                }
                                            }
                                            if ui
                                                .selectable_label(
                                                    self.selected_node == Some(n.id()) || in_multi,
                                                    format!("[{kind}] {label}{name}"),
                                                )
                                                .clicked()
                                            {
                                                if shift {
                                                    if in_multi {
                                                        self.multi_sel.retain(|x| *x != n.id());
                                                    } else {
                                                        self.multi_sel.push(n.id());
                                                    }
                                                } else {
                                                    self.selected_node = Some(n.id());
                                                    self.multi_sel.clear();
                                                }
                                            }
                                        });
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
                                                child_id,
                                                ..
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
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Duplicate").clicked() {
                                    if let Some(tid) = self.selected_node {
                                        // Source model id from the shape this transform points to.
                                        let src_mid = graph.node(tid).and_then(|n| {
                                            if let vox_core::scene::Node::Transform {
                                                child_id,
                                                ..
                                            } = n
                                            {
                                                graph.node(*child_id).and_then(|s| {
                                                    if let vox_core::scene::Node::Shape {
                                                        models,
                                                        ..
                                                    } = s
                                                    {
                                                        models.first().map(|m| m.0)
                                                    } else {
                                                        None
                                                    }
                                                })
                                            } else {
                                                None
                                            }
                                        });
                                        if let Some(mid) = src_mid {
                                            if let Some(src_model) =
                                                self.doc.models.get(mid as usize).cloned()
                                            {
                                                let size = src_model.size();
                                                let voxels: Vec<VoxelEdit> = src_model
                                                    .voxels()
                                                    .map(|v| VoxelEdit {
                                                        x: v.x,
                                                        y: v.y,
                                                        z: v.z,
                                                        index: v.index,
                                                    })
                                                    .collect();
                                                let _ = vox_core::apply(
                                                    &mut self.doc,
                                                    &mut self.journal,
                                                    &Command::AddModel { size },
                                                );
                                                let new_id = (self.doc.models.len() - 1) as i32;
                                                let _ = vox_core::apply(
                                                    &mut self.doc,
                                                    &mut self.journal,
                                                    &Command::ReplaceModel {
                                                        model: new_id as usize,
                                                        size,
                                                        voxels,
                                                    },
                                                );
                                                let mut new_tid: Option<i32> = None;
                                                self.apply_scene_op("Duplicate", |g| {
                                                    new_tid = vox_core::world::duplicate_object(
                                                        g,
                                                        tid,
                                                        new_id,
                                                        [4, 0, 0],
                                                    );
                                                    new_tid.is_some()
                                                });
                                                if let Some(nt) = new_tid {
                                                    self.selected_node = Some(nt);
                                                }
                                            }
                                        }
                                    }
                                }
                                if ui.button("Hide/Show").clicked() {
                                    if let Some(id) = self.selected_node {
                                        let cur =
                                            graph.node(id).map(|n| n.is_hidden()).unwrap_or(false);
                                        self.apply_scene_op("hide toggle", |g| {
                                            vox_core::world::set_node_hidden(g, id, !cur);
                                            true
                                        });
                                    }
                                }
                                if ui.button("Ground").clicked() {
                                    if let Some(id) = self.selected_node {
                                        let msize = self.selected_model_size(&graph, id);
                                        self.apply_scene_op("align ground", |g| {
                                            vox_core::world::align_transform(
                                                g,
                                                id,
                                                vox_core::world::AlignMode::Ground,
                                                msize,
                                            )
                                        });
                                    }
                                }
                                if ui.button("Center XZ").clicked() {
                                    if let Some(id) = self.selected_node {
                                        let msize = self.selected_model_size(&graph, id);
                                        self.apply_scene_op("align center", |g| {
                                            vox_core::world::align_transform(
                                                g,
                                                id,
                                                vox_core::world::AlignMode::CenterXZ,
                                                msize,
                                            )
                                        });
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Ref Duplicate").clicked() {
                                    if let Some(tid) = self.selected_node {
                                        let src_mid = self.selected_model_size(&graph, tid);
                                        let _ = src_mid;
                                        let mid_id = graph.node(tid).and_then(|n| {
                                            if let vox_core::scene::Node::Transform {
                                                child_id,
                                                ..
                                            } = n
                                            {
                                                graph.node(*child_id).and_then(|s| {
                                                    if let vox_core::scene::Node::Shape {
                                                        models,
                                                        ..
                                                    } = s
                                                    {
                                                        models.first().map(|m| m.0)
                                                    } else {
                                                        None
                                                    }
                                                })
                                            } else {
                                                None
                                            }
                                        });
                                        if let Some(mid) = mid_id {
                                            let mut new_tid: Option<i32> = None;
                                            self.apply_scene_op("Ref Duplicate", |g| {
                                                new_tid = vox_core::world::duplicate_object(
                                                    g,
                                                    tid,
                                                    mid,
                                                    [4, 0, 0],
                                                );
                                                new_tid.is_some()
                                            });
                                            if let Some(nt) = new_tid {
                                                self.selected_node = Some(nt);
                                            }
                                        }
                                    }
                                }
                                if ui.button("Group").clicked() {
                                    let ids: Vec<i32> = if self.multi_sel.is_empty() {
                                        self.selected_node.into_iter().collect()
                                    } else {
                                        self.multi_sel.clone()
                                    };
                                    if !ids.is_empty() {
                                        let mut gid_new: Option<i32> = None;
                                        self.apply_scene_op("Group", |g| {
                                            let gid =
                                                vox_core::world::group_nodes(g, &ids, "group");
                                            gid_new = Some(gid);
                                            true
                                        });
                                        if let Some(gid) = gid_new {
                                            self.selected_node = Some(gid);
                                        }
                                        self.multi_sel.clear();
                                    }
                                }
                                if ui.button("Ungroup").clicked() {
                                    if let Some(id) = self.selected_node {
                                        self.apply_scene_op("Ungroup", |g| {
                                            vox_core::world::ungroup(g, id)
                                        });
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Flip Object").clicked() {
                                    if let Some(id) = self.selected_node {
                                        self.apply_scene_op("Flip Object", |g| {
                                            vox_core::world::flip_transform(g, id, 0)
                                        });
                                    }
                                }
                                if ui.button("Copy Transform").clicked() {
                                    if let Some(id) = self.selected_node {
                                        if let Some(vox_core::scene::Node::Transform {
                                            frames,
                                            ..
                                        }) = graph.node(id)
                                        {
                                            if let Some(f) = frames.first() {
                                                self.copied_transform =
                                                    Some((f.rotation, f.translation));
                                                self.status = "transform copied".into();
                                            }
                                        }
                                    }
                                }
                                if ui.button("Paste Transform").clicked() {
                                    if let (Some(id), Some((rot, tr))) =
                                        (self.selected_node, self.copied_transform)
                                    {
                                        self.apply_scene_op("Paste Transform", |g| {
                                            vox_core::world::set_transform_frame0(g, id, rot, tr)
                                        });
                                    }
                                }
                                if ui.button("Bring First").clicked() {
                                    if let Some(id) = self.selected_node {
                                        self.apply_scene_op("Bring First", |g| {
                                            vox_core::world::reorder_object(g, id, true)
                                        });
                                    }
                                }
                                if ui.button("Bring Last").clicked() {
                                    if let Some(id) = self.selected_node {
                                        self.apply_scene_op("Bring Last", |g| {
                                            vox_core::world::reorder_object(g, id, false)
                                        });
                                    }
                                }
                            });
                            // Numeric position of the selected transform.
                            if let Some(id) = self.selected_node {
                                if self.synced_node != Some(id) {
                                    if let Some(vox_core::scene::Node::Transform {
                                        frames, ..
                                    }) = graph.node(id)
                                    {
                                        if let Some(f) = frames.first() {
                                            self.pos_buf = f.translation;
                                        }
                                    }
                                    self.synced_node = Some(id);
                                }
                                ui.horizontal(|ui| {
                                    ui.label("Pos:");
                                    let mut changed = false;
                                    for (axis, name) in [(0, "X"), (1, "Y"), (2, "Z")] {
                                        let resp = ui.add(
                                            egui::DragValue::new(&mut self.pos_buf[axis])
                                                .prefix(name),
                                        );
                                        if resp.drag_stopped() {
                                            changed = true;
                                        }
                                    }
                                    if changed {
                                        let t = self.pos_buf;
                                        self.apply_scene_op("Set position", |g| {
                                            vox_core::world::set_transform_translation(g, id, t)
                                        });
                                    }
                                });
                            }
                            ui.label("Layers:");
                            for layer in &graph.layers {
                                ui.horizontal(|ui| {
                                    let hidden = layer.is_hidden();
                                    if ui.button(if hidden { "Show" } else { "Hide" }).clicked() {
                                        let lid = layer.id;
                                        self.apply_scene_op("toggle layer", |g| {
                                            vox_core::world::set_layer_hidden(g, lid, !hidden)
                                        });
                                    }
                                    let label = format!(
                                        "#{} {}{}",
                                        layer.id,
                                        layer.name().unwrap_or(""),
                                        if hidden { " (hidden)" } else { "" }
                                    );
                                    if ui
                                        .selectable_label(self.selected_layer == layer.id, label)
                                        .clicked()
                                    {
                                        self.selected_layer = layer.id;
                                    }
                                });
                            }
                            ui.horizontal(|ui| {
                                if ui.button("Assign Sel. to Layer").clicked() {
                                    if let Some(id) = self.selected_node {
                                        let lid = self.selected_layer;
                                        self.apply_scene_op("assign layer", |g| {
                                            vox_core::world::set_node_layer(g, id, lid)
                                        });
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.layer_name_buf)
                                        .desired_width(120.0)
                                        .hint_text("layer name"),
                                );
                                if ui.button("Rename Layer").clicked() {
                                    let lid = self.selected_layer;
                                    let name = self.layer_name_buf.clone();
                                    self.apply_scene_op("rename layer", |g| {
                                        vox_core::world::rename_layer(g, lid, &name)
                                    });
                                }
                            });
                            let anims = vox_core::world::animation_models(&graph);
                            if !anims.is_empty() {
                                ui.label(format!("Animation: {} frame(s)", anims.len()));
                                if self.anim_frame >= anims.len() {
                                    self.anim_frame = 0;
                                }
                                let mut f = self.anim_frame as f32;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut f, 0.0..=((anims.len() - 1) as f32))
                                            .text("Frame"),
                                    )
                                    .changed()
                                {
                                    self.anim_frame = f as usize;
                                }
                                ui.horizontal(|ui| {
                                    if ui.button("Prev").clicked() {
                                        self.anim_frame = self
                                            .anim_frame
                                            .checked_sub(1)
                                            .unwrap_or(anims.len() - 1);
                                    }
                                    if ui
                                        .button(if self.anim_playing { "Pause" } else { "Play" })
                                        .clicked()
                                    {
                                        self.anim_playing = !self.anim_playing;
                                        self.last_anim = None;
                                    }
                                    if ui.button("Next").clicked() {
                                        self.anim_frame = (self.anim_frame + 1) % anims.len();
                                    }
                                    ui.label(format!("{}/{}", self.anim_frame + 1, anims.len()));
                                });
                                ui.horizontal_wrapped(|ui| {
                                    let shift = ui.ctx().input(|i| i.modifiers.shift);
                                    for (i, (fr, _mid)) in anims.iter().enumerate() {
                                        if ui
                                            .selectable_label(
                                                self.anim_frame == i
                                                    || self.frame_multi.contains(&i),
                                                format!("F{fr}"),
                                            )
                                            .clicked()
                                        {
                                            if shift {
                                                if self.frame_multi.contains(&i) {
                                                    self.frame_multi.retain(|x| *x != i);
                                                } else {
                                                    self.frame_multi.push(i);
                                                }
                                            } else {
                                                self.anim_frame = i;
                                                self.frame_multi.clear();
                                            }
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui.button("Reverse Frames").clicked() {
                                        self.apply_scene_op(
                                            "Reverse Frames",
                                            vox_core::world::reverse_animation,
                                        );
                                    }
                                    if ui.button("Delete Sel Frames").clicked() {
                                        let mut targets = self.frame_multi.clone();
                                        targets.sort_by(|a, b| b.cmp(a));
                                        for f in targets {
                                            let cur =
                                                vox_core::scene::parse_scene(&self.doc.raw_chunks)
                                                    .map(|g| vox_core::world::animation_models(&g))
                                                    .unwrap_or_default();
                                            if let Some(&(fr, mid)) = cur.get(f) {
                                                let _ = vox_core::apply(
                                                    &mut self.doc,
                                                    &mut self.journal,
                                                    &Command::RemoveModel {
                                                        index: mid as usize,
                                                    },
                                                );
                                                self.apply_scene_op("Delete Frame", |g| {
                                                    vox_core::world::remove_animation_frame(
                                                        g, fr, mid,
                                                    )
                                                });
                                            }
                                        }
                                        self.frame_multi.clear();
                                        self.anim_frame = 0;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui.button("Add Frame").clicked() {
                                        if let Some(&(_, cur_mid)) = anims.get(self.anim_frame) {
                                            if let Some(src_model) =
                                                self.doc.models.get(cur_mid as usize).cloned()
                                            {
                                                let size = src_model.size();
                                                let voxels: Vec<VoxelEdit> = src_model
                                                    .voxels()
                                                    .map(|v| VoxelEdit {
                                                        x: v.x,
                                                        y: v.y,
                                                        z: v.z,
                                                        index: v.index,
                                                    })
                                                    .collect();
                                                let _ = vox_core::apply(
                                                    &mut self.doc,
                                                    &mut self.journal,
                                                    &Command::AddModel { size },
                                                );
                                                let new_id = (self.doc.models.len() - 1) as i32;
                                                let _ = vox_core::apply(
                                                    &mut self.doc,
                                                    &mut self.journal,
                                                    &Command::ReplaceModel {
                                                        model: new_id as usize,
                                                        size,
                                                        voxels,
                                                    },
                                                );
                                                self.apply_scene_op("Add Frame", |g| {
                                                    vox_core::world::add_animation_frame(g, new_id)
                                                });
                                                self.anim_frame = anims.len();
                                            }
                                        }
                                    }
                                    if ui.button("Delete Frame").clicked() {
                                        if let Some(&(fr, mid)) = anims.get(self.anim_frame) {
                                            let _ = vox_core::apply(
                                                &mut self.doc,
                                                &mut self.journal,
                                                &Command::RemoveModel {
                                                    index: mid as usize,
                                                },
                                            );
                                            self.apply_scene_op("Delete Frame", |g| {
                                                vox_core::world::remove_animation_frame(g, fr, mid)
                                            });
                                            if self.anim_frame >= anims.len().saturating_sub(1)
                                                && self.anim_frame > 0
                                            {
                                                self.anim_frame -= 1;
                                            }
                                        }
                                    }
                                });
                            }
                        }
                        Err(e) => {
                            ui.label(format!("scene unavailable: {e}"));
                        }
                    }
                    ui.separator();
                    ui.heading(self.tr("Palette"));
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
                                    let shift = ui.ctx().input(|i| i.modifiers.shift);
                                    if shift {
                                        match self.swap_first {
                                            Some(first) if first != idx => {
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
                                    }
                                    self.selected = idx;
                                }
                                if i % 16 == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.label(format!("selected index {}", self.selected));
                    ui.horizontal(|ui| {
                        ui.label("Picker:");
                        let mut rgb = [
                            self.picker_color.r(),
                            self.picker_color.g(),
                            self.picker_color.b(),
                        ];
                        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                            self.picker_color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                            self.commit_picker();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for i in 0..4 {
                            if ui.button(format!("Pal{i}")).clicked() {
                                let pal = vox_core::palette::generated_palettes()[i].clone();
                                let entries: Vec<[u8; 4]> =
                                    pal.entries().iter().map(|c| [c.r, c.g, c.b, c.a]).collect();
                                self.apply_palette_entries(entries, &format!("Palette {i}"));
                            }
                        }
                        if ui.button("Sort Hue").clicked() {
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
                        if ui.button("Mask Unused").clicked() {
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
                        if ui.button("Random").clicked() {
                            let mut state = 0x5EEDu64;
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
                        if ui.button("Gradient").clicked() {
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
                                let idx =
                                    ((self.selected as usize + step as usize - 1) % 255 + 1) as u8;
                                entries[idx as usize] = [
                                    (from.r as f32 + (to.r as f32 - from.r as f32) * t).round()
                                        as u8,
                                    (from.g as f32 + (to.g as f32 - from.g as f32) * t).round()
                                        as u8,
                                    (from.b as f32 + (to.b as f32 - from.b as f32) * t).round()
                                        as u8,
                                    255,
                                ];
                            }
                            self.apply_palette_entries(entries, "Gradient");
                        }
                        ui.label("Shift+click swatch twice = swap");
                        if ui.button("Select by Color").clicked() {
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
                                .hint_text("palette.png/.act"),
                        );
                        if ui.button("Load Palette").clicked() {
                            let p = std::path::PathBuf::from(&self.palette_path);
                            match std::fs::read(&p) {
                                Ok(bytes) => {
                                    let parsed =
                                        if p.extension().and_then(|e| e.to_str()) == Some("act") {
                                            vox_formats::act::parse_act(&bytes)
                                                .map_err(|e| e.to_string())
                                        } else {
                                            vox_formats::palette_png::parse_palette_png(&bytes)
                                                .map_err(|e| e.to_string())
                                        };
                                    match parsed {
                                        Ok(pal) => {
                                            let entries: Vec<[u8; 4]> = pal
                                                .entries()
                                                .iter()
                                                .map(|c| [c.r, c.g, c.b, c.a])
                                                .collect();
                                            self.apply_palette_entries(entries, "Load palette");
                                        }
                                        Err(e) => self.status = format!("palette load failed: {e}"),
                                    }
                                }
                                Err(e) => self.status = format!("palette load failed: {e}"),
                            }
                        }
                        if ui.button("Save Palette").clicked() {
                            let p = std::path::PathBuf::from(&self.palette_path);
                            let bytes: Option<Vec<u8>> = if p.extension().and_then(|e| e.to_str())
                                == Some("act")
                            {
                                Some(vox_formats::act::palette_to_act(&self.doc.palette).to_vec())
                            } else {
                                vox_formats::palette_png::palette_to_png(&self.doc.palette).ok()
                            };
                            match bytes {
                                Some(b) => match std::fs::write(&p, &b) {
                                    Ok(()) => {
                                        self.status = format!("palette saved to {}", p.display())
                                    }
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
                                    egui::TextEdit::singleline(&mut self.notes_buf[i])
                                        .desired_width(220.0),
                                );
                                if resp.lost_focus() {
                                    let text = self.notes_buf[i].clone();
                                    let cmd = Command::SetNote { index: i, text };
                                    if let Err(e) =
                                        vox_core::apply(&mut self.doc, &mut self.journal, &cmd)
                                    {
                                        self.status = format!("note refused: {e}");
                                    } else {
                                        self.render_tex = None;
                                    }
                                }
                            }
                        });
                    ui.separator();
                    ui.heading(self.tr("Material"));
                    ui.horizontal(|ui| {
                        ui.label("Type:");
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
                    if ui.button("Apply Material").clicked() {
                        self.commit_material();
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Copy Material").clicked() {
                            if let Some(m) = self
                                .doc
                                .materials
                                .get((self.selected as usize).saturating_sub(1))
                            {
                                self.mat_clipboard = Some(m.props.clone());
                                self.status = "material copied".into();
                            }
                        }
                        if ui.button("Paste Material").clicked() {
                            if let Some(props) = self.mat_clipboard.clone() {
                                let cmd = Command::SetMaterial {
                                    id: self.selected as u16,
                                    props,
                                };
                                match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
                                    Ok(_) => {
                                        self.status = "material pasted".into();
                                        self.synced_selected = 0;
                                        self.render_tex = None;
                                    }
                                    Err(e) => self.status = format!("paste refused: {e}"),
                                }
                            }
                        }
                        if ui.button("Reset Material").clicked() {
                            let id = self.selected as u16;
                            let cmd = Command::SetMaterial {
                                id,
                                props: vox_core::Material::new(id).props,
                            };
                            if vox_core::apply(&mut self.doc, &mut self.journal, &cmd).is_ok() {
                                self.synced_selected = 0;
                                self.status = "material reset to diffuse".into();
                            }
                        }
                    });
                    ui.separator();
                    ui.heading(self.tr("Camera"));
                    ui.add(
                        egui::Slider::new(&mut self.camera.azimuth_deg, -180.0..=180.0).text("Yaw"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.camera.elevation_deg, -85.0..=85.0)
                            .text("Pitch"),
                    );
                    ui.add(egui::Slider::new(&mut self.camera.zoom, 0.15..=8.0).text("Zoom"));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Iso").clicked() {
                            self.camera.azimuth_deg = 45.0;
                            self.camera.elevation_deg = 35.264;
                        }
                        if ui.button("Front").clicked() {
                            self.camera.azimuth_deg = -90.0;
                            self.camera.elevation_deg = 0.0;
                        }
                        if ui.button("Top").clicked() {
                            self.camera.azimuth_deg = 45.0;
                            self.camera.elevation_deg = 85.0;
                        }
                        if ui.button("Right").clicked() {
                            self.camera.azimuth_deg = 0.0;
                            self.camera.elevation_deg = 0.0;
                        }
                        if ui.button("Focus [5]").clicked() {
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
                        if ui.button("Save Slot [7]").clicked() {
                            self.cam_slots[self.cam_slot] = Some(self.camera);
                            self.status = format!("camera saved to slot {}", self.cam_slot);
                        }
                        if ui.button("Load Slot [8]").clicked() {
                            if let Some(cam) = self.cam_slots[self.cam_slot] {
                                self.camera = cam;
                                self.status = format!("camera loaded from slot {}", self.cam_slot);
                            }
                        }
                    });
                    ui.separator();
                    ui.separator();
                    ui.heading("Preferences");
                    ui.add(
                        egui::Slider::new(&mut self.prefs.mesh_scale, 0.01..=1.0)
                            .text("Mesh export scale"),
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
                    if ui.button("Reload Dictionary").clicked() {
                        self.dict = prefs::load_dict(&self.prefs.dict_path.clone());
                        self.status = format!("dictionary reloaded ({} entries)", self.dict.len());
                    }
                    if ui.button("Save Preferences").clicked() {
                        match prefs::save(&self.prefs) {
                            Ok(()) => {
                                self.status = format!(
                                    "preferences saved to {}",
                                    prefs::config_path().display()
                                )
                            }
                            Err(e) => self.status = format!("preferences save failed: {e}"),
                        }
                    }
                    ui.label("Camera: right-drag orbit · wheel zoom · WASDQE pan");
                    ui.label("1/2 prev/next color · Ctrl+Z/Y undo/redo · Ctrl+S save · F2 mode");
                });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            match self.mode {
                Mode::Model => {
                    let avail = ui.available_size();
                    let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
                    if !self.doc.models.is_empty() {
                        paint_scene(
                            ui,
                            rect,
                            &self.doc,
                            &self.camera,
                            (anim_count > 0).then_some(self.anim_frame as i32),
                            &self.paint_opts,
                        );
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
                    // Left-click / drag editing (marquee handled by drag bounds).
                    if self.brush_mode == BrushMode::Marquee {
                        if response.drag_started_by(PointerButton::Primary) {
                            self.marquee_start = response.interact_pointer_pos();
                        }
                        if response.drag_stopped_by(PointerButton::Primary) {
                            if let (Some(start), Some(end)) =
                                (self.marquee_start.take(), response.interact_pointer_pos())
                            {
                                self.finish_marquee(rect, start, end);
                            }
                        }
                    } else if response.clicked_by(PointerButton::Primary)
                        || response.dragged_by(PointerButton::Primary)
                    {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let (alt, shift) = ui.ctx().input(|i| (i.modifiers.alt, i.modifiers.shift));
                            let dragging = response.dragged_by(PointerButton::Primary)
                                && !response.clicked_by(PointerButton::Primary);
                            self.pick_and_apply(rect, pos, alt, shift, dragging);
                        }
                    }
                }
                Mode::Render => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Shape:");
                        ui.selectable_value(&mut self.render_shape, RenderShape::Cube, "Cube");
                        ui.selectable_value(&mut self.render_shape, RenderShape::Lego, "Lego");
                        ui.selectable_value(&mut self.render_shape, RenderShape::MarchingCubes, "Marching Cubes");
                        ui.selectable_value(&mut self.render_shape, RenderShape::Sphere, "Sphere");
                        ui.selectable_value(&mut self.render_shape, RenderShape::Cylinder, "Cylinder");
                        ui.add(egui::Slider::new(&mut self.render_size, 64..=1024).text("Size"));
                        if ui.checkbox(&mut self.render_pt, "Path Trace").changed() {
                            self.render_tex = None;
                        }
                        if self.render_pt {
                            ui.add(egui::Slider::new(&mut self.render_spp, 1..=256).text("SPP"));
                        }
                        if ui.button("Re-render").clicked() {
                            self.render_tex = None;
                        }
                        if ui.button("Snap PNG").clicked() {
                            if let Some(m) = self.doc.models.first().cloned() {
                                let f = self.render_current_frame(&m, self.render_size);
                                self.save_frame_png(&f, std::path::Path::new(&self.prefs.export_dir).join("snap.png").as_path(), "snap");
                            }
                        }
                        if ui.button("Turntable 12").clicked() {
                            if let Some(m) = self.doc.models.first().cloned() {
                                let mut last = String::new();
                                for i in 0..12u32 {
                                    let cam = vox_render::raycast::frame_camera(&m, i as f32 * 30.0, 20.0, 50.0);
                                    let f = vox_render::render_model(
                                        &m,
                                        &self.doc.palette,
                                        &cam,
                                        256,
                                        256,
                                        &vox_render::raycast::RenderOpts::default(),
                                    );
                                    let p = std::path::PathBuf::from(format!("{}/turntable_{i:02}.png", self.prefs.export_dir));
                                    if let Some(img) = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone()) {
                                        let _ = std::fs::create_dir_all(&self.prefs.export_dir);
                                        let _ = img.save(&p);
                                        last = p.display().to_string();
                                    }
                                }
                                self.status = format!("turntable: wrote 12 frames, last {last}");
                            }
                        }
                        if ui.button("Render Anim").clicked() {
                            let anims = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                                .map(|g| vox_core::world::animation_models(&g))
                                .unwrap_or_default();
                            if anims.is_empty() {
                                self.status = "anim render: no animation frames".into();
                            } else {
                                for (fr, mid) in &anims {
                                    if let Some(m) = self.doc.models.get(*mid as usize) {
                                        let f = self.render_current_frame(m, 256);
                                        let p = std::path::PathBuf::from(format!("{}/anim_{fr:02}.png", self.prefs.export_dir));
                                        if let Some(img) = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone()) {
                                            let _ = std::fs::create_dir_all(&self.prefs.export_dir);
                                            let _ = img.save(&p);
                                        }
                                    }
                                }
                                self.status = format!("anim render: wrote {} frame(s)", anims.len());
                            }
                        }
                    });
                    if self.render_tex.is_none() {
                        if let Some(model) = self.doc.models.first() {
                            let frame = self.render_current_frame(model, self.render_size);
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
                        ui.label("Raycast/PT previews: use vox-cli render-preview / render-pt for path tracing.");
                    } else {
                        ui.label("No model to render.");
                    }
                }
            }
        });
    }
}
