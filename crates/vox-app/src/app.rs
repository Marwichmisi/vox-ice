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
mod edit_ops;
mod keymaps;
mod project;
use self::keymaps::{key_from_name, key_name_of};
mod console;
mod edit;
mod panels;
pub mod prefs;
mod render_frame;
mod scene_panel;
mod selection_ops;
mod shortcuts;
mod shortcuts_model;
mod shortcuts_world;
mod side;
mod timeline;
mod ui;
mod world_clip;
mod world_ops;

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
    pattern_tex: Option<egui::TextureHandle>,
    pattern_tex_model: Option<usize>,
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
    /// Custom animation playback/render range (frame positions).
    anim_range: Option<(usize, usize)>,
    /// Playback speed multiplier (frame interval = 120 ms / speed).
    anim_speed: f32,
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
    ior_v: f32,
    density_v: f32,
    palette_range: Option<(u8, u8)>,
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
            pattern_tex: None,
            pattern_tex_model: None,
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
            anim_range: None,
            anim_speed: 1.0,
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
            ior_v: 0.0,
            density_v: 0.0,
            palette_range: None,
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
        app.cam_slots = app.prefs.cam_slots;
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
