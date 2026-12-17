//! Editing operations: picking, brush application, gizmo selection
//! transforms, patterns and marquee. Split from app.rs (see ADR/files).

use super::edit_ops::axis_expand_edits;
use super::*;

impl VoxIceApp {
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
        self.apply_pick(pick, alt, shift, dragging);
    }

    /// Everything after the camera raycast in `pick_and_apply`:
    /// Alt pipette, world selection, and the brush-mode dispatch
    /// (M-02). Split at the `pick_at` boundary so the tool/shift/
    /// pipette semantics are testable with synthetic `Pick`s.
    pub(super) fn apply_pick(&mut self, pick: Pick, alt: bool, shift: bool, dragging: bool) {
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
                        let mut mn = [
                            a[0].min(cell[0]) as u8,
                            a[1].min(cell[1]) as u8,
                            a[2].min(cell[2]) as u8,
                        ];
                        let mut mx = [
                            a[0].max(cell[0]) as u8,
                            a[1].max(cell[1]) as u8,
                            a[2].max(cell[2]) as u8,
                        ];
                        // Axis flags reset their bounds to the full
                        // model extent (REA 11 §1 [H]).
                        let sz = model.size();
                        for axis in 0..3 {
                            let on = [self.axis_x, self.axis_y, self.axis_z][axis];
                            if on {
                                mn[axis] = 0;
                                mx[axis] = (sz[axis] - 1) as u8;
                            }
                        }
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
                self.code_brush(midx, model, cell, eff_tool);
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
        // Axis extrusion applies to drag stamps only (the
        // reference click path zeroes the axis vector, REA 11).
        let edits = if dragging {
            axis_expand_edits(edits, model.size(), [self.axis_x, self.axis_y, self.axis_z])
        } else {
            edits
        };
        self.apply_edit_mirrored(midx, edits);
    }
}
