//! Marquee finishing, pointer rays and picking, plus the XS code
//! brush (extracted from edit.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    pub(super) fn finish_marquee(
        &mut self,
        rect: egui::Rect,
        start: egui::Pos2,
        end: egui::Pos2,
        shift: bool,
        alt: bool,
    ) {
        let Some(pick) = self.pick_at(rect, start) else {
            return;
        };
        let midx = pick.midx;
        // Brush marquee: a real stroke was already painted cell by
        // cell during the drag (central panel); only a near-stationary
        // click falls through to the stamp selection below.
        if self.marquee_mode == MarqueeMode::Brush && (end - start).length() > 2.0 {
            self.selection_model = midx;
            self.status = format!(
                "marquee brush: selected {} voxel(s) on model {midx}",
                self.selection.len()
            );
            return;
        }
        let graph = vox_core::scene::parse_scene(&self.doc.raw_chunks).ok();
        let has_scene = graph.as_ref().map(|g| !g.nodes.is_empty()).unwrap_or(false);
        let b = if has_scene {
            crate::camera::scene_basis(&self.camera, rect, &self.doc, graph.as_ref().unwrap())
        } else {
            basis(&self.camera, &self.doc.models[midx], rect)
        };
        // World transform of the picked model (shape's parent transform).
        let (mut rot, mut trans) = ([[1, 0, 0], [0, 1, 0], [0, 0, 1]], [0i32; 3]);
        if let Some(g) = &graph {
            for n in &g.nodes {
                if let vox_core::scene::Node::Shape { id, models, .. } = n {
                    if models.first().map(|m| m.0) == Some(midx as i32) {
                        for m in &g.nodes {
                            if let vox_core::scene::Node::Transform {
                                child_id, frames, ..
                            } = m
                            {
                                if child_id == id {
                                    if let Some(f) = frames.first() {
                                        rot = f.rotation;
                                        trans = f.translation;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let (x0, x1) = (start.x.min(end.x), start.x.max(end.x));
        let (y0, y1) = (start.y.min(end.y), start.y.max(end.y));
        let model = &self.doc.models[midx];
        let mut sel = std::collections::HashSet::new();
        match self.marquee_mode {
            MarqueeMode::Box => {
                // 3D box between the press and release picks.
                if let Some(end_pick) = self.pick_at(rect, end) {
                    let a = pick.hit.cell;
                    let b = end_pick.hit.cell;
                    let lo = [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])];
                    let hi = [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
                    for x in lo[0]..=hi[0] {
                        for y in lo[1]..=hi[1] {
                            for z in lo[2]..=hi[2] {
                                if x >= 0
                                    && y >= 0
                                    && z >= 0
                                    && model.get(x as u32, y as u32, z as u32).unwrap_or(0) != 0
                                {
                                    sel.insert((x as u8, y as u8, z as u8));
                                }
                            }
                        }
                    }
                }
            }
            MarqueeMode::Brush => {
                // Stroke already painted during the drag; a plain
                // click selects the brush stamp at the pick.
                let c = pick.hit.cell;
                let h = (self.brush_size / 2) as i32;
                for dx in -h..=h {
                    for dy in -h..=h {
                        for dz in -h..=h {
                            let (x, y, z) = (c[0] + dx, c[1] + dy, c[2] + dz);
                            if x >= 0
                                && y >= 0
                                && z >= 0
                                && model.get(x as u32, y as u32, z as u32).unwrap_or(0) != 0
                            {
                                sel.insert((x as u8, y as u8, z as u8));
                            }
                        }
                    }
                }
            }
            MarqueeMode::Rect => {}
        }
        if self.marquee_mode == MarqueeMode::Rect {
            for v in model.voxels() {
                let local = [v.x as f32 + 0.5, v.y as f32 + 0.5, v.z as f32 + 0.5];
                let world = [
                    rot[0][0] as f32 * local[0]
                        + rot[0][1] as f32 * local[1]
                        + rot[0][2] as f32 * local[2]
                        + trans[0] as f32,
                    rot[1][0] as f32 * local[0]
                        + rot[1][1] as f32 * local[1]
                        + rot[1][2] as f32 * local[2]
                        + trans[1] as f32,
                    rot[2][0] as f32 * local[0]
                        + rot[2][1] as f32 * local[1]
                        + rot[2][2] as f32 * local[2]
                        + trans[2] as f32,
                ];
                let (pos, _) = crate::camera::project(&b, rect, world);
                if pos.x >= x0 && pos.x <= x1 && pos.y >= y0 && pos.y <= y1 {
                    sel.insert((v.x, v.y, v.z));
                }
            }
        }
        self.selection_model = midx;
        // Reference modifiers: plain replaces, SHIFT adds,
        // SHIFT+ALT removes from the current selection.
        if shift && alt {
            for c in &sel {
                self.selection.remove(c);
            }
        } else if shift {
            self.selection.extend(sel);
        } else {
            self.selection = sel;
        }
        self.status = format!(
            "marquee: selected {} voxel(s) on model {midx}",
            self.selection.len()
        );
    }

    /// Snapshot the current selection (on selection_model) as a new
    /// pattern model and select it as the active pattern.
    pub(super) fn ray_at(
        &self,
        rect: egui::Rect,
        pointer: egui::Pos2,
    ) -> Option<([f32; 3], [f32; 3])> {
        if self.doc.models.is_empty() {
            return None;
        }
        let graph = vox_core::scene::parse_scene(&self.doc.raw_chunks).ok();
        let has_scene = graph.as_ref().map(|g| !g.nodes.is_empty()).unwrap_or(false);
        let cam = if has_scene {
            crate::camera::scene_basis(&self.camera, rect, &self.doc, graph.as_ref().unwrap())
        } else {
            basis(&self.camera, &self.doc.models[0], rect)
        };
        Some(ray_for_pointer(&cam, rect, pointer))
    }

    /// Ground-plane (z=0) intersection cell of a ray, rounded to
    /// the nearest integer cell — shared by the world Pattern
    /// brush and drag-&-drop placement (W-09/W-10). Pure helper.
    pub(super) fn ground_point(origin: [f32; 3], dir: [f32; 3]) -> Option<[i32; 3]> {
        if dir[2] >= -1e-4 {
            return None;
        }
        let t = -origin[2] / dir[2];
        if t <= 0.0 {
            return None;
        }
        Some([
            (origin[0] + dir[0] * t).round() as i32,
            (origin[1] + dir[1] * t).round() as i32,
            0,
        ])
    }

    pub(super) fn pick_at(&self, rect: egui::Rect, pointer: egui::Pos2) -> Option<Pick> {
        if self.doc.models.is_empty() {
            return None;
        }
        let graph = vox_core::scene::parse_scene(&self.doc.raw_chunks).ok();
        let has_scene = graph.as_ref().map(|g| !g.nodes.is_empty()).unwrap_or(false);
        let cam = if has_scene {
            crate::camera::scene_basis(&self.camera, rect, &self.doc, graph.as_ref().unwrap())
        } else {
            basis(&self.camera, &self.doc.models[0], rect)
        };
        let (origin, dir) = ray_for_pointer(&cam, rect, pointer);
        let anim_count = graph
            .as_ref()
            .map(|g| vox_core::world::animation_models(g).len())
            .unwrap_or(0);
        let frame_arg = (anim_count > 0).then_some(self.anim_frame as i32);
        if has_scene {
            let sh = crate::pick::pick_scene(
                &self.doc,
                graph.as_ref().unwrap(),
                origin,
                dir,
                frame_arg,
            )?;
            // Inside an entered group, picks outside it do not
            // select (olevel scoping, W-02).
            let scoped_out = if self.world_mode {
                match (self.entered_group, graph.as_ref()) {
                    (Some(gid), Some(gr)) => {
                        !super::world_ops::is_descendant_of(gr, sh.transform_id, gid)
                    }
                    _ => false,
                }
            } else {
                false
            };
            return Some(Pick {
                midx: sh.model_id,
                hit: sh.local,
                transform_id: (!scoped_out).then_some(sh.transform_id),
            });
        }
        let h = vox_render::pick_voxel(&self.doc.models[0], origin, dir)?;
        Some(Pick {
            midx: 0,
            hit: h,
            transform_id: None,
        })
    }

    pub(super) fn code_brush(
        &mut self,
        midx: usize,
        model: &Model,
        cell: [u32; 3],
        eff_tool: Tool,
    ) {
        // Voxel Shader Mode [C]: run the XS panel shader over
        // the whole model, commit only the brush region.
        let src = match std::fs::read_to_string(&self.xs_path) {
            Ok(s) => s,
            Err(e) => {
                self.status = format!("code brush: shader not readable: {e}");
                return;
            }
        };
        let params = vox_core::xs::XsParams {
            sels: vec![self.selected],
            color_index: self.selected,
            mirror: [self.mirror_x, self.mirror_y, self.mirror_z],
            axis: [self.axis_x, self.axis_y, self.axis_z],
            rand: vox_core::xs::xs_rand_step(&mut self.xs_rand_state),
            ..Default::default()
        };
        match vox_core::xs::apply_xs(model, &self.doc.palette, &src, &params) {
            Ok(out) => {
                let half = (self.brush_size / 2) as i32;
                let in_region = |x: u8, y: u8, z: u8| {
                    let d = [
                        x as i32 - cell[0] as i32,
                        y as i32 - cell[1] as i32,
                        z as i32 - cell[2] as i32,
                    ];
                    if self.sphere_brush {
                        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= (half + 1) * (half + 1)
                    } else {
                        d.iter().all(|v| v.abs() <= half)
                    }
                };
                let mut edits = Vec::new();
                for v in out.voxels() {
                    if !in_region(v.x, v.y, v.z) {
                        continue;
                    }
                    let idx = if eff_tool == Tool::Erase {
                        if v.index != 0 {
                            0
                        } else {
                            continue;
                        }
                    } else {
                        v.index
                    };
                    edits.push(VoxelEdit {
                        x: v.x,
                        y: v.y,
                        z: v.z,
                        index: idx,
                    });
                }
                // Erase also clears voxels the shader turned
                // off inside the region (Attach semantics).
                if eff_tool != Tool::Erase {
                    for v in model.voxels() {
                        if in_region(v.x, v.y, v.z)
                            && out.get(v.x as u32, v.y as u32, v.z as u32).unwrap_or(0) == 0
                        {
                            edits.push(VoxelEdit {
                                x: v.x,
                                y: v.y,
                                z: v.z,
                                index: 0,
                            });
                        }
                    }
                }
                self.apply_edit_mirrored(midx, edits);
            }
            Err(e) => self.status = format!("code brush refused: {e}"),
        }
    }
}
