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
mod pt_controls;
#[cfg(test)]
mod tests;
use self::keymaps::{key_from_name, key_name_of};
mod console;
mod console_model;
mod console_scene;
mod console_world;
mod edit;
mod gizmo;
mod modify;
mod palette;
mod panels;
mod pattern;
mod pick_apply;
pub mod prefs;
mod render_frame;
mod render_tab;
mod scene_panel;
mod selection_ops;
mod shortcuts;
mod shortcuts_model;
mod shortcuts_world;
mod side;
mod timeline;
mod turntable;
mod turntable_job;
mod types;
mod ui;
mod world_clip;
pub(crate) mod world_ops;

use self::types::{
    BrushMode, MarqueeMode, Mode, ObjClipboard, Pick, RegionMode, RenderShape, Tool, WorldBrush,
};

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
    /// Primitive radius override for Modify/console prims
    /// (0 = quarter-model-size default).
    prim_radius: f32,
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
    obj_clipboards: Vec<ObjClipboard>,
    axis_x: bool,
    axis_y: bool,
    axis_z: bool,
    pattern_offset: [i32; 3],
    /// Last frame's central viewport rect (drop placement aims at
    /// its centre ground point; egui drop events carry no pointer).
    last_central_rect: Option<egui::Rect>,
    /// Last hover pointer position (drop placement prefers it when
    /// inside the central rect).
    last_pointer_pos: Option<egui::Pos2>,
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
    pt_grid: bool,
    pt_translucent: bool,
    pt_sparse: bool,
    lego_inset: f32,
    cell_size: f32,
    sun_pitch_deg: f32,
    sun_yaw_deg: f32,
    sun_radius_deg: f32,
    sun_color_v: [f32; 3],
    sky_top_v: [f32; 3],
    sky_bottom_v: [f32; 3],
    sky_mode: vox_render::SkyMode,
    turntable_frames: u32,
    turntable_angle_deg: f32,
    turntable_blur: bool,
    /// Background turntable job cancellation token (R-07); `Some`
    /// while a spawned job is running. `task stop` sets it.
    turntable_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    turntable_progress: std::sync::Arc<std::sync::Mutex<String>>,
    /// Background Render Anim job cancellation/progress (R-07).
    anim_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    anim_progress: std::sync::Arc<std::sync::Mutex<String>>,
    /// A window screenshot requested via Ctrl+6 lands here.
    snap_pending: std::sync::Arc<std::sync::Mutex<Option<egui::ColorImage>>>,
    /// Denoised frame produced by the console `denoise exec`,
    /// drained into `render_tex` by the next UI frame.
    denoise_pending: Option<vox_render::Frame>,
    /// Before/after pair for the OIDN comparison view (R-08):
    /// `denoise_before` is the raw film frame, `denoise_after` the
    /// filtered one; `denoise save` writes `denoise_after` when
    /// present instead of re-denoising.
    denoise_before: Option<vox_render::Frame>,
    denoise_after: Option<vox_render::Frame>,
    denoise_before_tex: Option<egui::TextureHandle>,
    /// Screen-pipette state: armed after Alt+click on a swatch (or
    /// the Pick Screen button) until the next click samples the
    /// captured window screenshot (PA-02; OS-desktop sampling is
    /// not available through egui/wgpu — deviation D-05).
    screen_pick_armed: bool,
    screen_shot: std::sync::Arc<std::sync::Mutex<Option<egui::ColorImage>>>,
    hex_buf: String,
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
    ri_v: f32,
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
    pt_key: Option<(u64, u8, u32, u64)>,
    pt_bounces: u32,
    pt_diffuse_bounces: i32,
    pt_specular_bounces: i32,
    pt_scatter_bounces: i32,
    pt_expo: f32,
    pt_vignette: f32,
    pt_aces: bool,
    pt_gamma: f32,
    /// Thin-lens DoF radius (0 = pinhole), aperture blades
    /// (0 = round), focus distance override (None = frame centre),
    /// bloom threshold/strength (threshold 0 = off) — R-06 app-side
    /// controls mirroring the CLI render-pt flags.
    pt_dof_radius: f32,
    pt_blades: u32,
    pt_focus: Option<f32>,
    pt_bloom_threshold: f32,
    pt_bloom_strength: f32,
    /// Atmosphere densities/asymmetry (reference `_atm` settings).
    pt_atm_ray_d: f32,
    pt_atm_mie_d: f32,
    pt_atm_o3_d: f32,
    pt_atm_mie_g: f32,
    pt_projection: vox_render::ProjMode,
    oidn_auto: bool,
    pt_auto_done: bool,
    ibl_path: String,
    ibl_map: Option<vox_render::IblMap>,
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
            prim_radius: 0.0,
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
            obj_clipboards: Vec::new(),
            axis_x: false,
            axis_y: false,
            axis_z: false,
            pattern_offset: [0; 3],
            last_central_rect: None,
            last_pointer_pos: None,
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
            pt_grid: true,
            pt_translucent: false,
            pt_sparse: false,
            lego_inset: 0.12,
            cell_size: 1.0,
            // Matches the historical default sun_dir [-0.45,-0.35,0.82].
            sun_pitch_deg: 55.2,
            sun_yaw_deg: -142.1,
            sun_radius_deg: 2.14,
            sun_color_v: [1.2, 1.05, 0.85],
            sky_top_v: [0.35, 0.55, 0.85],
            sky_bottom_v: [0.75, 0.78, 0.80],
            sky_mode: vox_render::SkyMode::Gradient,
            turntable_frames: 12,
            turntable_angle_deg: 30.0,
            turntable_blur: false,
            turntable_cancel: None,
            turntable_progress: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
            anim_cancel: None,
            anim_progress: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
            snap_pending: std::sync::Arc::new(std::sync::Mutex::new(None)),
            denoise_pending: None,
            denoise_before: None,
            denoise_after: None,
            denoise_before_tex: None,
            screen_pick_armed: false,
            screen_shot: std::sync::Arc::new(std::sync::Mutex::new(None)),
            hex_buf: String::new(),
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
            ri_v: 0.0,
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
            pt_bounces: 4,
            pt_diffuse_bounces: -1,
            pt_specular_bounces: -1,
            pt_scatter_bounces: -1,
            pt_expo: 1.0,
            pt_vignette: 0.0,
            pt_aces: false,
            pt_gamma: 2.2,
            pt_dof_radius: 0.0,
            pt_blades: 0,
            pt_focus: None,
            pt_bloom_threshold: 0.0,
            pt_bloom_strength: 0.7,
            pt_atm_ray_d: 0.4,
            pt_atm_mie_d: 0.4,
            pt_atm_o3_d: 0.0,
            pt_atm_mie_g: 0.85,
            pt_projection: vox_render::ProjMode::Perspective,
            oidn_auto: false,
            pt_auto_done: false,
            ibl_path: String::new(),
            ibl_map: None,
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
        } else {
            // Crash recovery (P-05): newest autosave among cwd,
            // workspace and export dirs (write side uses the
            // project folder, which startup cannot know yet).
            let candidates =
                Self::autosave_candidates(&app.prefs.workspace_dir, &app.prefs.export_dir);
            let newest = project::newest_autosave(&candidates, |p| {
                p.metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
            });
            if let Some(found) = newest.cloned() {
                app.load_from(&found);
                // Ctrl+S must not silently overwrite the autosave:
                // keep the recovered doc unnamed (Save As prompts).
                app.current_path = None;
                app.path_text.clear();
                app.status = format!(
                    "recovered {} — Ctrl+Shift+S (Save As) to keep, Ctrl+P to discard",
                    found.display()
                );
            }
        }
        app
    }
}

impl VoxIceApp {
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

/// Dictionary lookup with identity fallback (free function so
/// call sites can borrow `self.dict` disjointly from other fields,
/// e.g. inside `ui.checkbox(&mut self.flag, ...)`).
pub(super) fn tr_key(dict: &std::collections::HashMap<String, String>, key: &str) -> String {
    dict.get(key).cloned().unwrap_or_else(|| key.to_string())
}
