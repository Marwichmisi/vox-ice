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
            "sel_col" => {
                // `sel_col <index>`: select every voxel of the
                // selection model carrying this palette index.
                match (
                    arg(1).and_then(|s| s.parse::<u8>().ok()),
                    self.doc.models.get(midx),
                ) {
                    (Some(idx), Some(model)) => {
                        self.selection = model
                            .voxels()
                            .filter(|v| v.index == idx)
                            .map(|v| (v.x, v.y, v.z))
                            .collect();
                        self.status = format!("sel_col {idx}: {} voxel(s)", self.selection.len());
                    }
                    _ => self.status = "sel_col needs a palette index 0..255".into(),
                }
            }
            "prim" => {
                // `prim <elli|cyli|pyra|cone|noise> [radius]`: stamp a
                // primitive centred in the selection model (same
                // generators as the Modify panel; radius overrides
                // the quarter-size default when given).
                let Some(model) = self.doc.models.get(midx).cloned() else {
                    return true;
                };
                let s = model.size();
                let center = [s[0] as f32 / 2.0, s[1] as f32 / 2.0, s[2] as f32 / 2.0];
                let radius: Option<f32> =
                    arg(2)
                        .and_then(|t| t.parse().ok())
                        .or(if self.prim_radius > 0.0 {
                            Some(self.prim_radius)
                        } else {
                            None
                        });
                let idx = self.selected;
                let edits = match arg(1) {
                    Some("elli") => {
                        let r = radius.unwrap_or((s[0].min(s[1]).min(s[2]) as f32) / 4.0);
                        vox_core::ops::ellipsoid_edits(center, [r, r, r], idx, s)
                    }
                    Some("cyli") => {
                        let r = radius.unwrap_or((s[0].min(s[1]) as f32) / 4.0);
                        vox_core::ops::cylinder_edits(center, 2, r, idx, s)
                    }
                    Some("pyra") => {
                        let r = radius.unwrap_or((s[0].min(s[1]) as f32) / 3.0);
                        vox_core::ops::pyramid_edits(
                            [center[0], center[1]],
                            0.5,
                            r,
                            s[2] as f32 * 0.8,
                            idx,
                            s,
                        )
                    }
                    Some("cone") => {
                        let r = radius.unwrap_or((s[0].min(s[1]) as f32) / 3.0);
                        vox_core::ops::cone_edits(
                            [center[0], center[1]],
                            0.5,
                            r,
                            s[2] as f32 * 0.8,
                            idx,
                            s,
                        )
                    }
                    Some("noise") => vox_core::ops::noise_edits(
                        &model,
                        7,
                        radius.unwrap_or((self.brush_size * 2) as f32),
                        0.6,
                        idx,
                    ),
                    _ => {
                        self.status = "prim: elli|cyli|pyra|cone|noise [radius]".into();
                        return true;
                    }
                };
                self.apply_edit(midx, edits);
            }
            "pal_sel" => match arg(1).and_then(|s| s.parse::<u8>().ok()) {
                Some(idx) => {
                    self.selected = idx;
                    self.status = format!("pal_sel {idx}");
                }
                None => self.status = "pal_sel needs an index 0..255".into(),
            },
            "pal_set" => {
                // `pal_set <idx> <RRGGBB>` or `pal_set <idx> <r> <g> <b>`.
                let idx = arg(1).and_then(|s| s.parse::<u8>().ok());
                let rgb: Option<[u8; 3]> = (|| {
                    if let Some(hex) = arg(2) {
                        if let Ok(v) = u32::from_str_radix(hex.trim_start_matches('#'), 16) {
                            if hex.trim_start_matches('#').len() == 6 {
                                return Some([
                                    ((v >> 16) & 0xFF) as u8,
                                    ((v >> 8) & 0xFF) as u8,
                                    (v & 0xFF) as u8,
                                ]);
                            }
                        }
                    }
                    Some([
                        arg(2)?.parse().ok()?,
                        arg(3)?.parse().ok()?,
                        arg(4)?.parse().ok()?,
                    ])
                })();
                match (idx, rgb) {
                    (Some(i), Some(c)) if i > 0 => {
                        let mut entries: Vec<[u8; 4]> = self
                            .doc
                            .palette
                            .entries()
                            .iter()
                            .map(|e| [e.r, e.g, e.b, e.a])
                            .collect();
                        entries[i as usize] = [c[0], c[1], c[2], 255];
                        self.apply_palette_entries(entries, "pal_set");
                    }
                    _ => self.status = "pal_set needs idx + RRGGBB (or r g b)".into(),
                }
            }
            "pal_add" | "pal_mul" => {
                // `pal_add <idx|all> <dr> <dg> <db>` (clamped add) /
                // `pal_mul <idx|all> <factor>` (RGB scale), applied
                // through the journaled palette command.
                let targets: Vec<u8> = match arg(1) {
                    Some("all") => (1..=255u16).map(|i| i as u8).collect(),
                    Some(t) => t.parse::<u8>().map(|i| vec![i]).unwrap_or_default(),
                    None => Vec::new(),
                };
                if targets.is_empty() {
                    self.status = "pal_add|pal_mul needs idx|all".into();
                    return true;
                }
                let mut entries: Vec<[u8; 4]> = self
                    .doc
                    .palette
                    .entries()
                    .iter()
                    .map(|e| [e.r, e.g, e.b, e.a])
                    .collect();
                if cmd == "pal_add" {
                    let d = (|| {
                        Some([
                            arg(2)?.parse::<i32>().ok()?,
                            arg(3)?.parse::<i32>().ok()?,
                            arg(4)?.parse::<i32>().ok()?,
                        ])
                    })();
                    match d {
                        Some(d) => {
                            for &i in &targets {
                                for (v, dd) in entries[i as usize][..3].iter_mut().zip(d) {
                                    *v = (*v as i32 + dd).clamp(0, 255) as u8;
                                }
                            }
                            self.apply_palette_entries(entries, "pal_add");
                        }
                        None => self.status = "pal_add needs dr dg db".into(),
                    }
                } else {
                    match arg(2).and_then(|t| t.parse::<f32>().ok()) {
                        Some(f) => {
                            for &i in &targets {
                                for v in entries[i as usize][..3].iter_mut() {
                                    *v = (*v as f32 * f).round().clamp(0.0, 255.0) as u8;
                                }
                            }
                            self.apply_palette_entries(entries, "pal_mul");
                        }
                        None => self.status = "pal_mul needs a factor".into(),
                    }
                }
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
            "scale" => {
                // `scale <axes> <factor>` (e.g. `scale x 2`,
                // `scale xyz 0.5`); legacy `scale <factor>` = all axes.
                let legacy = arg(1).map(|t| t.parse::<f32>().is_ok()).unwrap_or(false);
                let (mask, factor) = if legacy {
                    (
                        [true, true, true],
                        arg(1).and_then(|t| t.parse::<f32>().ok()),
                    )
                } else {
                    let a1 = arg(1).unwrap_or("");
                    (
                        [
                            a1.contains('x') || a1.contains('X'),
                            a1.contains('y') || a1.contains('Y'),
                            a1.contains('z') || a1.contains('Z'),
                        ],
                        arg(2).and_then(|t| t.parse::<f32>().ok()),
                    )
                };
                match factor {
                    Some(f) if mask == [true, true, true] && (f - 2.0).abs() < 0.01 => {
                        self.apply_transform_on(midx, "scale x2", vox_core::transform::scale2x)
                    }
                    Some(f) if mask == [true, true, true] && (f - 0.5).abs() < 0.01 => {
                        self.apply_transform_on(midx, "scale half", vox_core::transform::scale_half)
                    }
                    Some(f) if mask.iter().any(|m| *m) => {
                        self.apply_transform_on(midx, "scale axis", |m| {
                            vox_core::transform::scale_axis(m, mask, f)
                        })
                    }
                    _ => self.status = "scale needs axes + factor (e.g. scale x 2)".into(),
                }
            }
            "x2" => self.apply_transform_on(midx, "x2", vox_core::transform::scale2x),
            "xh" => self.apply_transform_on(midx, "xh", vox_core::transform::scale_half),
            "repeat" => {
                // `repeat <axes> <n>` (e.g. `repeat xy 2` tiles both axes).
                let a1 = arg(1).unwrap_or("");
                let mask = [
                    a1.contains('x') || a1.contains('X'),
                    a1.contains('y') || a1.contains('Y'),
                    a1.contains('z') || a1.contains('Z'),
                ];
                let n: Option<u32> = arg(2).and_then(|s| s.parse().ok());
                match n {
                    Some(n) if mask.iter().any(|m| *m) => {
                        self.apply_transform_on(midx, "repeat", |m| {
                            vox_core::transform::repeat_axes(m, mask, n)
                        })
                    }
                    _ => self.status = "repeat needs axes + count (e.g. repeat xy 2)".into(),
                }
            }
            "dil" => self.apply_transform_on(midx, "dilate", vox_core::transform::dilate),
            "ero" => self.apply_transform_on(midx, "erode", vox_core::transform::erode),
            "flood" => self.apply_transform_on(midx, "flood hull", vox_core::transform::hull),
            "floodfill" => {
                if let Some(m) = self.doc.models.get(midx) {
                    let edits = vox_core::ops::flood_fill_interior(m, self.selected);
                    self.apply_edit(midx, edits);
                }
            }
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
