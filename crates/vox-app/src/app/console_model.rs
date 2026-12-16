//! Console model-local command groups (selection, voxel ops,
//! transforms, palette). Extracted from console.rs; the dispatch
//! in exec_console delegates here first. Returns true when the
//! command was handled.

use super::*;

impl VoxIceApp {
    pub(super) fn exec_model_cmd(&mut self, cmd: &str, parts: &[&str], midx: usize) -> bool {
        let arg = |i: usize| parts.get(i).copied();
        match cmd {
            "sel_all" | "sel_none" | "sel_inv" => {
                let Some(model) = self.doc.models.get(midx) else {
                    return true;
                };
                match cmd {
                    "sel_all" => {
                        self.selection = model.voxels().map(|v| (v.x, v.y, v.z)).collect();
                    }
                    "sel_none" => self.selection.clear(),
                    _ => {
                        let occupied: std::collections::HashSet<(u8, u8, u8)> =
                            model.voxels().map(|v| (v.x, v.y, v.z)).collect();
                        self.selection = occupied.difference(&self.selection).copied().collect();
                    }
                }
                self.status = format!("selection: {} voxel(s)", self.selection.len());
            }
            "copy" => self.copy_selection(),
            "cut" => self.cut_selection(),
            "paste" => self.paste_clipboard(),
            "zero" => {
                if let Some(m) = self.doc.models.get(midx) {
                    let size = m.size();
                    self.apply_replace_model_on(midx, Model::new(size).unwrap(), "zero");
                }
            }
            "full" => {
                if let Some(m) = self.doc.models.get(midx) {
                    let s = m.size();
                    let cmd = Command::FillBox {
                        model: midx,
                        min: [0, 0, 0],
                        max: [(s[0] - 1) as u8, (s[1] - 1) as u8, (s[2] - 1) as u8],
                        index: self.selected,
                    };
                    let _ = vox_core::apply(&mut self.doc, &mut self.journal, &cmd);
                    self.status = "full".into();
                }
            }
            "fill" => {
                let Some(model) = self.doc.models.get(midx).cloned() else {
                    return true;
                };
                if !self.selection.is_empty() {
                    let edits: Vec<VoxelEdit> = self
                        .selection
                        .iter()
                        .map(|&(x, y, z)| VoxelEdit {
                            x,
                            y,
                            z,
                            index: self.selected,
                        })
                        .collect();
                    self.apply_edit(midx, edits);
                } else if let Some(first) = model.voxels().next() {
                    let region = vox_core::ops::flood_region(
                        &model,
                        [first.x as u32, first.y as u32, first.z as u32],
                        true,
                    );
                    let edits: Vec<VoxelEdit> = region
                        .into_iter()
                        .map(|(x, y, z)| VoxelEdit {
                            x,
                            y,
                            z,
                            index: self.selected,
                        })
                        .collect();
                    self.apply_edit(midx, edits);
                }
            }
            "inv" => {
                let Some(model) = self.doc.models.get(midx).cloned() else {
                    return true;
                };
                let s = model.size();
                let occupied: std::collections::HashSet<(u8, u8, u8)> =
                    model.voxels().map(|v| (v.x, v.y, v.z)).collect();
                let mut edits = Vec::new();
                for z in 0..s[2] as u8 {
                    for y in 0..s[1] as u8 {
                        for x in 0..s[0] as u8 {
                            let idx = if occupied.contains(&(x, y, z)) {
                                0
                            } else {
                                self.selected
                            };
                            edits.push(VoxelEdit {
                                x,
                                y,
                                z,
                                index: idx,
                            });
                        }
                    }
                }
                self.apply_edit(midx, edits);
            }
            "size" => {
                let parsed: Option<[u32; 3]> = (|| {
                    Some([
                        arg(1)?.parse().ok()?,
                        arg(2)?.parse().ok()?,
                        arg(3)?.parse().ok()?,
                    ])
                })();
                let Some(ns) = parsed else {
                    self.status = "size needs x y z".into();
                    return true;
                };
                let Some(old) = self.doc.models.get(midx).cloned() else {
                    return true;
                };
                match Model::new(ns) {
                    Ok(mut fresh) => {
                        for v in old.voxels() {
                            if (v.x as u32) < ns[0] && (v.y as u32) < ns[1] && (v.z as u32) < ns[2]
                            {
                                let _ = fresh.set(v.x as u32, v.y as u32, v.z as u32, v.index);
                            }
                        }
                        let edits: Vec<VoxelEdit> = fresh
                            .voxels()
                            .map(|v| VoxelEdit {
                                x: v.x,
                                y: v.y,
                                z: v.z,
                                index: v.index,
                            })
                            .collect();
                        let _ = edits;
                        let cmd = Command::ReplaceModel {
                            model: midx,
                            size: ns,
                            voxels: fresh
                                .voxels()
                                .map(|v| VoxelEdit {
                                    x: v.x,
                                    y: v.y,
                                    z: v.z,
                                    index: v.index,
                                })
                                .collect(),
                        };
                        match vox_core::apply(&mut self.doc, &mut self.journal, &cmd) {
                            Ok(_) => self.status = "size applied".into(),
                            Err(e) => self.status = format!("size refused: {e}"),
                        }
                    }
                    Err(e) => self.status = format!("size refused: {e}"),
                }
            }
            "shrink" => {
                let Some(model) = self.doc.models.get(midx).cloned() else {
                    return true;
                };
                let mut lo = [u32::MAX; 3];
                let mut hi = [0u32; 3];
                for v in model.voxels() {
                    lo[0] = lo[0].min(v.x as u32);
                    lo[1] = lo[1].min(v.y as u32);
                    lo[2] = lo[2].min(v.z as u32);
                    hi[0] = hi[0].max(v.x as u32);
                    hi[1] = hi[1].max(v.y as u32);
                    hi[2] = hi[2].max(v.z as u32);
                }
                if lo[0] == u32::MAX {
                    self.status = "shrink: model empty".into();
                    return true;
                }
                let ns = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
                let mut fresh = Model::new(ns).unwrap();
                for v in model.voxels() {
                    let _ = fresh.set(
                        v.x as u32 - lo[0],
                        v.y as u32 - lo[1],
                        v.z as u32 - lo[2],
                        v.index,
                    );
                }
                self.apply_replace_model_on(midx, fresh, "shrink");
            }
            "fit" => {
                // Fit Model Size: shrink the canvas to the content
                // extent measured from the origin (voxels keep their
                // coordinates; unlike shrink, no translation).
                let Some(model) = self.doc.models.get(midx).cloned() else {
                    return true;
                };
                let mut hi = [0u32; 3];
                for v in model.voxels() {
                    hi[0] = hi[0].max(v.x as u32 + 1);
                    hi[1] = hi[1].max(v.y as u32 + 1);
                    hi[2] = hi[2].max(v.z as u32 + 1);
                }
                if hi == [0, 0, 0] {
                    self.status = "fit: model empty".into();
                    return true;
                }
                let mut fresh = Model::new(hi).unwrap();
                for v in model.voxels() {
                    let _ = fresh.set(v.x as u32, v.y as u32, v.z as u32, v.index);
                }
                self.apply_replace_model_on(midx, fresh, "fit");
            }
            "flip" | "mir" => match arg(1).and_then(Self::axis_of) {
                Some(a) => {
                    self.apply_transform_on(midx, "flip", |m| vox_core::transform::flip(m, a))
                }
                None => self.status = "flip needs axis x|y|z".into(),
            },
            "dia" => match arg(1).and_then(Self::axis_of) {
                // dia <axis>: transpose across the diagonal containing <axis>
                // (the other two axes swap).
                Some(a) => {
                    let (u, v) = match a {
                        0 => (1, 2),
                        1 => (0, 2),
                        _ => (0, 1),
                    };
                    self.apply_transform_on(midx, "dia", |m| {
                        vox_core::transform::swap_axes(m, u, v)
                    });
                }
                None => self.status = "dia needs axis x|y|z".into(),
            },
            "loop" => {
                let a = arg(1).and_then(Self::axis_of);
                let off: Option<i32> = arg(2).and_then(|s| s.parse().ok());
                match (a, off) {
                    (Some(a), Some(o)) => self.apply_transform_on(midx, "loop", |m| {
                        vox_core::transform::loop_shift(m, a, o)
                    }),
                    _ => self.status = "loop needs axis offset".into(),
                }
            }
            "rot90" => match arg(1).and_then(Self::axis_of) {
                Some(a) => {
                    self.apply_transform_on(midx, "rot90", |m| vox_core::transform::rot90(m, a, 1))
                }
                None => self.status = "rot90 needs axis".into(),
            },
            "rot" => {
                let a = arg(1).and_then(Self::axis_of);
                let deg: Option<i32> = arg(2).and_then(|s| s.parse().ok());
                match (a, deg) {
                    (Some(a), Some(d)) if d % 90 == 0 => {
                        let dir = if d.rem_euclid(360) == 90 { 1 } else { -1 };
                        let turns = (d.rem_euclid(360) / 90).abs();
                        for _ in 0..turns {
                            self.apply_transform_on(midx, "rot", |m| {
                                vox_core::transform::rot90(m, a, dir)
                            });
                        }
                    }
                    _ => self.status = "rot needs axis + multiple-of-90 degrees".into(),
                }
            }
            "scale" => match arg(2).and_then(|s| s.parse::<f32>().ok()) {
                Some(f) if (f - 2.0).abs() < 0.01 => {
                    self.apply_transform_on(midx, "scale x2", vox_core::transform::scale2x)
                }
                Some(f) if (f - 0.5).abs() < 0.01 => {
                    self.apply_transform_on(midx, "scale half", vox_core::transform::scale_half)
                }
                _ => self.status = "scale supports factors 2 and 0.5".into(),
            },
            "x2" => self.apply_transform_on(midx, "x2", vox_core::transform::scale2x),
            "xh" => self.apply_transform_on(midx, "xh", vox_core::transform::scale_half),
            "repeat" => {
                let a = arg(1).and_then(Self::axis_of);
                let n: Option<u32> = arg(2).and_then(|s| s.parse().ok());
                match (a, n) {
                    (Some(a), Some(n)) => self.apply_transform_on(midx, "repeat", |m| {
                        vox_core::transform::repeat_axis(m, a, n)
                    }),
                    _ => self.status = "repeat needs axis count".into(),
                }
            }
            "dil" => self.apply_transform_on(midx, "dilate", vox_core::transform::dilate),
            "ero" => self.apply_transform_on(midx, "erode", vox_core::transform::erode),
            "flood" => self.apply_transform_on(midx, "flood hull", vox_core::transform::hull),
            "shear" => {
                let a = arg(1).and_then(Self::axis_of);
                let f1: Option<f32> = arg(2).and_then(|s| s.parse().ok());
                let f2: Option<f32> = arg(3).and_then(|s| s.parse().ok());
                match (a, f1, f2) {
                    (Some(axis), Some(f1), Some(f2)) => {
                        let (u, v) = match axis {
                            0 => (1, 2),
                            1 => (0, 2),
                            _ => (0, 1),
                        };
                        self.apply_transform_on(midx, "shear", |m| {
                            vox_core::transform::shear(m, axis, u, f1)
                        });
                        self.apply_transform_on(midx, "shear", |m| {
                            vox_core::transform::shear(m, axis, v, f2)
                        });
                    }
                    _ => self.status = "shear needs axis f1 f2".into(),
                }
            }
            "noise" => {
                let seed: u64 = arg(1).and_then(|s| s.parse().ok()).unwrap_or(1);
                let scale: f32 = arg(2).and_then(|s| s.parse().ok()).unwrap_or(4.0);
                let mn: f32 = arg(3).and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let mx: f32 = arg(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
                if let Some(m) = self.doc.models.get(midx).cloned() {
                    let edits =
                        vox_core::ops::noise_edits(&m, seed, scale, (mn + mx) / 2.0, self.selected);
                    self.apply_edit(midx, edits);
                }
            }
            "maze" => {
                let idx = self.selected;
                self.apply_transform_on(midx, "maze", |m| {
                    vox_core::ops::maze_model(m.size(), 42, idx)
                        .map_err(vox_core::transform::TransformError::from)
                });
            }
            "rand" => {
                let mn: u8 = arg(1).and_then(|s| s.parse().ok()).unwrap_or(1);
                let mx: u8 = arg(2).and_then(|s| s.parse().ok()).unwrap_or(255);
                if let Some(m) = self.doc.models.get(midx).cloned() {
                    let mut state = 0x1234_5678u64;
                    let span = (mx.saturating_sub(mn) as u64) + 1;
                    let mut edits = Vec::new();
                    for v in m.voxels() {
                        state = state
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        let r = mn + ((state >> 33) % span.max(1)) as u8;
                        edits.push(VoxelEdit {
                            x: v.x,
                            y: v.y,
                            z: v.z,
                            index: r.min(mx),
                        });
                    }
                    self.apply_edit(midx, edits);
                }
            }
            "pal" => return self.exec_pal_cmd(parts),
            _ => return false,
        }
        true
    }
}
