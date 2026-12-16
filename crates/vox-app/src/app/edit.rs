//! Editing operations: picking, brush application, gizmo selection
//! transforms, patterns and marquee. Split from app.rs (see ADR/files).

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
    pub(super) fn create_pattern_from_selection(&mut self) {
        if self.selection.is_empty() {
            self.status = "pattern: selection is empty".into();
            return;
        }
        let midx = self.selection_model;
        let Some(src) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let mut lo = [u8::MAX; 3];
        let mut hi = [0u8; 3];
        for &(x, y, z) in &self.selection {
            lo[0] = lo[0].min(x);
            lo[1] = lo[1].min(y);
            lo[2] = lo[2].min(z);
            hi[0] = hi[0].max(x);
            hi[1] = hi[1].max(y);
            hi[2] = hi[2].max(z);
        }
        let size = [
            (hi[0] - lo[0] + 1) as u32,
            (hi[1] - lo[1] + 1) as u32,
            (hi[2] - lo[2] + 1) as u32,
        ];
        let edits: Vec<VoxelEdit> = self
            .selection
            .iter()
            .filter_map(|&(x, y, z)| {
                src.get(x as u32, y as u32, z as u32)
                    .ok()
                    .filter(|&i| i != 0)
                    .map(|index| VoxelEdit {
                        x: x - lo[0],
                        y: y - lo[1],
                        z: z - lo[2],
                        index,
                    })
            })
            .collect();
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::AddModel { size },
        );
        let new_id = self.doc.models.len() - 1;
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::ReplaceModel {
                model: new_id,
                size,
                voxels: edits,
            },
        );
        self.pattern_model = new_id;
        self.status = format!("pattern created from selection (model {new_id})");
    }

    /// Local size of the model bound to transform `tid` (for align ops).
    pub(super) fn selected_model_size(
        &self,
        graph: &vox_core::scene::SceneGraph,
        tid: i32,
    ) -> [u32; 3] {
        let mid = graph.node(tid).and_then(|n| {
            if let vox_core::scene::Node::Transform { child_id, .. } = n {
                graph.node(*child_id).and_then(|s| {
                    if let vox_core::scene::Node::Shape { models, .. } = s {
                        models.first().map(|m| m.0)
                    } else {
                        None
                    }
                })
            } else {
                None
            }
        });
        mid.and_then(|m| self.doc.models.get(m as usize))
            .map(|mm| mm.size())
            .unwrap_or([1, 1, 1])
    }

    pub(super) fn load_pattern_file(&mut self) {
        let path = std::path::PathBuf::from(&self.pattern_path);
        self.load_pattern_file_from(&path);
    }

    pub(super) fn load_pattern_file_from(&mut self, path: &std::path::Path) {
        let path = path.to_path_buf();
        let Ok(bytes) = std::fs::read(&path) else {
            self.status = format!("pattern: cannot read {}", path.display());
            return;
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let loaded: Result<(Model, Option<vox_core::Palette>), String> = match ext.as_str() {
            "vox" => vox_formats::parse_vox(&bytes)
                .map(|r| {
                    let pal = r.document.palette.clone();
                    (
                        r.document
                            .models
                            .into_iter()
                            .next()
                            .unwrap_or_else(|| Model::new([1, 1, 1]).unwrap()),
                        Some(pal),
                    )
                })
                .map_err(|e| e.to_string()),
            "obj" => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                vox_formats::obj_import::import_obj_voxelize(
                    &text,
                    &vox_formats::mesh::MeshOptions::default(),
                    &self.doc.palette,
                )
                .map(|m| (m, None))
                .map_err(|e| e.to_string())
            }
            "png" | "jpg" | "jpeg" => {
                let mut pal = self.doc.palette.clone();
                let fmt = if ext == "png" {
                    image::ImageFormat::Png
                } else {
                    image::ImageFormat::Jpeg
                };
                vox_formats::sprite::parse_sprite(&bytes, fmt, &mut pal)
                    .map(|m| (m, Some(pal)))
                    .map_err(|e| e.to_string())
            }
            _ => Err(format!("unsupported pattern extension .{ext}")),
        };
        match loaded {
            Ok((model, pal)) => {
                let size = model.size();
                let voxels: Vec<VoxelEdit> = model
                    .voxels()
                    .map(|v| VoxelEdit {
                        x: v.x,
                        y: v.y,
                        z: v.z,
                        index: v.index,
                    })
                    .collect();
                let _ = vox_core::apply(
                    &mut self.doc,
                    &mut self.journal,
                    &Command::AddModel { size },
                );
                let new_id = self.doc.models.len() - 1;
                let _ = vox_core::apply(
                    &mut self.doc,
                    &mut self.journal,
                    &Command::ReplaceModel {
                        model: new_id,
                        size,
                        voxels,
                    },
                );
                if let Some(p) = pal {
                    if ext == "png" || ext == "jpg" || ext == "jpeg" {
                        // Sprite import appended colors into the cloned
                        // palette: adopt it so indices stay valid.
                        let entries: Vec<[u8; 4]> =
                            p.entries().iter().map(|c| [c.r, c.g, c.b, c.a]).collect();
                        self.apply_palette_entries(entries, "sprite palette");
                    } else {
                        self.pattern_palette = Some(p);
                    }
                }
                self.pattern_model = new_id;
                self.status = format!("pattern loaded from {} (model {new_id})", path.display());
            }
            Err(e) => self.status = format!("pattern load failed: {e}"),
        }
    }

    /// Remap pattern model indices to nearest colors in the doc palette.
    pub(super) fn match_pattern_palette(&mut self) {
        let Some(src_pal) = self.pattern_palette.clone() else {
            self.status = "match: no source palette stored (load a .vox pattern first)".into();
            return;
        };
        let midx = self.pattern_model;
        let Some(m) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let mut edits = Vec::new();
        for v in m.voxels() {
            let sc = src_pal.get(v.index);
            let mut best = 1u8;
            let mut best_d = u32::MAX;
            for i in 1..=255u16 {
                let c = self.doc.palette.get(i as u8);
                if c.a == 0 {
                    continue;
                }
                let d = (c.r as i32 - sc.r as i32).pow(2)
                    + (c.g as i32 - sc.g as i32).pow(2)
                    + (c.b as i32 - sc.b as i32).pow(2);
                if (d as u32) < best_d {
                    best_d = d as u32;
                    best = i as u8;
                }
            }
            if best != v.index {
                edits.push(VoxelEdit {
                    x: v.x,
                    y: v.y,
                    z: v.z,
                    index: best,
                });
            }
        }
        self.apply_edit(midx, edits);
        self.status = "pattern palette matched".into();
    }

    pub(super) fn selection_bbox(&self) -> Option<([u8; 3], [u8; 3])> {
        if self.selection.is_empty() {
            return None;
        }
        let mut lo = [u8::MAX; 3];
        let mut hi = [0u8; 3];
        for &(x, y, z) in &self.selection {
            lo[0] = lo[0].min(x);
            lo[1] = lo[1].min(y);
            lo[2] = lo[2].min(z);
            hi[0] = hi[0].max(x);
            hi[1] = hi[1].max(y);
            hi[2] = hi[2].max(z);
        }
        Some((lo, hi))
    }

    /// Gizmo-style selection transforms (move/rotate/scale/wrap),
    /// applied as single journaled voxel batches on selection_model.
    pub(super) fn gizmo_selection(&mut self, kind: &str) {
        let midx = self.selection_model;
        let Some(model) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let Some((lo, hi)) = self.selection_bbox() else {
            self.status = "gizmo: empty selection".into();
            return;
        };
        let size = model.size();
        let old: Vec<VoxelEdit> = self
            .selection
            .iter()
            .map(|&(x, y, z)| VoxelEdit { x, y, z, index: 0 })
            .collect();
        let mut draw: Vec<VoxelEdit> = Vec::new();
        let mut refuse = false;
        match kind {
            "move_x+" | "move_x-" | "move_y+" | "move_y-" | "move_z+" | "move_z-" => {
                let d: [i32; 3] = match kind {
                    "move_x+" => [1, 0, 0],
                    "move_x-" => [-1, 0, 0],
                    "move_y+" => [0, 1, 0],
                    "move_y-" => [0, -1, 0],
                    "move_z+" => [0, 0, 1],
                    _ => [0, 0, -1],
                };
                for &(x, y, z) in &self.selection {
                    let idx = model.get(x as u32, y as u32, z as u32).unwrap_or(0);
                    let c = [x as i32 + d[0], y as i32 + d[1], z as i32 + d[2]];
                    if c.iter().zip(size).any(|(&v, m)| v < 0 || v as u32 >= m) {
                        refuse = true;
                        break;
                    }
                    draw.push(VoxelEdit {
                        x: c[0] as u8,
                        y: c[1] as u8,
                        z: c[2] as u8,
                        index: idx,
                    });
                }
            }
            "rot_z" => {
                let (w, h) = ((hi[0] - lo[0] + 1) as i32, (hi[1] - lo[1] + 1) as i32);
                for &(x, y, z) in &self.selection {
                    let idx = model.get(x as u32, y as u32, z as u32).unwrap_or(0);
                    let (rx, ry) = (h - 1 - (y as i32 - lo[1] as i32), x as i32 - lo[0] as i32);
                    let _ = w;
                    let c = [lo[0] as i32 + rx, lo[1] as i32 + ry, z as i32];
                    if c.iter().zip(size).any(|(&v, m)| v < 0 || v as u32 >= m) {
                        refuse = true;
                        break;
                    }
                    draw.push(VoxelEdit {
                        x: c[0] as u8,
                        y: c[1] as u8,
                        z: c[2] as u8,
                        index: idx,
                    });
                }
            }
            "scale2x" => {
                for &(x, y, z) in &self.selection {
                    let idx = model.get(x as u32, y as u32, z as u32).unwrap_or(0);
                    let base = [
                        lo[0] as i32 + 2 * (x as i32 - lo[0] as i32),
                        lo[1] as i32 + 2 * (y as i32 - lo[1] as i32),
                        lo[2] as i32 + 2 * (z as i32 - lo[2] as i32),
                    ];
                    for dz in 0..2 {
                        for dy in 0..2 {
                            for dx in 0..2 {
                                let c = [base[0] + dx, base[1] + dy, base[2] + dz];
                                if c.iter().zip(size).any(|(&v, m)| v < 0 || v as u32 >= m) {
                                    refuse = true;
                                } else {
                                    draw.push(VoxelEdit {
                                        x: c[0] as u8,
                                        y: c[1] as u8,
                                        z: c[2] as u8,
                                        index: idx,
                                    });
                                }
                            }
                        }
                    }
                }
            }
            "wrap" => {
                // Tile the selection pattern across the whole model.
                let bs = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
                let mut pat = Model::new([bs[0] as u32, bs[1] as u32, bs[2] as u32]).unwrap();
                for &(x, y, z) in &self.selection {
                    let idx = model.get(x as u32, y as u32, z as u32).unwrap_or(0);
                    let _ = pat.set(
                        (x - lo[0]) as u32,
                        (y - lo[1]) as u32,
                        (z - lo[2]) as u32,
                        idx,
                    );
                }
                let mut oz = 0i32;
                while oz < size[2] as i32 {
                    let mut oy = 0i32;
                    while oy < size[1] as i32 {
                        let mut ox = 0i32;
                        while ox < size[0] as i32 {
                            draw.extend(vox_core::ops::pattern_stamp(
                                &pat,
                                [ox, oy, oz],
                                0,
                                false,
                                size,
                            ));
                            ox += bs[0] as i32;
                        }
                        oy += bs[1] as i32;
                    }
                    oz += bs[2] as i32;
                }
            }
            _ => {}
        }
        if refuse {
            self.status = format!("gizmo {kind} refused: outside model");
            return;
        }
        let mut all = old;
        all.extend(draw);
        // Selection follows the move/rotate/scale result approximately:
        // recompute from the drawn edits (excluding erasures).
        let new_selection: std::collections::HashSet<(u8, u8, u8)> = all
            .iter()
            .filter(|e| e.index != 0)
            .map(|e| (e.x, e.y, e.z))
            .collect();
        self.apply_edit(midx, all);
        self.selection = new_selection;
    }

    /// World ray for a screen pointer using the current paint basis.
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
            return Some(Pick {
                midx: sh.model_id,
                hit: sh.local,
                transform_id: Some(sh.transform_id),
            });
        }
        let h = vox_render::pick_voxel(&self.doc.models[0], origin, dir)?;
        Some(Pick {
            midx: 0,
            hit: h,
            transform_id: None,
        })
    }

    pub(super) fn pick_and_apply(
        &mut self,
        rect: egui::Rect,
        pointer: egui::Pos2,
        alt: bool,
        shift: bool,
        dragging: bool,
    ) {
        let Some(pick) = self.pick_at(rect, pointer) else {
            return;
        };
        if alt {
            self.selected = pick.hit.index;
            self.status = format!("picked color {}", pick.hit.index);
            return;
        }
        if self.world_mode {
            if let Some(t) = pick.transform_id {
                self.selected_node = Some(t);
                self.status = format!("world: selected transform {t} (model {})", pick.midx);
            } else {
                self.status = "world: clicked empty space".into();
            }
            return;
        }
        let midx = pick.midx;
        let hit = pick.hit;
        let model_owned = self.doc.models[midx].clone();
        let model = &model_owned;
        let cell = [hit.cell[0] as u32, hit.cell[1] as u32, hit.cell[2] as u32];
        // Shift temporarily swaps Attach<->Erase (reference behaviour).
        let eff_tool = if shift {
            match self.tool {
                Tool::Attach => Tool::Erase,
                Tool::Erase => Tool::Attach,
                Tool::Paint => Tool::Paint,
            }
        } else {
            self.tool
        };
        let paint_index = if eff_tool == Tool::Erase {
            0
        } else {
            self.selected
        };
        match self.brush_mode {
            BrushMode::Vox => {}
            BrushMode::Box => {
                match self.pending.take() {
                    None => {
                        self.pending = Some(cell);
                        self.status = "box: first corner set, click opposite corner".into();
                    }
                    Some(a) => {
                        let mn = [
                            a[0].min(cell[0]) as u8,
                            a[1].min(cell[1]) as u8,
                            a[2].min(cell[2]) as u8,
                        ];
                        let mx = [
                            a[0].max(cell[0]) as u8,
                            a[1].max(cell[1]) as u8,
                            a[2].max(cell[2]) as u8,
                        ];
                        let cmd = Command::FillBox {
                            model: midx,
                            min: mn,
                            max: mx,
                            index: paint_index,
                        };
                        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
                            Ok(n) => {
                                self.status = format!("box filled: {n} voxel(s)");
                                self.render_tex = None;
                            }
                            Err(e) => self.status = format!("box refused: {e}"),
                        }
                    }
                }
                return;
            }
            BrushMode::Face => {
                let normal = [
                    hit.normal[0] as i32,
                    hit.normal[1] as i32,
                    hit.normal[2] as i32,
                ];
                let edits = vox_core::ops::extrude_face(
                    model,
                    cell,
                    normal,
                    1,
                    paint_index,
                    true,
                    model.size(),
                );
                self.apply_edit_mirrored(midx, edits);
                return;
            }
            BrushMode::GeoLine => {
                match self.pending.take() {
                    None => {
                        self.pending = Some(cell);
                        self.status = "line: start set, click end".into();
                    }
                    Some(a) => {
                        let edits = vox_core::ops::line_edits(a, cell, paint_index, model.size());
                        self.apply_edit_mirrored(midx, edits);
                    }
                }
                return;
            }
            BrushMode::GeoSquare => {
                match self.pending.take() {
                    None => {
                        self.pending = Some(cell);
                        self.status = "square: first corner set, click opposite corner".into();
                    }
                    Some(a) => {
                        let edits =
                            vox_core::ops::square_outline_edits(a, cell, paint_index, model.size());
                        self.apply_edit_mirrored(midx, edits);
                    }
                }
                return;
            }
            BrushMode::GeoCircle => {
                let axis = (0..3)
                    .max_by(|&x, &y| {
                        hit.normal[x]
                            .abs()
                            .partial_cmp(&hit.normal[y].abs())
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .unwrap_or(2);
                let edits = vox_core::ops::disc_edits(
                    cell,
                    axis,
                    self.brush_size,
                    false,
                    paint_index,
                    model.size(),
                );
                self.apply_edit_mirrored(midx, edits);
                return;
            }
            BrushMode::Select => {
                self.selection_model = midx;
                let alt_key = alt;
                if dragging {
                    // Brush-select stroke (reference: SHIFT add,
                    // SHIFT+ALT remove) over the brush stamp.
                    let h = self.brush_size / 2;
                    let lo = [
                        cell[0].saturating_sub(h),
                        cell[1].saturating_sub(h),
                        cell[2].saturating_sub(h),
                    ];
                    let hi = [
                        (lo[0] + self.brush_size - 1).min(model.size()[0] - 1),
                        (lo[1] + self.brush_size - 1).min(model.size()[1] - 1),
                        (lo[2] + self.brush_size - 1).min(model.size()[2] - 1),
                    ];
                    for e in vox_core::ops::box_edits(lo, hi, 1, model.size()) {
                        let key = (e.x, e.y, e.z);
                        if shift && alt_key {
                            self.selection.remove(&key);
                        } else {
                            self.selection.insert(key);
                        }
                    }
                } else {
                    self.region_seed = model.get(cell[0], cell[1], cell[2]).unwrap_or(0);
                    let region = match self.region_mode {
                        RegionMode::SameColor => {
                            let seed_idx = model.get(cell[0], cell[1], cell[2]).unwrap_or(0);
                            model
                                .voxels()
                                .filter(|v| v.index == seed_idx && seed_idx != 0)
                                .map(|v| (v.x, v.y, v.z))
                                .collect::<Vec<_>>()
                        }
                        RegionMode::Connected => vox_core::ops::flood_region_ex(
                            model,
                            cell,
                            true,
                            self.region_geo,
                            self.region_8,
                        ),
                    };
                    if shift && alt_key {
                        for c in region {
                            self.selection.remove(&c);
                        }
                    } else if shift {
                        self.selection.extend(region);
                    } else {
                        self.selection = region.into_iter().collect();
                    }
                }
                self.status = format!("selected {} voxel(s)", self.selection.len());
                return;
            }
            BrushMode::Pattern => {
                let Some(pattern) = self.doc.models.get(self.pattern_model).cloned() else {
                    self.status = "pattern: no such model".into();
                    return;
                };
                let ps = pattern.size();
                let (rw, rh) = if self.pattern_rot % 2 == 1 {
                    (ps[1], ps[0])
                } else {
                    (ps[0], ps[1])
                };
                let offset = [
                    cell[0] as i32 - (rw / 2) as i32 + self.pattern_offset[0],
                    cell[1] as i32 - (rh / 2) as i32 + self.pattern_offset[1],
                    cell[2] as i32 + self.pattern_offset[2],
                ];
                let edits = vox_core::ops::pattern_stamp(
                    &pattern,
                    offset,
                    self.pattern_rot,
                    eff_tool == Tool::Erase,
                    model.size(),
                );
                self.apply_edit_mirrored(midx, edits);
                return;
            }
            BrushMode::Code => {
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
                return;
            }
            BrushMode::Marquee => {
                // Handled by drag start/stop in the central panel.
                return;
            }
        }
        // Voxel stamp honoring brush size/shape (cube or sphere);
        // the 2D shape (b_vox_vol) flattens the stamp onto the plane
        // through the stamp centre, normal to the picked face.
        let flat_axis = (0..3)
            .max_by(|&x, &y| {
                hit.normal[x]
                    .abs()
                    .partial_cmp(&hit.normal[y].abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(2);
        let stamp = |center: [u32; 3], index: u8| -> Vec<VoxelEdit> {
            let flat = |mut v: Vec<VoxelEdit>| -> Vec<VoxelEdit> {
                if self.brush_2d && self.brush_size > 1 {
                    let c = [center[0] as u8, center[1] as u8, center[2] as u8][flat_axis];
                    v.retain(|e| [e.x, e.y, e.z][flat_axis] == c);
                }
                v
            };
            if self.brush_size <= 1 {
                return vec![VoxelEdit {
                    x: center[0] as u8,
                    y: center[1] as u8,
                    z: center[2] as u8,
                    index,
                }];
            }
            if self.sphere_brush {
                flat(vox_core::ops::sphere_edits(
                    [
                        center[0] as f32 + 0.5,
                        center[1] as f32 + 0.5,
                        center[2] as f32 + 0.5,
                    ],
                    self.brush_size as f32 / 2.0,
                    index,
                    model.size(),
                ))
            } else {
                let h = self.brush_size / 2;
                let lo = [
                    center[0].saturating_sub(h),
                    center[1].saturating_sub(h),
                    center[2].saturating_sub(h),
                ];
                let hi = [
                    (lo[0] + self.brush_size - 1).min(model.size()[0] - 1),
                    (lo[1] + self.brush_size - 1).min(model.size()[1] - 1),
                    (lo[2] + self.brush_size - 1).min(model.size()[2] - 1),
                ];
                flat(vox_core::ops::box_edits(lo, hi, index, model.size()))
            }
        };
        let edits = match eff_tool {
            Tool::Erase => stamp(cell, 0),
            Tool::Paint => stamp(cell, self.selected),
            Tool::Attach => {
                let c = [
                    hit.cell[0] + hit.normal[0] as i32,
                    hit.cell[1] + hit.normal[1] as i32,
                    hit.cell[2] + hit.normal[2] as i32,
                ];
                let sz = model.size();
                if c.iter().zip(sz).any(|(&v, max)| v < 0 || v as u32 >= max) {
                    self.status = "attach refused: outside model".into();
                    return;
                }
                stamp([c[0] as u32, c[1] as u32, c[2] as u32], self.selected)
            }
        };
        self.apply_edit_mirrored(midx, edits);
    }
}
