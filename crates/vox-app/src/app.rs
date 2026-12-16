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
    GeoSquare,
    GeoCircle,
    Select,
    Pattern,
    Marquee,
    /// XS shader brush (reference `b_mode code`, key C): applies the
    /// shader from the XS panel, committing only the brush region.
    Code,
}

/// World-editor brush (reference `b_obj`): move objects, marquee
/// object select, wrap placement, pattern placement (keys M/N/P).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorldBrush {
    Move,
    Marquee,
    Wrap,
    Pattern,
}

/// Marquee select flavour (reference `b_msel`): screen rect, brush
/// stroke, or 3D box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarqueeMode {
    Rect,
    Brush,
    Box,
}

/// Region-select flavour (reference `b_region`): same palette colour
/// everywhere, or the connected region (colour/geo, 4/8 neighbours).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegionMode {
    SameColor,
    Connected,
}

/// Snapshot of one copied world object (Ctrl+C/V/X in world editor).
#[derive(Clone)]
struct ObjClipboard {
    /// Cloned Transform node (frames/attrs), child id remapped on paste.
    transform: vox_core::scene::Node,
    /// Cloned Shape node (model list remapped on paste).
    shape: vox_core::scene::Node,
    /// Cloned bound model (used for deep paste).
    model: Model,
    /// Source model index (used for reference paste).
    src_model_id: i32,
    /// Parent group id at copy time, if any.
    parent_group: Option<i32>,
    /// true = paste gets a fresh model copy, false = shared reference.
    deep: bool,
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
    /// Entered scene-graph level (Tab/Shift+Tab `olevel`, W-02).
    entered_group: Option<i32>,
    world_brush: WorldBrush,
    obj_clipboard: Option<ObjClipboard>,
    axis_x: bool,
    axis_y: bool,
    axis_z: bool,
    pattern_offset: [i32; 3],
    brush_2d: bool,
    wrap_space: [i32; 3],
    region_mode: RegionMode,
    region_geo: bool,
    region_8: bool,
    /// Colour index under the last region-select click (Region Replace).
    region_seed: u8,
    size_buf: [u32; 3],
    size_buf_model: Option<usize>,
    marquee_mode: MarqueeMode,
    pt_edge: bool,
    pt_ground: bool,
    pt_sun: bool,
    pt_transparent: bool,
    /// A window screenshot requested via Ctrl+6 lands here.
    snap_pending: std::sync::Arc<std::sync::Mutex<Option<egui::ColorImage>>>,
    /// Persistent XS RNG state (reference VoxelShader command object;
    /// advanced once per shader apply, REA 09 §5).
    xs_rand_state: [u32; 4],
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
            entered_group: None,
            world_brush: WorldBrush::Move,
            obj_clipboard: None,
            axis_x: false,
            axis_y: false,
            axis_z: false,
            pattern_offset: [0; 3],
            brush_2d: false,
            wrap_space: [0; 3],
            region_mode: RegionMode::SameColor,
            region_geo: false,
            region_8: false,
            region_seed: 0,
            size_buf: [32; 3],
            size_buf_model: None,
            marquee_mode: MarqueeMode::Rect,
            pt_edge: false,
            pt_ground: true,
            pt_sun: true,
            pt_transparent: false,
            snap_pending: std::sync::Arc::new(std::sync::Mutex::new(None)),
            xs_rand_state: vox_core::xs::XS_RAND_SEED,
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

    /// Native open dialog (Ctrl+O / Open button) via rfd (verified
    /// via Context7; XDG Portal backend by default on Linux).
    fn open_dialog(&mut self) {
        let dir = self
            .current_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let picked = rfd::FileDialog::new()
            .add_filter("Voxel project", &["vox", "ice"])
            .set_directory(&dir)
            .pick_file();
        if let Some(p) = picked {
            self.load_from(&p);
        }
    }

    /// Native save-as dialog (Ctrl+Shift+S). Extension-less picks
    /// default to `.vox` (the reference project extension).
    fn save_as_dialog(&mut self) {
        let stem = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "model.vox".into());
        let dir = self
            .current_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let picked = rfd::FileDialog::new()
            .add_filter("Voxel project", &["vox", "ice"])
            .set_directory(&dir)
            .set_file_name(&stem)
            .save_file();
        if let Some(mut p) = picked {
            if p.extension().is_none() {
                p.set_extension("vox");
            }
            self.save_to_path(&p);
        }
    }

    /// Ctrl+P `new`: fresh document, autosave discarded.
    fn new_project(&mut self) {
        let _ = std::fs::remove_file("autosave.vox");
        *self = Self::default();
        self.status = "new document".into();
    }

    /// Ctrl+Shift+P `dup`: write `{stem}-copy.{ext}` beside the
    /// current file and open the copy.
    fn duplicate_project(&mut self) {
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
                Ok(()) => {
                    self.status = format!("duplicated -> {}", copy.display());
                    self.load_from(&copy);
                }
                Err(e) => self.status = format!("duplicate failed: {e}"),
            },
            None => self.status = "duplicate: set a .vox/.ice path first".into(),
        }
    }

    /// `snap scene` (key 6): raycast PNG of the first model.
    fn snap_scene_png(&mut self) {
        if let Some(m) = self.doc.models.first().cloned() {
            let size = self.render_size.min(self.prefs.render_buffer.max(64));
            let f = self.render_current_frame(&m, size, 0);
            self.save_frame_png(
                &f,
                std::path::Path::new(&self.prefs.export_dir)
                    .join("snap.png")
                    .as_path(),
                "snap",
            );
        } else {
            self.status = "snap: no model".into();
        }
    }

    /// `snap` (Ctrl+6): screenshot of the whole window (egui).
    fn snap_window(&mut self, ctx: &egui::Context) {
        let slot = self.snap_pending.clone();
        ctx.request_screenshot(move |img: std::sync::Arc<egui::ColorImage>| {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((*img).clone());
            }
        });
        self.status = "snap window: capturing…".into();
    }

    /// Drain a completed window screenshot into `export/window.png`.
    fn drain_window_snap(&mut self) {
        let img = self.snap_pending.lock().ok().and_then(|mut g| g.take());
        let Some(img) = img else { return };
        let [w, h] = img.size;
        let mut rgba = Vec::with_capacity(w * h * 4);
        for p in &img.pixels {
            rgba.extend_from_slice(&p.to_srgba_unmultiplied());
        }
        if let Some(raw) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
            let dir = std::path::PathBuf::from(&self.prefs.export_dir);
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("window.png");
            match raw.save(&path) {
                Ok(()) => self.status = format!("snap window: wrote {}", path.display()),
                Err(e) => self.status = format!("snap window failed: {e}"),
            }
        }
    }

    fn apply_replace_model(&mut self, new_model: Model, label: &str) {
        self.apply_replace_model_on(0, new_model, label);
    }

    fn apply_replace_model_on(&mut self, midx: usize, new_model: Model, label: &str) {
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
            model: midx,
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
            mirror: [self.mirror_x, self.mirror_y, self.mirror_z],
            axis: [self.axis_x, self.axis_y, self.axis_z],
            rand: vox_core::xs::xs_rand_step(&mut self.xs_rand_state),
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
        // Viewport selection/active-model sync (before the early
        // return below): rebuild the highlight set when its size or
        // the active model changed.
        self.paint_opts.active_model = self.selection_model;
        let cur_len = self.paint_opts.selection.as_ref().map(|s| s.len());
        if self.selection.is_empty() {
            self.paint_opts.selection = None;
        } else if cur_len != Some(self.selection.len()) {
            self.paint_opts.selection = Some(self.selection.clone());
        }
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

    /// Renderer material clipboard (`mtl_copy`, Ctrl+C in Render mode).
    fn material_copy(&mut self) {
        if let Some(m) = self
            .doc
            .materials
            .get((self.selected as usize).saturating_sub(1))
        {
            self.mat_clipboard = Some(m.props.clone());
            self.status = "material copied".into();
        }
    }

    /// Renderer material clipboard paste (`mtl_paste`, Ctrl+V).
    fn material_paste(&mut self) {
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

    /// Renderer material reset (`mtl_reset`, Ctrl+R).
    fn material_reset(&mut self) {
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
