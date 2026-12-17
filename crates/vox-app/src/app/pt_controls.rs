//! Path-tracing control rows (sun/sky/IBL, budgets, film,
//! projection, display toggles). Extracted from render_tab.rs.

use super::*;

impl VoxIceApp {
    pub(super) fn pt_controls_panel(&mut self, ui: &mut egui::Ui) {
        if self.render_pt {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr_key(&self.dict, "Sun:"));
                ui.add(egui::Slider::new(&mut self.sun_pitch_deg, -85.0..=85.0).text("Pitch"));
                ui.add(egui::Slider::new(&mut self.sun_yaw_deg, -180.0..=180.0).text("Yaw"));
                ui.add(egui::Slider::new(&mut self.sun_radius_deg, 0.1..=10.0).text("Area deg"));
                color3_button(ui, "Sun color", &mut self.sun_color_v);
                color3_button(ui, "Sky top", &mut self.sky_top_v);
                color3_button(ui, "Sky bottom", &mut self.sky_bottom_v);
                ui.label(tr_key(&self.dict, "Sky:"));
                ui.selectable_value(
                    &mut self.sky_mode,
                    vox_render::SkyMode::Gradient,
                    tr_key(&self.dict, "Gradient"),
                );
                ui.selectable_value(
                    &mut self.sky_mode,
                    vox_render::SkyMode::Uniform,
                    tr_key(&self.dict, "Uniform"),
                );
                ui.selectable_value(
                    &mut self.sky_mode,
                    vox_render::SkyMode::Atmosphere,
                    tr_key(&self.dict, "Atmosphere"),
                );
            });
            ui.horizontal(|ui| {
                ui.label("IBL:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ibl_path)
                        .desired_width(160.0)
                        .hint_text("environment .hdr"),
                );
                if ui.button("Load IBL").clicked() {
                    let path = std::path::PathBuf::from(&self.ibl_path);
                    match std::fs::read(&path) {
                        Ok(bytes) => match vox_formats::hdr::parse_hdr(&bytes) {
                            Ok(img) => {
                                self.ibl_map = Some(vox_render::IblMap {
                                    width: img.width,
                                    height: img.height,
                                    pixels: img.pixels,
                                });
                                self.pt_accum = None;
                                self.pt_passes = 0;
                                self.render_tex = None;
                                self.status = format!("IBL loaded ({}x{})", img.width, img.height);
                            }
                            Err(e) => self.status = format!("IBL parse failed: {e}"),
                        },
                        Err(e) => self.status = format!("IBL read failed: {e}"),
                    }
                }
                if self.ibl_map.is_some() {
                    ui.label("active");
                    if ui.button("Unload").clicked() {
                        self.ibl_map = None;
                        self.pt_accum = None;
                        self.pt_passes = 0;
                        self.render_tex = None;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.pt_grid, tr_key(&self.dict, "Grid"));
                ui.checkbox(&mut self.pt_ground, tr_key(&self.dict, "Ground"));
                ui.checkbox(&mut self.pt_sun, tr_key(&self.dict, "Shadow"));
                ui.checkbox(
                    &mut self.pt_transparent,
                    tr_key(&self.dict, "Transparent bg"),
                );
                ui.checkbox(&mut self.pt_edge, tr_key(&self.dict, "Edges"));
                ui.checkbox(
                    &mut self.pt_translucent,
                    tr_key(&self.dict, "Translucent shadow"),
                );
                ui.checkbox(&mut self.pt_sparse, tr_key(&self.dict, "Sparse volume"));
                ui.checkbox(&mut self.oidn_auto, tr_key(&self.dict, "OIDN auto"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr_key(&self.dict, "Bounces (-1 = inf):"));
                ui.add(
                    egui::DragValue::new(&mut self.pt_bounces)
                        .range(0..=64)
                        .prefix("all"),
                );
                ui.add(
                    egui::DragValue::new(&mut self.pt_diffuse_bounces)
                        .range(-1..=64)
                        .prefix("diff"),
                );
                ui.add(
                    egui::DragValue::new(&mut self.pt_specular_bounces)
                        .range(-1..=64)
                        .prefix("spec"),
                );
                ui.add(
                    egui::DragValue::new(&mut self.pt_scatter_bounces)
                        .range(-1..=64)
                        .prefix("scat"),
                );
                ui.label(tr_key(&self.dict, "Projection:"));
                ui.selectable_value(
                    &mut self.pt_projection,
                    vox_render::ProjMode::Perspective,
                    tr_key(&self.dict, "Persp"),
                );
                ui.selectable_value(
                    &mut self.pt_projection,
                    vox_render::ProjMode::Stereographic,
                    tr_key(&self.dict, "Stereo"),
                );
                ui.selectable_value(
                    &mut self.pt_projection,
                    vox_render::ProjMode::Panorama,
                    tr_key(&self.dict, "Pano"),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Slider::new(&mut self.pt_expo, 0.05..=4.0).text("Expo"));
                ui.add(egui::Slider::new(&mut self.pt_vignette, 0.0..=1.0).text("Vignette"));
                ui.add(egui::Slider::new(&mut self.pt_gamma, 0.1..=4.0).text("Gamma"));
                ui.checkbox(&mut self.pt_aces, tr_key(&self.dict, "ACES"));
                if self.render_shape != RenderShape::Cube {
                    ui.label(tr_key(
                        &self.dict,
                        "(PT ignores render shapes — raycast only)",
                    ));
                }
            });
            // Depth of field / bloom (R-06): mirrors CLI render-pt.
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Slider::new(&mut self.pt_dof_radius, 0.0..=2.0).text("DoF radius"));
                ui.add(egui::Slider::new(&mut self.pt_blades, 0..=12).text("Blades"));
                let mut focus_on = self.pt_focus.is_some();
                if ui.checkbox(&mut focus_on, "Focus").changed() {
                    self.pt_focus = if focus_on {
                        Some(self.pt_focus.unwrap_or(30.0))
                    } else {
                        None
                    };
                }
                if let Some(f) = &mut self.pt_focus {
                    ui.add(egui::Slider::new(f, 1.0..=500.0).text("Focus dist"));
                }
                ui.add(
                    egui::Slider::new(&mut self.pt_bloom_threshold, 0.0..=4.0).text("Bloom thr"),
                );
                ui.add(egui::Slider::new(&mut self.pt_bloom_strength, 0.0..=2.0).text("Bloom amt"));
            });
            // Atmosphere densities (reference `_atm`, mode 1 sky).
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Slider::new(&mut self.pt_atm_ray_d, 0.0..=1.0).text("Atm ray"));
                ui.add(egui::Slider::new(&mut self.pt_atm_mie_d, 0.0..=1.0).text("Atm mie"));
                ui.add(egui::Slider::new(&mut self.pt_atm_o3_d, 0.0..=1.0).text("Atm o3"));
                ui.add(egui::Slider::new(&mut self.pt_atm_mie_g, -0.8..=0.99).text("Atm g"));
            });
        }
    }
}

/// Linear-RGB color picker button (clamped to display range).
fn color3_button(ui: &mut egui::Ui, label: &str, v: &mut [f32; 3]) {
    let mut rgb = [
        (v[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (v[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (v[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ];
    ui.label(label);
    if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
        *v = [
            rgb[0] as f32 / 255.0,
            rgb[1] as f32 / 255.0,
            rgb[2] as f32 / 255.0,
        ];
    }
}
