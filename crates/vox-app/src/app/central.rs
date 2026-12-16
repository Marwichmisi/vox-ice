//! Central panel: Model viewport interactions + Render mode.

use super::*;

impl VoxIceApp {
    pub(super) fn central_panel(
        &mut self,
        ui: &mut egui::Ui,
        anim_count: usize,
        editing_text: bool,
    ) {
        egui::CentralPanel::default().show(ui, |ui| {
            match self.mode {
                Mode::Model => {
                    let avail = ui.available_size();
                    let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
                    if !self.doc.models.is_empty() {
                        paint_scene(
                            ui,
                            rect,
                            &self.doc,
                            &self.camera,
                            (anim_count > 0).then_some(self.anim_frame as i32),
                            &self.paint_opts,
                        );
                    }
                    // Orbit with right mouse.
                    if response.dragged_by(PointerButton::Secondary) {
                        let d = response.drag_delta();
                        self.camera.azimuth_deg -= d.x * 0.3;
                        self.camera.elevation_deg =
                            (self.camera.elevation_deg + d.y * 0.3).clamp(-85.0, 85.0);
                    }
                    // Camera-control drag keys (hotkey.txt):
                    // SPACE span/pan, Z zoom, X focus (dolly),
                    // K rotate - all with the left mouse button.
                    {
                        let (k_space, k_z, k_x, k_k) = ui.ctx().input(|i| {
                            (
                                i.key_down(egui::Key::Space),
                                i.key_down(egui::Key::Z),
                                i.key_down(egui::Key::X),
                                i.key_down(egui::Key::K),
                            )
                        });
                        if (k_space || k_z || k_x || k_k)
                            && response.dragged_by(PointerButton::Primary)
                        {
                            let d = response.drag_delta();
                            if k_k {
                                self.camera.azimuth_deg -= d.x * 0.3;
                                self.camera.elevation_deg =
                                    (self.camera.elevation_deg + d.y * 0.3).clamp(-85.0, 85.0);
                            } else if k_z {
                                self.camera.zoom =
                                    (self.camera.zoom * (1.0 - d.y * 0.01)).clamp(0.15, 8.0);
                            } else if let Some(model) = self.doc.models.first() {
                                let b = crate::camera::basis(&self.camera, model, rect);
                                let (vec, sign) = if k_x {
                                    (b.forward, -d.y * 0.05)
                                } else {
                                    (b.right, -d.x * 0.02)
                                };
                                for (off, v) in self.camera.target_offset.iter_mut().zip(vec) {
                                    *off += v * sign;
                                }
                                if k_space {
                                    for (off, v) in self.camera.target_offset.iter_mut().zip(b.up) {
                                        *off += v * d.y * 0.02;
                                    }
                                }
                            }
                        }
                    }
                    // Wheel zoom.
                    let scroll = ui.ctx().input(|i| i.smooth_scroll_delta.y);
                    if scroll != 0.0 && response.hovered() {
                        self.camera.zoom =
                            (self.camera.zoom * (1.0 + scroll * 0.02)).clamp(0.15, 8.0);
                    }
                    // WASDQE pan (world axes, z up).
                    if !editing_text && response.hovered() {
                        let pan = ui.ctx().input(|i| {
                            let mut p = [0.0f32; 3];
                            if i.key_down(egui::Key::D) {
                                p[0] += 0.4;
                            }
                            if i.key_down(egui::Key::A) {
                                p[0] -= 0.4;
                            }
                            if i.key_down(egui::Key::W) {
                                p[1] += 0.4;
                            }
                            if i.key_down(egui::Key::S) {
                                p[1] -= 0.4;
                            }
                            if i.key_down(egui::Key::E) {
                                p[2] += 0.4;
                            }
                            if i.key_down(egui::Key::Q) {
                                p[2] -= 0.4;
                            }
                            p
                        });
                        for (offset, p) in self.camera.target_offset.iter_mut().zip(pan) {
                            *offset += p;
                        }
                    }
                    // Left-click / drag editing (marquee handled by drag bounds).
                    if self.world_mode {
                        if response.drag_started_by(PointerButton::Primary) {
                            if let Some(pos) = response.interact_pointer_pos() {
                                if let (Some(pick), Some((origin, dir))) =
                                    (self.pick_at(rect, pos), self.ray_at(rect, pos))
                                {
                                    if let Some(tid) = pick.transform_id {
                                        let world = [
                                            origin[0] + dir[0] * pick.hit.t,
                                            origin[1] + dir[1] * pick.hit.t,
                                            origin[2] + dir[2] * pick.hit.t,
                                        ];
                                        let start_t = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                                            .ok()
                                            .and_then(|g| match g.node(tid) {
                                                Some(vox_core::scene::Node::Transform { frames, .. }) => {
                                                    frames.first().map(|f| f.translation)
                                                }
                                                _ => None,
                                            })
                                            .unwrap_or([0; 3]);
                                        self.drag_obj = Some((tid, world, start_t));
                                        self.selected_node = Some(tid);
                                    }
                                }
                            }
                        } else if response.drag_stopped_by(PointerButton::Primary) {
                            if let (Some((tid, start_w, _start_t)), Some(end_pos)) =
                                (self.drag_obj.take(), response.interact_pointer_pos())
                            {
                                if let Some((origin, dir)) = self.ray_at(rect, end_pos) {
                                    if dir[2].abs() > f32::EPSILON {
                                        let t = (start_w[2] - origin[2]) / dir[2];
                                        if t > 0.0 {
                                            let p = [
                                                origin[0] + dir[0] * t,
                                                origin[1] + dir[1] * t,
                                                start_w[2],
                                            ];
                                            let delta = [
                                                (p[0] - start_w[0]).round() as i32,
                                                (p[1] - start_w[1]).round() as i32,
                                                0,
                                            ];
                                            if delta != [0, 0, 0] {
                                                self.apply_scene_op("Drag object", |g| {
                                                    vox_core::world::move_transform(g, tid, delta)
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if self.brush_mode == BrushMode::Marquee {
                        if response.drag_started_by(PointerButton::Primary) {
                            self.marquee_start = response.interact_pointer_pos();
                            if self.marquee_mode == MarqueeMode::Brush {
                                // Stroke select starts with a fresh set
                                // unless SHIFT adds to it.
                                let shift0 = ui.ctx().input(|i| i.modifiers.shift);
                                if !shift0 {
                                    self.selection.clear();
                                }
                            }
                        }
                        if self.marquee_mode == MarqueeMode::Brush
                            && response.dragged_by(PointerButton::Primary)
                        {
                            if let Some(pos) = response.interact_pointer_pos() {
                                let (sh, al) = ui.ctx().input(|i| {
                                    (i.modifiers.shift, i.modifiers.alt)
                                });
                                if let Some(pick) = self.pick_at(rect, pos) {
                                    let key = (
                                        pick.hit.cell[0] as u8,
                                        pick.hit.cell[1] as u8,
                                        pick.hit.cell[2] as u8,
                                    );
                                    self.selection_model = pick.midx;
                                    if sh && al {
                                        self.selection.remove(&key);
                                    } else {
                                        self.selection.insert(key);
                                    }
                                }
                            }
                        }
                        if response.drag_stopped_by(PointerButton::Primary) {
                            if let (Some(start), Some(end)) =
                                (self.marquee_start.take(), response.interact_pointer_pos())
                            {
                                let (sh2, al2) = ui.ctx().input(|i| {
                                    (i.modifiers.shift, i.modifiers.alt)
                                });
                                self.finish_marquee(rect, start, end, sh2, al2);
                            }
                        }
                    } else if response.dragged_by(PointerButton::Primary)
                        && ui.ctx().input(|i| i.modifiers.ctrl && i.modifiers.alt)
                    {
                        // CTRL+ALT+Drag resizes the brush (Voxel Size
                        // 1..64, reference hint on Vox mode).
                        let dx = response.drag_delta().x;
                        if dx > 2.0 {
                            self.brush_size = (self.brush_size + 1).min(64);
                        } else if dx < -2.0 {
                            self.brush_size = self.brush_size.saturating_sub(1).max(1);
                        }
                        self.status = format!("brush size {}", self.brush_size);
                    } else if (response.clicked_by(PointerButton::Primary)
                        || response.dragged_by(PointerButton::Primary))
                        && !ui.ctx().input(|i| {
                            i.key_down(egui::Key::Space)
                                || i.key_down(egui::Key::Z)
                                || i.key_down(egui::Key::X)
                                || i.key_down(egui::Key::K)
                                || (i.modifiers.ctrl && i.modifiers.alt)
                        })
                    {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let (alt, shift) = ui.ctx().input(|i| (i.modifiers.alt, i.modifiers.shift));
                            let dragging = response.dragged_by(PointerButton::Primary)
                                && !response.clicked_by(PointerButton::Primary);
                            self.pick_and_apply(rect, pos, alt, shift, dragging);
                        }
                    }
                }
                Mode::Render => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Shape:");
                        ui.selectable_value(&mut self.render_shape, RenderShape::Cube, "Cube");
                        ui.selectable_value(&mut self.render_shape, RenderShape::Lego, "Lego");
                        ui.selectable_value(&mut self.render_shape, RenderShape::MarchingCubes, "Marching Cubes");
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
                            let label = if self.pt_playing { "Stop PT" } else { "Play PT" };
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
                                self.save_frame_png(&f, std::path::Path::new(&self.prefs.export_dir).join("snap.png").as_path(), "snap");
                            }
                        }
                        if ui.button("Turntable 12").clicked() {
                            if let Some(m) = self.doc.models.first().cloned() {
                                let mut last = String::new();
                                let snap_size = 256u32.min(self.prefs.render_buffer.max(64));
                                for i in 0..12u32 {
                                    let cam = vox_render::raycast::frame_camera(&m, i as f32 * 30.0, 20.0, 50.0);
                                    let f = vox_render::render_model(
                                        &m,
                                        &self.doc.palette,
                                        &cam,
                                        snap_size,
                                        snap_size,
                                        &vox_render::raycast::RenderOpts { ambient: self.prefs.ambient, ..Default::default() },
                                    );
                                    let p = std::path::PathBuf::from(format!("{}/turntable_{i:02}.png", self.prefs.export_dir));
                                    if let Some(img) = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone()) {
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
                                        let p = std::path::PathBuf::from(format!("{}/anim_{fr:02}.png", self.prefs.export_dir));
                                        if let Some(img) = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone()) {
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
                            let pass = self.render_current_frame(&model, self.render_size, self.pt_passes as u64);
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
                                        rgba[i * 4 + ch] =
                                            (c[ch].max(0.0).powf(1.0 / 2.2) * 255.0).round().clamp(0.0, 255.0) as u8;
                                    }
                                    rgba[i * 4 + 3] = 255;
                                }
                                let img = egui::ColorImage::from_rgba_unmultiplied(
                                    [pass.width as usize, pass.height as usize],
                                    &rgba,
                                );
                                self.render_tex = Some(
                                    ui.ctx().load_texture("render", img, egui::TextureOptions::default()),
                                );
                            }
                            if self.pt_passes < 256 {
                                ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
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
                        ui.label(format!("progressive PT: {} pass(es) accumulated{}", self.pt_passes, if self.pt_playing { " (playing)" } else { "" }));
                    }
                    if let Some(tex) = &self.render_tex {
                        ui.add(egui::Image::new((tex.id(), egui::vec2(512.0, 512.0))));
                        ui.label("Raycast/PT previews: use vox-cli render-preview / render-pt for path tracing.");
                    } else {
                        ui.label("No model to render.");
                    }
                }
            }
        });
    }
}
