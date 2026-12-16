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
            if ui.button("Turntable 12").clicked() {
                if let Some(m) = self.doc.models.first().cloned() {
                    let mut last = String::new();
                    let snap_size = 256u32.min(self.prefs.render_buffer.max(64));
                    for i in 0..12u32 {
                        let cam =
                            vox_render::raycast::frame_camera(&m, i as f32 * 30.0, 20.0, 50.0);
                        let f = vox_render::render_model(
                            &m,
                            &self.doc.palette,
                            &cam,
                            snap_size,
                            snap_size,
                            &vox_render::raycast::RenderOpts {
                                ambient: self.prefs.ambient,
                                ..Default::default()
                            },
                        );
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
        // Progressive PT accumulation (R-01): each frame adds
        // a seeded pass; reset on scene/shape/size change.
        let shape_disc = match self.render_shape {
            RenderShape::Cube => 0u8,
            RenderShape::Lego => 1,
            RenderShape::MarchingCubes => 2,
            RenderShape::Sphere => 3,
            RenderShape::Cylinder => 4,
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
                let pass =
                    self.render_current_frame(&model, self.render_size, self.pt_passes as u64);
                let n = (self.pt_passes + 1) as f32;
                let accum = self
                    .pt_accum
                    .get_or_insert_with(|| vec![[0.0f32; 3]; (pass.width * pass.height) as usize]);
                if accum.len() == (pass.width * pass.height) as usize {
                    for (i, px) in pass.rgba.chunks(4).enumerate() {
                        let lin = [
                            (px[0] as f32 / 255.0).powf(2.2),
                            (px[1] as f32 / 255.0).powf(2.2),
                            (px[2] as f32 / 255.0).powf(2.2),
                        ];
                        accum[i] = [
                            accum[i][0] + (lin[0] - accum[i][0]) / n,
                            accum[i][1] + (lin[1] - accum[i][1]) / n,
                            accum[i][2] + (lin[2] - accum[i][2]) / n,
                        ];
                    }
                }
                self.pt_passes += 1;
                if self.pt_passes.is_multiple_of(4) || self.pt_passes >= 256 {
                    let mut rgba = vec![0u8; (pass.width * pass.height * 4) as usize];
                    for (i, c) in accum.iter().enumerate() {
                        for ch in 0..3 {
                            rgba[i * 4 + ch] = (c[ch].max(0.0).powf(1.0 / 2.2) * 255.0)
                                .round()
                                .clamp(0.0, 255.0)
                                as u8;
                        }
                        rgba[i * 4 + 3] = 255;
                    }
                    let img = egui::ColorImage::from_rgba_unmultiplied(
                        [pass.width as usize, pass.height as usize],
                        &rgba,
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
