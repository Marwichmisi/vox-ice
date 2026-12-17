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
                        self.pt_auto_done = false;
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
            // Background anim render (R-07): poll completion, then
            // Stop while running / spawn on click.
            if self.anim_cancel.is_some() {
                if let Ok(state) = self.anim_progress.lock() {
                    if state.starts_with("done:") || state.starts_with("cancelled:") {
                        let done_state = state.clone();
                        drop(state);
                        self.status = format!("anim render: {done_state}");
                        self.anim_cancel = None;
                    }
                }
            }
            if self.anim_cancel.is_some() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(250));
                if ui.button(tr_key(&self.dict, "Stop Anim Render")).clicked() {
                    if let Some(c) = &self.anim_cancel {
                        c.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.status = "anim render: cancelling…".into();
                }
            } else if ui.button(tr_key(&self.dict, "Render Anim")).clicked() {
                let anims = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                    .map(|g| vox_core::world::animation_models(&g))
                    .unwrap_or_default();
                if anims.is_empty() {
                    self.status = "anim render: no animation frames".into();
                } else {
                    let frames: Vec<(i32, Model)> = anims
                        .iter()
                        .enumerate()
                        .filter(|(pos, _)| match self.anim_range {
                            Some((lo, hi)) => *pos >= lo && *pos <= hi,
                            None => true,
                        })
                        .filter_map(|(_, (fr, mid))| {
                            self.doc
                                .models
                                .get(*mid as usize)
                                .cloned()
                                .map(|m| (*fr, m))
                        })
                        .collect();
                    let job = super::turntable_job::AnimJob {
                        frames,
                        palette: self.doc.palette.clone(),
                        materials: self.doc.materials.clone(),
                        shape: self.render_shape,
                        pt_opts: if self.render_pt {
                            Some(self.pt_opts_for(0))
                        } else {
                            None
                        },
                        pt_edge: self.pt_edge,
                        size: 256u32.min(self.prefs.render_buffer.max(64)),
                        ambient: self.prefs.ambient,
                        cell_size: self.cell_size,
                        lego_inset: self.lego_inset,
                        export_dir: self.prefs.export_dir.clone(),
                    };
                    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    if let Ok(mut prog) = self.anim_progress.lock() {
                        *prog = "running".into();
                    }
                    super::turntable_job::spawn_anim_job(
                        job,
                        cancel.clone(),
                        self.anim_progress.clone(),
                    );
                    self.anim_cancel = Some(cancel);
                    self.status = "anim render: running in background".into();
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
        self.pt_controls_panel(ui);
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
        let proj_disc = match self.pt_projection {
            vox_render::ProjMode::Perspective => 0u64,
            vox_render::ProjMode::Stereographic => 1,
            vox_render::ProjMode::Panorama => 2,
        };
        let mut light_hash = (self.sun_pitch_deg.to_bits() as u64)
            ^ ((self.sun_yaw_deg.to_bits() as u64) << 21)
            ^ ((self.sun_radius_deg.to_bits() as u64) << 42)
            ^ (sky_disc << 17)
            ^ ((self.render_spp as u64) << 7)
            ^ ((self.pt_bounces as u64) << 29)
            ^ ((self.pt_expo.to_bits() as u64) << 3)
            ^ ((self.pt_diffuse_bounces as u64) << 11)
            ^ ((self.pt_specular_bounces as u64) << 23)
            ^ ((self.pt_scatter_bounces as u64) << 35)
            ^ ((self.pt_vignette.to_bits() as u64) << 5)
            ^ ((self.pt_gamma.to_bits() as u64) << 13)
            ^ (proj_disc << 47)
            ^ ((self.sun_color_v[0].to_bits() as u64) << 1)
            ^ ((self.sky_top_v[1].to_bits() as u64) << 9)
            ^ ((self.sky_bottom_v[2].to_bits() as u64) << 25)
            ^ ((self.pt_dof_radius.to_bits() as u64) << 15)
            ^ ((self.pt_blades as u64) << 19)
            ^ ((self.pt_bloom_threshold.to_bits() as u64) << 31)
            ^ ((self.pt_bloom_strength.to_bits() as u64) << 39)
            ^ (self
                .pt_focus
                .map(|f| (f.to_bits() as u64) ^ (1u64 << 50))
                .unwrap_or(0))
            ^ (self.pt_atm_ray_d.to_bits() as u64).rotate_left(52)
            ^ (self.pt_atm_mie_d.to_bits() as u64).rotate_left(53)
            ^ (self.pt_atm_o3_d.to_bits() as u64).rotate_left(54)
            ^ (self.pt_atm_mie_g.to_bits() as u64).rotate_left(55);
        for (on, bit) in [
            (self.pt_aces, 3u32),
            (self.pt_ground, 4),
            (self.pt_grid, 5),
            (self.pt_sun, 6),
            (self.pt_translucent, 7),
            (self.pt_sparse, 8),
            (self.pt_edge, 9),
            (self.pt_transparent, 10),
        ] {
            if on {
                light_hash ^= 1u64 << (40 + bit);
            }
        }
        let cur_key = (self.doc.revision, shape_disc, self.render_size, light_hash);
        if self.pt_key != Some(cur_key) {
            self.pt_key = Some(cur_key);
            self.pt_accum = None;
            self.pt_passes = 0;
            self.pt_auto_done = false;
            self.render_tex = None;
            self.denoise_before = None;
            self.denoise_after = None;
            self.denoise_before_tex = None;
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
                let accum = self
                    .pt_accum
                    .get_or_insert_with(|| vec![[0.0f32; 3]; hdr.len()]);
                crate::app::render_frame::accumulate_pass(accum, &hdr, self.pt_passes);
                self.pt_passes += 1;
                if self.pt_passes.is_multiple_of(4) || self.pt_passes >= 256 {
                    let mut display: Vec<[f32; 4]> = accum
                        .iter()
                        .zip(&hdr)
                        .map(|(c, h)| [c[0], c[1], c[2], h[3]])
                        .collect();
                    let mut auto_ok = false;
                    if self.oidn_auto && !self.pt_auto_done && self.pt_passes >= 256 {
                        self.pt_auto_done = true;
                        // Capture the raw frame for the before/after
                        // pair before the plugin mutates `display`.
                        let before_frame = vox_render::apply_film(&display, size, size, &opts);
                        self.denoise_before = Some(before_frame);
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
                                auto_ok = true;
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
                    // Keep the pair consistent: only a successful
                    // auto-denoise yields a pair; otherwise drop the
                    // captured candidate so the view stays honest.
                    if self.denoise_before.is_some() && self.pt_auto_done && auto_ok {
                        if let Some(before) = self.denoise_before.clone() {
                            let bimg = egui::ColorImage::from_rgba_unmultiplied(
                                [before.width as usize, before.height as usize],
                                &before.rgba,
                            );
                            self.denoise_before_tex = Some(ui.ctx().load_texture(
                                "denoise-before",
                                bimg,
                                egui::TextureOptions::default(),
                            ));
                        }
                        self.denoise_after = Some(frame.clone());
                    } else if self.pt_auto_done && !auto_ok && self.denoise_before.is_some() {
                        self.denoise_before = None;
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
        if let (Some(before_tex), Some(_)) = (&self.denoise_before_tex, &self.denoise_after) {
            // Before/after comparison (R-08): raw accumulation on
            // the left, OIDN-filtered frame on the right.
            let before_id = before_tex.id();
            let after_id = self.render_tex.as_ref().map(|t| t.id());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(tr_key(&self.dict, "Before denoise"));
                    ui.add(egui::Image::new((before_id, egui::vec2(256.0, 256.0))));
                });
                if let Some(aid) = after_id {
                    ui.vertical(|ui| {
                        ui.label(tr_key(&self.dict, "After denoise"));
                        ui.add(egui::Image::new((aid, egui::vec2(256.0, 256.0))));
                    });
                }
            });
            ui.label(tr_key(
                &self.dict,
                "denoise save writes the After frame shown here",
            ));
        } else if let Some(tex) = &self.render_tex {
            ui.add(egui::Image::new((tex.id(), egui::vec2(512.0, 512.0))));
            ui.label(
                "Raycast/PT previews: use vox-cli render-preview / render-pt for path tracing.",
            );
        } else {
            ui.label(tr_key(&self.dict, "No model to render."));
        }
    }
}
