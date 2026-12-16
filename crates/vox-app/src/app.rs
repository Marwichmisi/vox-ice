//! Vox Ice application state and panels (Phase 6 first slice).
//!
//! DA « Clair minéral chaud » (ADR-0001/Q6): warm light mineral surfaces,
//! terracotta accent. All edits go through `vox_core::Command` +
//! journal, so undo/redo, save and load share one code path with the CLI.

use std::path::PathBuf;

use egui::{Color32, PointerButton, Sense};
use vox_core::{Command, Document, Journal, Model, Rgba, VoxelEdit};

use crate::camera::{basis, ray_for_pointer, OrbitCamera};
use crate::viewport::paint_scene;

mod central;
mod console;
mod edit;
mod panels;
pub mod prefs;
mod scene_panel;
mod side;
mod ui;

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

/// Map a stored binding name ("T", "F5", "Space"...) back to a Key.
pub fn key_from_name(name: &str) -> Option<egui::Key> {
    use egui::Key;
    Some(match name {
        "Space" => Key::Space,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "Plus" => Key::Plus,
        "Minus" => Key::Minus,
        _ => {
            if name.len() == 1 {
                let c = name.chars().next().unwrap();
                match c {
                    'A' => Key::A,
                    'B' => Key::B,
                    'C' => Key::C,
                    'D' => Key::D,
                    'E' => Key::E,
                    'F' => Key::F,
                    'G' => Key::G,
                    'H' => Key::H,
                    'I' => Key::I,
                    'J' => Key::J,
                    'K' => Key::K,
                    'L' => Key::L,
                    'M' => Key::M,
                    'N' => Key::N,
                    'O' => Key::O,
                    'P' => Key::P,
                    'Q' => Key::Q,
                    'R' => Key::R,
                    'S' => Key::S,
                    'T' => Key::T,
                    'U' => Key::U,
                    'V' => Key::V,
                    'W' => Key::W,
                    'X' => Key::X,
                    'Y' => Key::Y,
                    'Z' => Key::Z,
                    '0' => Key::Num0,
                    '1' => Key::Num1,
                    '2' => Key::Num2,
                    '3' => Key::Num3,
                    '4' => Key::Num4,
                    '5' => Key::Num5,
                    '6' => Key::Num6,
                    '7' => Key::Num7,
                    '8' => Key::Num8,
                    '9' => Key::Num9,
                    _ => return None,
                }
            } else if name.starts_with('F') {
                match name.parse::<u32>().ok()? {
                    1 => Key::F1,
                    2 => Key::F2,
                    3 => Key::F3,
                    4 => Key::F4,
                    5 => Key::F5,
                    6 => Key::F6,
                    7 => Key::F7,
                    8 => Key::F8,
                    9 => Key::F9,
                    10 => Key::F10,
                    11 => Key::F11,
                    12 => Key::F12,
                    _ => return None,
                }
            } else {
                return None;
            }
        }
    })
}

/// Inverse of `key_from_name` for the supported subset.
pub fn key_name_of(k: egui::Key) -> String {
    use egui::Key;
    match k {
        Key::Space => "Space".into(),
        Key::Tab => "Tab".into(),
        Key::Backspace => "Backspace".into(),
        Key::Delete => "Delete".into(),
        Key::ArrowUp => "ArrowUp".into(),
        Key::ArrowDown => "ArrowDown".into(),
        Key::ArrowLeft => "ArrowLeft".into(),
        Key::ArrowRight => "ArrowRight".into(),
        Key::Plus => "Plus".into(),
        Key::Minus => "Minus".into(),
        Key::Num0 => "0".into(),
        Key::Num1 => "1".into(),
        Key::Num2 => "2".into(),
        Key::Num3 => "3".into(),
        Key::Num4 => "4".into(),
        Key::Num5 => "5".into(),
        Key::Num6 => "6".into(),
        Key::Num7 => "7".into(),
        Key::Num8 => "8".into(),
        Key::Num9 => "9".into(),
        other => format!("{other:?}"),
    }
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
    node_name_buf: String,
    synced_node: Option<i32>,
    drag_obj: Option<(i32, [f32; 3], [i32; 3])>,
    icon_texs: Option<Vec<egui::TextureHandle>>,
    hotkeys: std::collections::HashMap<String, String>,
    remap_target: Option<String>,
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
    pt_accum: Option<Vec<[f32; 3]>>,
    pt_passes: u32,
    pt_playing: bool,
    pt_key: Option<(u64, u8, u32)>,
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
            node_name_buf: String::new(),
            synced_node: None,
            drag_obj: None,
            icon_texs: None,
            hotkeys: prefs::load_hotkeys(),
            remap_target: None,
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
            pt_accum: None,
            pt_passes: 0,
            pt_playing: false,
            pt_key: None,
            last_saved_revision: 0,
            last_autosave: None,
        };
        app.dict = prefs::load_dict(&app.prefs.dict_path.clone());
        if app.dict.is_empty() {
            // Fall back to a dict.txt shipped next to the user config.
            if let Some(dir) = prefs::config_path().parent() {
                let candidate = dir.join("dict.txt");
                app.dict = prefs::load_dict(&candidate.to_string_lossy());
            }
        }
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
    fn tr(&self, key: &str) -> String {
        self.dict
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// Load a pattern file (vox/obj/png/jpg) as a new pattern model.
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

    fn key_for(&self, action: &str, default: egui::Key) -> egui::Key {
        self.hotkeys
            .get(action)
            .and_then(|n| key_from_name(n))
            .unwrap_or(default)
    }
}
