//! Journaled edit application helpers: replace-model, transforms,
//! scene ops, XS execution, material/picker commits, mirrored
//! edits, palette entries. Extracted from app.rs.

use super::*;

impl VoxIceApp {
    pub(super) fn apply_replace_model(&mut self, new_model: Model, label: &str) {
        self.apply_replace_model_on(0, new_model, label);
    }

    pub(super) fn apply_replace_model_on(&mut self, midx: usize, new_model: Model, label: &str) {
        let edits: Vec<VoxelEdit> = new_model
            .voxels()
            .map(|v| VoxelEdit {
                x: v.x,
                y: v.y,
                z: v.z,
                index: v.index,
            })
            .collect();
        let cmd = Command::ReplaceModel {
            model: midx,
            size: new_model.size(),
            voxels: edits,
        };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(_) => {
                self.status = format!("{label} applied (revision {})", self.doc.revision);
                self.render_tex = None;
            }
            Err(e) => self.status = format!("{label} refused: {e}"),
        }
    }

    pub(super) fn apply_transform(
        &mut self,
        label: &str,
        f: impl FnOnce(&Model) -> Result<Model, vox_core::transform::TransformError>,
    ) {
        self.apply_transform_on(0, label, f);
    }

    pub(super) fn execute_xs(&mut self) {
        let src = match std::fs::read_to_string(&self.xs_path) {
            Ok(s) => s,
            Err(e) => {
                self.status = format!("XS shader not readable: {e}");
                return;
            }
        };
        let Some(model) = self.doc.models.first().cloned() else {
            self.status = "no model".into();
            return;
        };
        let params = vox_core::xs::XsParams {
            sels: vec![self.selected],
            color_index: self.selected,
            mirror: [self.mirror_x, self.mirror_y, self.mirror_z],
            axis: [self.axis_x, self.axis_y, self.axis_z],
            rand: vox_core::xs::xs_rand_step(&mut self.xs_rand_state),
            ..Default::default()
        };
        match vox_core::xs::apply_xs(&model, &self.doc.palette, &src, &params) {
            Ok(out) => self.apply_replace_model(out, "XS shader"),
            Err(e) => self.status = format!("XS refused: {e}"),
        }
    }

    pub(super) fn apply_scene_op(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut vox_core::scene::SceneGraph) -> bool,
    ) {
        let mut graph = match vox_core::scene::parse_scene(&self.doc.raw_chunks) {
            Ok(g) => g,
            Err(e) => {
                self.status = format!("scene parse failed: {e}");
                return;
            }
        };
        if !f(&mut graph) {
            self.status = format!("{label} refused");
            return;
        }
        let cmd = Command::ReplaceScene { graph };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(_) => {
                self.status = format!("{label} applied (revision {})", self.doc.revision);
                self.render_tex = None;
            }
            Err(e) => self.status = format!("{label} refused: {e}"),
        }
    }

    pub(super) fn new_object(&mut self) {
        let add = Command::AddModel { size: [16, 16, 16] };
        if let Err(e) = vox_core::apply(&mut self.doc, &mut self.journal, &add) {
            self.status = format!("new object refused: {e}");
            return;
        }
        let model_id = (self.doc.models.len() - 1) as i32;
        self.apply_scene_op("New Object", |g| {
            let tid = vox_core::world::add_object(g, model_id, 0, [8, 8, 8]);
            tid >= 0
        });
    }

    /// Reload picker/material widgets from document state when the
    /// selected palette index changed.
    pub(super) fn sync_from_selection(&mut self) {
        // Viewport selection/active-model sync (before the early
        // return below): rebuild the highlight set when its size or
        // the active model changed.
        self.paint_opts.active_model = self.selection_model;
        let cur_len = self.paint_opts.selection.as_ref().map(|s| s.len());
        if self.selection.is_empty() {
            self.paint_opts.selection = None;
        } else if cur_len != Some(self.selection.len()) {
            self.paint_opts.selection = Some(self.selection.clone());
        }
        if self.synced_selected == self.selected && self.selected != 0 {
            return;
        }
        self.synced_selected = self.selected;
        let c = self.doc.palette.get(self.selected);
        self.picker_color = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
        if let Some(m) = self
            .doc
            .materials
            .get((self.selected as usize).saturating_sub(1))
        {
            self.rough_v = m.get("_rough").and_then(|s| s.parse().ok()).unwrap_or(0.1);
            self.ior_v = m.get("_ior").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            self.ri_v = m.get("_ri").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            self.density_v = m
                .get("_density")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0);
            self.metal_v = m.get("_metal").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            self.emit_v = m.get("_emit").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            self.mat_type = m.kind().unwrap_or("").to_string();
        }
        self.notes_buf = (0..32)
            .map(|i| self.doc.notes.get(i).cloned().unwrap_or_default())
            .collect();
    }

    pub(super) fn commit_picker(&mut self) {
        let c = self.picker_color;
        self.hex_buf = format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
        let cmd = Command::SetPalette {
            index: self.selected,
            rgba: [c.r(), c.g(), c.b(), c.a()],
        };
        if let Ok(n) = vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            if n > 0 {
                self.render_tex = None;
            }
        }
    }

    pub(super) fn commit_material(&mut self) {
        let id = self.selected as u16;
        if !(1..=255).contains(&id) {
            self.status = "material applies to palette indices 1..255".into();
            return;
        }
        let mut props = self.doc.materials[(id - 1) as usize].props.clone();
        let set = |props: &mut Vec<(String, String)>, k: &str, v: String| {
            if let Some(slot) = props.iter_mut().find(|(kk, _)| kk == k) {
                slot.1 = v;
            } else {
                props.push((k.to_string(), v));
            }
        };
        if self.mat_type.is_empty() {
            props.retain(|(k, _)| k != "_type");
        } else {
            set(&mut props, "_type", self.mat_type.clone());
        }
        set(&mut props, "_rough", format!("{}", self.rough_v));
        if self.metal_v > 0.0 || self.mat_type == "_metal" {
            set(&mut props, "_metal", format!("{}", self.metal_v));
        }
        if self.emit_v > 0.0 || self.mat_type == "_emit" {
            set(&mut props, "_emit", format!("{}", self.emit_v));
        }
        if self.ior_v > 0.0 || self.mat_type == "_glass" {
            set(&mut props, "_ior", format!("{}", self.ior_v));
        }
        if self.ri_v > 0.0 {
            set(&mut props, "_ri", format!("{}", self.ri_v));
        }
        if self.mat_type == "_media" {
            set(&mut props, "_density", format!("{}", self.density_v));
        }
        let cmd = Command::SetMaterial { id, props };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(_) => {
                self.status = format!("material {id} updated (revision {})", self.doc.revision);
                self.render_tex = None;
            }
            Err(e) => self.status = format!("material refused: {e}"),
        }
    }

    /// Renderer material clipboard (`mtl_copy`, Ctrl+C in Render mode).
    pub(super) fn material_copy(&mut self) {
        if let Some(m) = self
            .doc
            .materials
            .get((self.selected as usize).saturating_sub(1))
        {
            self.mat_clipboard = Some(m.props.clone());
            self.status = "material copied".into();
        }
    }

    /// Renderer material clipboard paste (`mtl_paste`, Ctrl+V).
    pub(super) fn material_paste(&mut self) {
        if let Some(props) = self.mat_clipboard.clone() {
            let cmd = Command::SetMaterial {
                id: self.selected as u16,
                props,
            };
            match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
                Ok(_) => {
                    self.status = "material pasted".into();
                    self.synced_selected = 0;
                    self.render_tex = None;
                }
                Err(e) => self.status = format!("paste refused: {e}"),
            }
        }
    }

    /// Renderer material reset (`mtl_reset`, Ctrl+R).
    pub(super) fn material_reset(&mut self) {
        let id = self.selected as u16;
        let cmd = Command::SetMaterial {
            id,
            props: vox_core::Material::new(id).props,
        };
        if vox_core::apply(&mut self.doc, &mut self.journal, &cmd).is_ok() {
            self.synced_selected = 0;
            self.status = "material reset to diffuse".into();
        }
    }

    /// Apply edits plus their mirror images across enabled mirror
    /// planes (reference Mirror 1/2/3), as one journaled command.
    pub(super) fn apply_edit_mirrored(&mut self, midx: usize, edits: Vec<VoxelEdit>) {
        // REA 09 §3: CPU mirror application uses `mirror & ~axis`
        // per axis — an enabled axis suppresses mirroring there.
        let mx = self.mirror_x && !self.axis_x;
        let my = self.mirror_y && !self.axis_y;
        let mz = self.mirror_z && !self.axis_z;
        if !(mx || my || mz) {
            self.apply_edit(midx, edits);
            return;
        }
        let Some(model) = self.doc.models.get(midx) else {
            self.apply_edit(midx, edits);
            return;
        };
        let s = model.size();
        let mut all = edits.clone();
        for mask in 1..8u8 {
            if (mask & 1 != 0 && !mx) || (mask & 2 != 0 && !my) || (mask & 4 != 0 && !mz) {
                continue;
            }
            for e in &edits {
                all.push(VoxelEdit {
                    x: if mask & 1 != 0 {
                        (s[0] - 1) as u8 - e.x
                    } else {
                        e.x
                    },
                    y: if mask & 2 != 0 {
                        (s[1] - 1) as u8 - e.y
                    } else {
                        e.y
                    },
                    z: if mask & 4 != 0 {
                        (s[2] - 1) as u8 - e.z
                    } else {
                        e.z
                    },
                    index: e.index,
                });
            }
        }
        self.apply_edit(midx, all);
    }

    pub(super) fn apply_palette_entries(&mut self, entries: Vec<[u8; 4]>, label: &str) {
        let cmd = Command::ReplacePalette { entries };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(_) => {
                self.status = format!("{label} applied");
                self.synced_selected = 0;
                self.render_tex = None;
            }
            Err(e) => self.status = format!("{label} refused: {e}"),
        }
    }

    pub(super) fn apply_edit(&mut self, model: usize, edits: Vec<VoxelEdit>) {
        if edits.is_empty() {
            return;
        }
        let cmd = Command::SetVoxels {
            model,
            voxels: edits,
        };
        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
            Ok(n) => {
                if n > 0 {
                    self.status = format!("edit: {n} voxel(s), revision {}", self.doc.revision);
                    self.render_tex = None;
                }
            }
            Err(e) => self.status = format!("edit refused: {e}"),
        }
    }
}

/// Axis-mode stamp expansion (REA `11-rea-axis-cpu.md` [H]):
/// flagged axes extrude the stamp to the full model extent
/// (bounds reset to `[0, size-1]`), matching the reference
/// box-fill of full lines/planes. Applied to drag stamps only —
/// the reference click path passes a zeroed axis vector.
pub(super) fn axis_expand_edits(
    edits: Vec<VoxelEdit>,
    size: [u32; 3],
    axis: [bool; 3],
) -> Vec<VoxelEdit> {
    if !axis.iter().any(|a| *a) {
        return edits;
    }
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<VoxelEdit> = Vec::new();
    let mut push = |x: u32, y: u32, z: u32, index: u8, out: &mut Vec<VoxelEdit>| {
        let key = (x as u8, y as u8, z as u8);
        if seen.insert(key) {
            out.push(VoxelEdit {
                x: key.0,
                y: key.1,
                z: key.2,
                index,
            });
        }
    };
    for e in &edits {
        let xs: Vec<u32> = if axis[0] {
            (0..size[0]).collect()
        } else {
            vec![e.x as u32]
        };
        let ys: Vec<u32> = if axis[1] {
            (0..size[1]).collect()
        } else {
            vec![e.y as u32]
        };
        let zs: Vec<u32> = if axis[2] {
            (0..size[2]).collect()
        } else {
            vec![e.z as u32]
        };
        for &x in &xs {
            for &y in &ys {
                for &z in &zs {
                    push(x, y, z, e.index, &mut out);
                }
            }
        }
    }
    out
}
