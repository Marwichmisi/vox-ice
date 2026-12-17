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
                        self.camera.azimuth_deg -= d.x * 0.3 * self.prefs.cam_rotate_speed;
                        self.camera.elevation_deg = (self.camera.elevation_deg
                            + d.y * 0.3 * self.prefs.cam_rotate_speed)
                            .clamp(-85.0, 85.0);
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
                                self.camera.azimuth_deg -= d.x * 0.3 * self.prefs.cam_rotate_speed;
                                self.camera.elevation_deg = (self.camera.elevation_deg
                                    + d.y * 0.3 * self.prefs.cam_rotate_speed)
                                    .clamp(-85.0, 85.0);
                            } else if k_z {
                                self.camera.zoom = (self.camera.zoom
                                    * (1.0 - d.y * 0.01 * self.prefs.cam_zoom_speed))
                                    .clamp(0.15, 8.0);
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
                        self.camera.zoom = (self.camera.zoom
                            * (1.0 + scroll * 0.02 * self.prefs.cam_zoom_speed))
                            .clamp(0.15, 8.0);
                    }
                    // WASDQE pan (world axes, z up).
                    if !editing_text && response.hovered() {
                        let pan_step = 0.4 * self.prefs.cam_pan_speed;
                        let pan = ui.ctx().input(|i| {
                            let mut p = [0.0f32; 3];
                            if i.key_down(egui::Key::D) {
                                p[0] += pan_step;
                            }
                            if i.key_down(egui::Key::A) {
                                p[0] -= pan_step;
                            }
                            if i.key_down(egui::Key::W) {
                                p[1] += pan_step;
                            }
                            if i.key_down(egui::Key::S) {
                                p[1] -= pan_step;
                            }
                            if i.key_down(egui::Key::E) {
                                p[2] += pan_step;
                            }
                            if i.key_down(egui::Key::Q) {
                                p[2] -= pan_step;
                            }
                            p
                        });
                        for (offset, p) in self.camera.target_offset.iter_mut().zip(pan) {
                            *offset += p;
                        }
                    }
                    // Left-click / drag editing (marquee handled by drag bounds).
                    if self.world_mode {
                        // World brushes (b_obj): marquee select,
                        // wrap placement, pattern placement; Move
                        // keeps the drag logic below.
                        match self.world_brush {
                            WorldBrush::Marquee => {
                                if response.drag_started_by(PointerButton::Primary) {
                                    self.marquee_start = response.interact_pointer_pos();
                                }
                                if response.drag_stopped_by(PointerButton::Primary) {
                                    if let (Some(start), Some(end)) =
                                        (self.marquee_start.take(), response.interact_pointer_pos())
                                    {
                                        let (sh, al) = ui
                                            .ctx()
                                            .input(|i| (i.modifiers.shift, i.modifiers.alt));
                                        self.finish_world_marquee(rect, start, end, sh, al);
                                    }
                                }
                            }
                            WorldBrush::Wrap => {
                                if response.drag_started_by(PointerButton::Primary) {
                                    if let Some(pos) = response.interact_pointer_pos() {
                                        if let Some(pick) = self.pick_at(rect, pos) {
                                            if let Some(tid) = pick.transform_id {
                                                self.selected_node = Some(tid);
                                                self.world_wrap_selected();
                                            }
                                        }
                                    }
                                }
                            }
                            WorldBrush::Pattern => {
                                if response.drag_started_by(PointerButton::Primary) {
                                    if let Some(pos) = response.interact_pointer_pos() {
                                        if let Some((origin, dir)) = self.ray_at(rect, pos) {
                                            let mut placed: Option<[i32; 3]> = None;
                                            if dir[2] < -1e-4 {
                                                let t = -origin[2] / dir[2];
                                                if t > 0.0 {
                                                    placed = Some([
                                                        (origin[0] + dir[0] * t).round() as i32,
                                                        (origin[1] + dir[1] * t).round() as i32,
                                                        0,
                                                    ]);
                                                }
                                            }
                                            if let Some(mut trans) = placed {
                                                trans = [
                                                    trans[0] + self.pattern_offset[0],
                                                    trans[1] + self.pattern_offset[1],
                                                    trans[2] + self.pattern_offset[2],
                                                ];
                                                let mid = self.pattern_model as i32;
                                                let layer = self.selected_layer;
                                                let mut rot = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
                                                for _ in 0..self.pattern_rot % 4 {
                                                    rot = vox_core::world::matmul(
                                                        &vox_core::world::quarter_turn(2, 1),
                                                        &rot,
                                                    );
                                                }
                                                let mut new_tid: Option<i32> = None;
                                                self.apply_scene_op("Place pattern", |gr| {
                                                    let tid = vox_core::world::add_object(
                                                        gr, mid, layer, trans,
                                                    );
                                                    if tid < 0 {
                                                        return false;
                                                    }
                                                    let ok = vox_core::world::set_transform_frame0(
                                                        gr, tid, rot, trans,
                                                    );
                                                    new_tid = Some(tid);
                                                    ok
                                                });
                                                if let Some(nt) = new_tid {
                                                    self.selected_node = Some(nt);
                                                    self.status =
                                                        format!("pattern placed (object {nt})");
                                                }
                                            } else {
                                                self.status =
                                                    "pattern: click below the horizon".into();
                                            }
                                        }
                                    }
                                }
                            }
                            WorldBrush::Duplicate => {
                                if response.drag_started_by(PointerButton::Primary) {
                                    if let Some(pos) = response.interact_pointer_pos() {
                                        if let Some(pick) = self.pick_at(rect, pos) {
                                            if let Some(tid) = pick.transform_id {
                                                self.selected_node = Some(tid);
                                                let (mid, msize) = {
                                                    let parsed = vox_core::scene::parse_scene(
                                                        &self.doc.raw_chunks,
                                                    )
                                                    .ok();
                                                    let mid = parsed.as_ref().and_then(|gr| {
                                                        let vox_core::scene::Node::Transform {
                                                            child_id,
                                                            ..
                                                        } = gr.node(tid)?
                                                        else {
                                                            return None;
                                                        };
                                                        let vox_core::scene::Node::Shape {
                                                            models,
                                                            ..
                                                        } = gr.node(*child_id)?
                                                        else {
                                                            return None;
                                                        };
                                                        models.first().map(|m| m.0)
                                                    });
                                                    let msize = self
                                                        .doc
                                                        .models
                                                        .get(pick.midx)
                                                        .map(|m| m.size())
                                                        .unwrap_or([1, 1, 1]);
                                                    (mid, msize)
                                                };
                                                if let Some(mid) = mid {
                                                    let mut new_tid: Option<i32> = None;
                                                    let delta = [msize[0] as i32, 0, 0];
                                                    self.apply_scene_op("Duplicate object", |gr| {
                                                        new_tid = vox_core::world::duplicate_object(
                                                            gr, tid, mid, delta,
                                                        );
                                                        new_tid.is_some()
                                                    });
                                                    if let Some(nt) = new_tid {
                                                        self.selected_node = Some(nt);
                                                        self.status =
                                                            format!("duplicated as object {nt}");
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            WorldBrush::Move => {}
                        }
                        if self.world_brush == WorldBrush::Move
                            && response.drag_started_by(PointerButton::Primary)
                        {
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
                                        let start_t =
                                            vox_core::scene::parse_scene(&self.doc.raw_chunks)
                                                .ok()
                                                .and_then(|g| match g.node(tid) {
                                                    Some(vox_core::scene::Node::Transform {
                                                        frames,
                                                        ..
                                                    }) => frames.first().map(|f| f.translation),
                                                    _ => None,
                                                })
                                                .unwrap_or([0; 3]);
                                        self.drag_obj = Some((tid, world, start_t));
                                        self.selected_node = Some(tid);
                                    }
                                }
                            }
                        } else if self.world_brush == WorldBrush::Move
                            && response.drag_stopped_by(PointerButton::Primary)
                        {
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
                                                self.synced_node = None;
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
                                let (sh, al) =
                                    ui.ctx().input(|i| (i.modifiers.shift, i.modifiers.alt));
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
                                let (sh2, al2) =
                                    ui.ctx().input(|i| (i.modifiers.shift, i.modifiers.alt));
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
                            let (alt, shift) =
                                ui.ctx().input(|i| (i.modifiers.alt, i.modifiers.shift));
                            let dragging = response.dragged_by(PointerButton::Primary)
                                && !response.clicked_by(PointerButton::Primary);
                            self.pick_and_apply(rect, pos, alt, shift, dragging);
                        }
                    }
                }
                Mode::Render => {
                    self.render_tab_panel(ui);
                }
            }
        });
    }
}
