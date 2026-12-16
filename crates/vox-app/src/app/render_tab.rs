//! Render tab: shape/PT controls, snap/turntable/anim exports and
//! progressive PT accumulation display (extracted from
//! central.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    pub(super) fn render_tab_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Shape:");
            ui.selectable_value(&mut self.render_shape, RenderShape::Cube, "Cube");
            ui.selectable_value(&mut self.render_shape, RenderShape::Lego, "Lego");
            ui.selectable_value(
                &mut self.render_shape,
                RenderShape::MarchingCubes,
                "Marching Cubes",
            );
            ui.selectable_value(&mut self.render_shape, RenderShape::Sphere, "Sphere");
            ui.selectable_value(&mut self.render_shape, RenderShape::Cylinder, "Cylinder");
            ui.selectable_value(&mut self.render_shape, RenderShape::Clay, "Clay");
            ui.add(egui::Slider::new(&mut self.render_size, 64..=1024).text("Size"));
            // The `render_buffer` preference caps every
            // render/snap size produced from this tab.
            self.render_size = self.render_size.min(self.prefs.render_buffer.max(64));
            if ui.checkbox(&mut self.render_pt, "Path Trace").changed() {
                self.render_tex = None;
            }
            if self.render_pt {
                ui.add(egui::Slider::new(&mut self.render_spp, 1..=256).text("SPP"));
            }
            if ui.button("Re-render").clicked() {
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
            if ui.button("Snap PNG").clicked() {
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
            ui.add(
                egui::DragValue::new(&mut self.turntable_frames)
                    .range(1..=720)
                    .prefix("TT frames"),
            );
            ui.add(egui::Slider::new(&mut self.turntable_angle_deg, 1.0..=90.0).text("TT angle"));
            ui.checkbox(&mut self.turntable_blur, "TT motion blur");
            if ui
                .button(format!("Turntable {}", self.turntable_frames))
                .clicked()
            {
                if let Some(m) = self.doc.models.first().cloned() {
                    let mut last = String::new();
                    let snap_size = 256u32.min(self.prefs.render_buffer.max(64));
                    let frames = self.turntable_frames;
                    let step = self.turntable_angle_deg;
                    for i in 0..frames {
                        let az = i as f32 * step;
                        let render_at = |azimuth: f32| {
                            let cam = vox_render::raycast::frame_camera(&m, azimuth, 20.0, 50.0);
                            vox_render::render_model(
                                &m,
                                &self.doc.palette,
                                &cam,
                                snap_size,
                                snap_size,
                                &vox_render::raycast::RenderOpts {
                                    ambient: self.prefs.ambient,
                                    ..Default::default()
                                },
                            )
                        };
                        let f = if self.turntable_blur && frames > 1 {
                            // Motion blur: average the temporal
                            // neighbours of this frame's azimuth.
                            let a = render_at(az - step * 0.5);
                            let b = render_at(az + step * 0.5);
                            let mut mixed = a;
                            for (dst, src) in mixed.rgba.iter_mut().zip(&b.rgba) {
                                *dst = ((*dst as u16 + *src as u16) / 2) as u8;
                            }
                            mixed
                        } else {
                            render_at(az)
                        };
                        let p = std::path::PathBuf::from(format!(
                            "{}/turntable_{i:02}.png",
                            self.prefs.export_dir
                        ));
                        if let Some(img) =
                            image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone())
                        {
                            let _ = std::fs::create_dir_all(&self.prefs.export_dir);
                            let _ = img.save(&p);
                            last = p.display().to_string();
                        }
                    }
                    self.status = format!("turntable: wrote {frames} frames, last {last}");
                }
            }
            if ui.button("Render Anim").clicked() {
                let anims = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                    .map(|g| vox_core::world::animation_models(&g))
                    .unwrap_or_default();
                if anims.is_empty() {
                    self.status = "anim render: no animation frames".into();
                } else {
                    let snap_size = 256u32.min(self.prefs.render_buffer.max(64));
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
                                let _ = img.save(&p);
                            }
                        }
                    }
                    self.status = format!("anim render: wrote {} frame(s)", anims.len());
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
                ui.label("Sun:");
                ui.add(egui::Slider::new(&mut self.sun_pitch_deg, -85.0..=85.0).text("Pitch"));
                ui.add(egui::Slider::new(&mut self.sun_yaw_deg, -180.0..=180.0).text("Yaw"));
                ui.add(egui::Slider::new(&mut self.sun_radius_deg, 0.1..=10.0).text("Area deg"));
                ui.label("Sky:");
                ui.selectable_value(
                    &mut self.sky_mode,
                    vox_render::SkyMode::Gradient,
                    "Gradient",
                );
                ui.selectable_value(&mut self.sky_mode, vox_render::SkyMode::Uniform, "Uniform");
                ui.selectable_value(
                    &mut self.sky_mode,
                    vox_render::SkyMode::Atmosphere,
                    "Atmosphere",
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.pt_grid, "Grid");
                ui.checkbox(&mut self.pt_ground, "Ground");
                ui.checkbox(&mut self.pt_sun, "Shadow");
                ui.checkbox(&mut self.pt_transparent, "Transparent bg");
                ui.checkbox(&mut self.pt_edge, "Edges");
                ui.checkbox(&mut self.pt_translucent, "Translucent shadow");
                ui.checkbox(&mut self.pt_sparse, "Sparse volume");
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
        let cur_key = (self.doc.revision, shape_disc, self.render_size);
        if self.pt_key != Some(cur_key) {
            self.pt_key = Some(cur_key);
            self.pt_accum = None;
            self.pt_passes = 0;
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
                    let display: Vec<[f32; 4]> = accum
                        .iter()
                        .zip(&hdr)
                        .map(|(c, h)| [c[0], c[1], c[2], h[3]])
                        .collect();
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
            ui.label("No model to render.");
        }
    }
}
