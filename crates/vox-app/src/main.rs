#![cfg_attr(windows, windows_subsystem = "windows")]

//! Vox Ice desktop application entry point.
//!
//! Composition root: eframe window (wgpu renderer per ADR-0001) hosting
//! the egui UI (`app.rs`), which drives `vox-core` commands, `vox-formats`
//! and `vox-ice` through `vox-ui`-style panels. The 3D viewport currently
//! paints with egui shapes (`viewport.rs`); the GPU meshing pass in
//! `vox-render` replaces it without changing this composition.

mod app;
mod camera;
mod pick;
mod viewport;

use app::VoxIceApp;

fn main() -> eframe::Result {
    // DA « Clair minéral chaud » tokens (ADR-0001, Q6): warm mineral
    // light surfaces, terracotta accent, dark warm-brown text.
    let icon: Option<egui::IconData> =
        image::load_from_memory(include_bytes!("../../../assets/icon-512.png"))
            .ok()
            .map(|img| {
                let rgba = img.to_rgba8();
                egui::IconData {
                    rgba: rgba.into_raw(),
                    width: img.width(),
                    height: img.height(),
                }
            });
    let mut options = eframe::NativeOptions::default();
    if let Some(icon) = icon {
        options.viewport = options.viewport.with_icon(icon);
    }
    options.viewport = options.viewport.with_inner_size([1280.0, 800.0]);
    eframe::run_native(
        "Vox Ice",
        options,
        Box::new(|cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_zoom_factor(app::prefs::load().ui_scale);
            let mut visuals = egui::Visuals::light();
            visuals.panel_fill = egui::Color32::from_rgb(244, 239, 230);
            visuals.window_fill = egui::Color32::from_rgb(244, 239, 230);
            visuals.extreme_bg_color = egui::Color32::from_rgb(237, 230, 218);
            visuals.faint_bg_color = egui::Color32::from_rgb(247, 243, 236);
            visuals.selection.bg_fill = egui::Color32::from_rgb(196, 90, 46);
            visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
            visuals.hyperlink_color = egui::Color32::from_rgb(179, 84, 30);
            visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(234, 226, 211);
            visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(226, 216, 198);
            visuals.widgets.active.bg_fill = egui::Color32::from_rgb(217, 190, 150);
            ctx.set_visuals(visuals);
            Ok(Box::new(VoxIceApp::default()))
        }),
    )
}
