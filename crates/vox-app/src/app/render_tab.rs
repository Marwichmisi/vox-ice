//! Render tab: shape/PT controls, snap/turntable/anim exports and
//! progressive PT accumulation display (extracted from
//! central.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    pub(super) fn render_tab_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr_key(&self.dict, "Shape:"));
            ui.selectable_value(
                &mut self.render_shape,
                RenderShape::Cube,
                tr_key(&self.dict, "Cube"),
            );
            ui.selectable_value(
                &mut self.render_shape,
                RenderShape::Lego,
                tr_key(&self.dict, "Lego"),
            );
            ui.selectable_value(
                &mut self.render_shape,
                RenderShape::MarchingCubes,
                tr_key(&self.dict, "Marching Cubes"),
            );
            ui.selectable_value(
                &mut self.render_shape,
                RenderShape::Sphere,
                tr_key(&self.dict, "Sphere"),
            );
            ui.selectable_value(
                &mut self.render_shape,
                RenderShape::Cylinder,
                tr_key(&self.dict, "Cylinder"),
            );
            ui.selectable_value(
                &mut self.render_shape,
                RenderShape::Clay,
                tr_key(&self.dict, "Clay"),
            );
            ui.add(egui::Slider::new(&mut self.render_size, 64..=8192).text("Size"));
            // The `render_buffer` preference caps every
            // render/snap size produced from this tab.
            self.render_size = self.render_size.min(self.prefs.render_buffer.max(64));
            if ui
                .checkbox(&mut self.render_pt, tr_key(&self.dict, "Path Trace"))
                .changed()
            {
                self.render_tex = None;
            }
            if self.render_pt {
                ui.add(egui::Slider::new(&mut self.render_spp, 1..=256).text("SPP"));
            }
            if ui.button(tr_key(&self.dict, "Re-render")).clicked() {
                self.pt_accum = None;
                self.pt_passes = 0;
                self.render_tex = None;
            }
            if self.render_pt {
                let label = if self.pt_playing {
                    "Stop PT"
                } else {
                    "Play PT"
                };
                if ui.button(label).clicked() {
                    self.pt_playing = !self.pt_playing;
                    if self.pt_playing && self.pt_passes >= 256 {
                        self.pt_accum = None;
                        self.pt_passes = 0;
                    }
                }
            }
            if ui.button(tr_key(&self.dict, "Snap PNG")).clicked() {
                if let Some(m) = self.doc.models.first().cloned() {
                    let f = self.render_current_frame(&m, self.render_size, 0);
                    self.save_frame_png(
                        &f,
                        std::path::Path::new(&self.prefs.export_dir)
                            .join("snap.png")
                            .as_path(),
                        "snap",
                    );
                }
            }
            self.turntable_panel(ui);
            if ui.button(tr_key(&self.dict, "Render Anim")).clicked() {
                let anims = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                    .map(|g| vox_core::world::animation_models(&g))
                    .unwrap_or_default();
                if anims.is_empty() {
                    self.status = "anim render: no animation frames".into();
                } else {
                    let snap_size = 256u32.min(self.prefs.render_buffer.max(64));
                    let mut written = 0usize;
                    for (pos, (fr, mid)) in anims.iter().enumerate() {
                        if let Some((lo, hi)) = self.anim_range {
                            if pos < lo || pos > hi {
                                continue;
                            }
                        }
                        if let Some(m) = self.doc.models.get(*mid as usize) {
                            let f = self.render_current_frame(m, snap_size, 0);
                            let p = std::path::PathBuf::from(format!(
                                "{}/anim_{fr:02}.png",
                                self.prefs.export_dir
                            ));
                            if let Some(img) =
                                image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone())
                            {
                                let _ = std::fs::create_dir_all(&self.prefs.export_dir);
                                if img.save(&p).is_ok() {
                                    written += 1;
                                }
                            }
                        }
                    }
                    self.status = format!("anim render: wrote {written} frame(s)");
                }
            }
        });
        // Shape-specific parameters (lego inset / SDF cell size).
        ui.horizontal_wrapped(|ui| match self.render_shape {
            RenderShape::Lego => {
                ui.add(egui::Slider::new(&mut self.lego_inset, 0.0..=0.45).text("Lego inset"));
            }
            RenderShape::Sphere | RenderShape::Cylinder | RenderShape::Clay => {
                ui.add(egui::Slider::new(&mut self.cell_size, 0.5..=2.0).text("Cell size"));
            }
            _ => {}
        });
        if self.render_pt {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr_key(&self.dict, "Sun:"));
                ui.add(egui::Slider::new(&mut self.sun_pitch_deg, -85.0..=85.0).text("Pitch"));
                ui.add(egui::Slider::new(&mut self.sun_yaw_deg, -180.0..=180.0).text("Yaw"));
                ui.add(egui::Slider::new(&mut self.sun_radius_deg, 0.1..=10.0).text("Area deg"));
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
        }
        // Progressive PT accumulation (R-01): each frame adds
        // a seeded pass; reset on scene/shape/size change.
        let shape_disc = match self.render_shape {
            RenderShape::Cube => 0u8,
            RenderShape::Lego => 1,
            RenderShape::MarchingCubes => 2,
            RenderShape::Sphere => 3,
            RenderShape::Cylinder => 4,
            RenderShape::Clay => 5,
        };
        let sky_disc = match self.sky_mode {
            vox_render::SkyMode::Gradient => 0u64,
            vox_render::SkyMode::Uniform => 1,
            vox_render::SkyMode::Atmosphere => 2,
        };
        let light_hash = (self.sun_pitch_deg.to_bits() as u64)
            ^ ((self.sun_yaw_deg.to_bits() as u64) << 21)
            ^ ((self.sun_radius_deg.to_bits() as u64) << 42)
            ^ (sky_disc << 17)
            ^ ((self.render_spp as u64) << 7)
            ^ ((self.pt_bounces as u64) << 29)
            ^ ((self.pt_expo.to_bits() as u64) << 3);
        let cur_key = (self.doc.revision, shape_disc, self.render_size, light_hash);
        if self.pt_key != Some(cur_key) {
            self.pt_key = Some(cur_key);
            self.pt_accum = None;
            self.pt_passes = 0;
            self.pt_auto_done = false;
            self.render_tex = None;
        }
        if self.render_pt && self.pt_playing && self.pt_passes < 256 {
            if let Some(model) = self.doc.models.first().cloned() {
                // Linear HDR accumulation (no 8-bit requantization
                // per pass; film applied only for display).
                let size = self.render_size;
                let opts = self.pt_opts_for(self.pt_passes as u64);
                let cam = vox_render::raycast::frame_camera(&model, 45.0, 35.0, 50.0);
                let hdr = vox_render::render_path_hdr(
                    &model,
                    &self.doc.palette,
                    &self.doc.materials,
                    &cam,
                    size,
                    size,
                    &opts,
                );
                let n = (self.pt_passes + 1) as f32;
                let accum = self
                    .pt_accum
                    .get_or_insert_with(|| vec![[0.0f32; 3]; hdr.len()]);
                if accum.len() == hdr.len() {
                    for (i, px) in hdr.iter().enumerate() {
                        accum[i] = [
                            accum[i][0] + (px[0] - accum[i][0]) / n,
                            accum[i][1] + (px[1] - accum[i][1]) / n,
                            accum[i][2] + (px[2] - accum[i][2]) / n,
                        ];
                    }
                }
                self.pt_passes += 1;
                if self.pt_passes.is_multiple_of(4) || self.pt_passes >= 256 {
                    let mut display: Vec<[f32; 4]> = accum
                        .iter()
                        .zip(&hdr)
                        .map(|(c, h)| [c[0], c[1], c[2], h[3]])
                        .collect();
                    if self.oidn_auto && !self.pt_auto_done && self.pt_passes >= 256 {
                        self.pt_auto_done = true;
                        let resolved = vox_render::denoise_plugin::resolve_plugin(
                            &vox_render::denoise_plugin::plugin_dir(),
                            "intel_oidn",
                        )
                        .or_else(|| {
                            std::path::Path::new("intel_oidn.dll")
                                .is_file()
                                .then(|| std::path::PathBuf::from("intel_oidn.dll"))
                        });
                        match resolved {
                            Some(path)
                                if vox_render::denoise_plugin::denoise_oidn(
                                    &mut display,
                                    size,
                                    size,
                                    &path,
                                ) =>
                            {
                                self.status = format!("oidn auto: denoised via {}", path.display());
                            }
                            _ => {
                                self.status =
                                    "oidn auto: plugin unavailable, kept raw accumulation".into();
                            }
                        }
                    }
                    let mut frame = vox_render::apply_film(&display, size, size, &opts);
                    if self.pt_edge {
                        crate::app::render_frame::edge_darken(&mut frame);
                    }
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
                if self.pt_passes < 256 {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(16));
                }
            }
        } else if self.render_tex.is_none() {
            if let Some(model) = self.doc.models.first() {
                let frame = self.render_current_frame(model, self.render_size, 0);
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
        if self.render_pt {
            ui.label(format!(
                "progressive PT: {} pass(es) accumulated{}",
                self.pt_passes,
                if self.pt_playing { " (playing)" } else { "" }
            ));
        }
        if let Some(tex) = &self.render_tex {
            ui.add(egui::Image::new((tex.id(), egui::vec2(512.0, 512.0))));
            ui.label(
                "Raycast/PT previews: use vox-cli render-preview / render-pt for path tracing.",
            );
        } else {
            ui.label(tr_key(&self.dict, "No model to render."));
        }
    }
}
