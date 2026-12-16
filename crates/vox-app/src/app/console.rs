//! F1 console: the reference command language (subset, documented).
//!
//! Supported (model-local, on the selection model unless noted):
//! `help`, `set pt_mode|cam_slot`, `cam focus|face|x|y|z`,
//! `sel_all|sel_none|sel_inv`, `copy|cut|paste`, `zero`, `full`, `fill`,
//! `inv`, `size`, `shrink`, `flip`, `loop`, `rot90`, `rot` (90° steps),
//! `scale` (2 / 0.5), `x2`, `xh`, `repeat`, `mir`, `dia`, `dil`, `ero`,
//! `flood` (hull), `xs <path>`, `o <fmt>` (export to ./export/), `lay_name`.
//! Everything goes through journaled commands, so console edits undo
//! exactly like mouse edits.

use super::*;

impl VoxIceApp {
    pub fn apply_transform_on(
        &mut self,
        midx: usize,
        label: &str,
        f: impl FnOnce(&Model) -> Result<Model, vox_core::transform::TransformError>,
    ) {
        let Some(model) = self.doc.models.get(midx) else {
            self.status = format!("{label} refused: no such model");
            return;
        };
        match f(model) {
            Ok(new_model) => {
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
            Err(e) => self.status = format!("{label} refused: {e}"),
        }
    }

    fn axis_of(s: &str) -> Option<usize> {
        match s {
            "x" => Some(0),
            "y" => Some(1),
            "z" => Some(2),
            _ => None,
        }
    }

    /// Copy selection (or all occupied voxels) of the selection model.
    pub fn copy_selection(&mut self) {
        let midx = self.selection_model;
        let Some(model) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let coords: Vec<(u8, u8, u8)> = if self.selection.is_empty() {
            model.voxels().map(|v| (v.x, v.y, v.z)).collect()
        } else {
            self.selection.iter().copied().collect()
        };
        self.clipboard = coords
            .iter()
            .filter_map(|&(x, y, z)| {
                model
                    .get(x as u32, y as u32, z as u32)
                    .ok()
                    .filter(|&i| i != 0)
                    .map(|index| VoxelEdit { x, y, z, index })
            })
            .collect();
        self.status = format!("copied {} voxel(s)", self.clipboard.len());
    }

    pub fn cut_selection(&mut self) {
        self.copy_selection();
        let edits: Vec<VoxelEdit> = self
            .clipboard
            .iter()
            .map(|e| VoxelEdit { index: 0, ..*e })
            .collect();
        let midx = self.selection_model;
        self.apply_edit(midx, edits);
    }

    pub fn paste_clipboard(&mut self) {
        let edits = self.clipboard.clone();
        let midx = self.selection_model;
        self.apply_edit(midx, edits);
    }

    pub fn exec_console(&mut self, line: &str) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some(cmd) = parts.first() else { return };
        let midx = self.selection_model;
        let arg = |i: usize| parts.get(i).copied();
        match *cmd {
            "help" => {
                self.status = "console: set pt_mode|cam_slot|pt_b_*|rm_b_*|b_mirror_*|b_axis_* · cam focus|face|x|y|z · sel_all|sel_none|sel_inv · copy|cut|paste · zero|full|fill|inv · size|shrink|fit · flip|loop|rot90|rot|scale|x2|xh|repeat|mir|dia <axis> · dil|ero|flood · xs <path> · task stop|status · o <fmt> · lay_name <id> <name>".into();
            }
            "task" => match arg(1) {
                Some("stop") => {
                    self.pt_playing = false;
                    self.status = "task stopped".into();
                }
                _ => {
                    self.status = format!(
                        "task: mode {:?}, PT {} ({} pass(es))",
                        self.mode,
                        if self.pt_playing {
                            "playing"
                        } else {
                            "stopped"
                        },
                        self.pt_passes
                    );
                }
            },
            "set" => match arg(1) {
                Some("pt_mode") => {
                    self.mode = if self.mode == Mode::Model {
                        Mode::Render
                    } else {
                        Mode::Model
                    };
                    self.status = "pt_mode toggled".into();
                }
                Some("cam_slot") => {
                    if let Some(n) = arg(2)
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|n| *n < 10)
                    {
                        self.cam_slot = n;
                        self.status = format!("cam_slot {n}");
                    } else {
                        self.status = "cam_slot needs 0..9".into();
                    }
                }
                Some(var)
                    if var.starts_with("pt_b_")
                        || var.starts_with("rm_b_")
                        || var.starts_with("b_mirror_")
                        || var.starts_with("b_axis_") =>
                {
                    let val: Option<bool> = arg(2).and_then(|s| match s {
                        "0" | "false" => Some(false),
                        "1" | "true" => Some(true),
                        _ => None,
                    });
                    let flip = |cur: &mut bool| {
                        *cur = val.unwrap_or(!*cur);
                    };
                    match var {
                        "pt_b_edge" => flip(&mut self.pt_edge),
                        "pt_b_grid" | "pt_b_gd" | "pt_b_gd_grid" => flip(&mut self.pt_ground),
                        "pt_b_sw" => flip(&mut self.pt_sun),
                        "pt_b_bg_c" | "pt_b_bg_a" => flip(&mut self.pt_transparent),
                        "rm_b_edge" => flip(&mut self.paint_opts.edges),
                        "rm_b_grid" => flip(&mut self.paint_opts.grid),
                        "rm_b_frame" => flip(&mut self.paint_opts.frame),
                        "rm_b_bo" => flip(&mut self.paint_opts.bg_objects),
                        "rm_b_sw" => flip(&mut self.paint_opts.shadow),
                        "rm_b_wire" => flip(&mut self.paint_opts.wireframe),
                        "b_mirror_x" => flip(&mut self.mirror_x),
                        "b_mirror_y" => flip(&mut self.mirror_y),
                        "b_mirror_z" => flip(&mut self.mirror_z),
                        "b_axis_x" => flip(&mut self.axis_x),
                        "b_axis_y" => flip(&mut self.axis_y),
                        "b_axis_z" => flip(&mut self.axis_z),
                        _ => {}
                    }
                    self.status = format!("set {var} = {:?}", arg(2));
                }
                _ => self.status = format!("set: unsupported variable {:?}", arg(1)),
            },
            "cam" => match arg(1) {
                Some("focus") => {
                    self.camera.target_offset = [0.0; 3];
                    self.camera.zoom = 1.0;
                    self.camera.azimuth_deg = 45.0;
                    self.camera.elevation_deg = 35.0;
                    self.status = "cam focus".into();
                }
                Some("face") => {
                    self.camera.azimuth_deg = -90.0;
                    self.camera.elevation_deg = 0.0;
                    self.status = "cam face (front)".into();
                }
                Some(a) if Self::axis_of(a).is_some() => {
                    if let Some(v) = arg(2).and_then(|s| s.parse::<f32>().ok()) {
                        self.camera.target_offset[Self::axis_of(a).unwrap()] = v;
                        self.status = format!("cam {a} = {v}");
                    }
                }
                _ => self.status = "cam: expected focus|face|x|y|z".into(),
            },
            "sel_all" | "sel_none" | "sel_inv" => {
                let Some(model) = self.doc.models.get(midx) else {
                    return;
                };
                match *cmd {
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
                    return;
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
                    return;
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
                    return;
                };
                let Some(old) = self.doc.models.get(midx).cloned() else {
                    return;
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
                    return;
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
                    return;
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
                    return;
                };
                let mut hi = [0u32; 3];
                for v in model.voxels() {
                    hi[0] = hi[0].max(v.x as u32 + 1);
                    hi[1] = hi[1].max(v.y as u32 + 1);
                    hi[2] = hi[2].max(v.z as u32 + 1);
                }
                if hi == [0, 0, 0] {
                    self.status = "fit: model empty".into();
                    return;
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
            "pal" => match arg(1) {
                Some("mask") => {
                    let mut used = [false; 256];
                    for m in &self.doc.models {
                        for v in m.voxels() {
                            used[v.index as usize] = true;
                        }
                    }
                    let entries: Vec<[u8; 4]> = self
                        .doc
                        .palette
                        .entries()
                        .iter()
                        .enumerate()
                        .map(|(i, c)| {
                            if i > 0 && !used[i] {
                                [0, 0, 0, 0]
                            } else {
                                [c.r, c.g, c.b, c.a]
                            }
                        })
                        .collect();
                    self.apply_palette_entries(entries, "pal mask");
                }
                Some("sort") => {
                    let hue = |e: &[u8; 4]| -> f32 {
                        let (r, g, b) = (
                            e[0] as f32 / 255.0,
                            e[1] as f32 / 255.0,
                            e[2] as f32 / 255.0,
                        );
                        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
                        if mx == mn || e[3] == 0 {
                            return 999.0;
                        }
                        let d = mx - mn;
                        if mx == r {
                            (60.0 * ((g - b) / d) % 360.0 + 360.0) % 360.0
                        } else if mx == g {
                            60.0 * ((b - r) / d) + 120.0
                        } else {
                            60.0 * ((r - g) / d) + 240.0
                        }
                    };
                    let mut rest: Vec<[u8; 4]> = self
                        .doc
                        .palette
                        .entries()
                        .iter()
                        .skip(1)
                        .map(|c| [c.r, c.g, c.b, c.a])
                        .collect();
                    rest.sort_by(|a, b| {
                        hue(a)
                            .partial_cmp(&hue(b))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    let mut full = vec![[0u8; 4]];
                    full.extend(rest);
                    self.apply_palette_entries(full, "pal sort");
                }
                _ => self.status = "pal: expected mask|sort".into(),
            },
            "xs" => match arg(1) {
                Some(p) => {
                    self.xs_path = p.to_string();
                    self.execute_xs();
                }
                None => self.status = "xs needs a shader path".into(),
            },
            "o" => self.console_export(arg(1)),
            "lay_name" => {
                let id: Option<i32> = arg(1).and_then(|s| s.parse().ok());
                let name = parts
                    .get(2..)
                    .map(|rest| rest.join(" "))
                    .unwrap_or_default();
                match id {
                    Some(id) if !name.is_empty() => self.apply_scene_op("rename layer", |g| {
                        vox_core::world::rename_layer(g, id, &name)
                    }),
                    _ => self.status = "lay_name needs id and name".into(),
                }
            }
            other => {
                self.status = format!("unknown command '{other}' (type help)");
            }
        }
    }

    fn console_export(&mut self, fmt: Option<&str>) {
        let Some(fmt) = fmt else {
            self.status = "o needs a format (obj|obj-sel|ply|mc|xraw|slab|qb|vox|ice)".into();
            return;
        };
        let model = self.doc.models.first().cloned();
        let Some(model) = model else {
            self.status = "o: no model".into();
            return;
        };
        let dir = std::path::Path::new(&self.prefs.export_dir);
        if let Err(e) = std::fs::create_dir_all(dir) {
            self.status = format!("o: cannot create export/: {e}");
            return;
        }
        let base = dir.join("model");
        let result: Result<String, String> = (|| match fmt {
            "obj" => {
                let (obj, mtl) = vox_formats::mesh::export_obj(
                    &self.doc,
                    "model",
                    &vox_formats::mesh::MeshOptions {
                        scale: self.prefs.mesh_scale,
                        merge_faces: self.prefs.merge_faces,
                        ..Default::default()
                    },
                );
                std::fs::write(base.with_extension("obj"), obj).map_err(|e| e.to_string())?;
                std::fs::write(base.with_extension("mtl"), mtl).map_err(|e| e.to_string())?;
                Ok("export/model.obj (+mtl)".into())
            }
            "obj-sel" => {
                // Selection-only OBJ: restrict the active model to the
                // current voxel selection, then export normally.
                if self.selection.is_empty() {
                    return Err("obj-sel: empty selection".into());
                }
                let mut subdoc = self.doc.clone();
                let midx = self.selection_model.min(subdoc.models.len() - 1);
                subdoc.models[midx] = vox_formats::mesh::selection_model(&model, &self.selection);
                subdoc.raw_chunks.clear();
                let (obj, mtl) = vox_formats::mesh::export_obj(
                    &subdoc,
                    "model",
                    &vox_formats::mesh::MeshOptions {
                        scale: self.prefs.mesh_scale,
                        merge_faces: self.prefs.merge_faces,
                        ..Default::default()
                    },
                );
                std::fs::write(base.with_extension("obj"), obj).map_err(|e| e.to_string())?;
                std::fs::write(base.with_extension("mtl"), mtl).map_err(|e| e.to_string())?;
                Ok("export/model.obj (selection)".into())
            }
            "ply" => {
                let ply = vox_formats::mesh::export_ply(
                    &self.doc,
                    &vox_formats::mesh::MeshOptions {
                        scale: self.prefs.mesh_scale,
                        merge_faces: self.prefs.merge_faces,
                        ..Default::default()
                    },
                );
                std::fs::write(base.with_extension("ply"), ply).map_err(|e| e.to_string())?;
                Ok("export/model.ply".into())
            }
            "mc" => {
                let opts = vox_formats::mesh::MeshOptions {
                    y_up: false,
                    ..Default::default()
                };
                let ply = vox_formats::mc::export_mc_ply(&model, &self.doc.palette, &opts);
                std::fs::write(base.with_extension("ply"), ply).map_err(|e| e.to_string())?;
                Ok("export/model.ply (marching cubes)".into())
            }
            "xraw" => {
                std::fs::write(
                    base.with_extension("xraw"),
                    vox_formats::xraw::write_xraw(&model, &self.doc.palette),
                )
                .map_err(|e| e.to_string())?;
                Ok("export/model.xraw".into())
            }
            "slab" => {
                std::fs::write(
                    base.with_extension("slab"),
                    vox_formats::slab::write_slab(&model, &self.doc.palette),
                )
                .map_err(|e| e.to_string())?;
                Ok("export/model.slab".into())
            }
            "qb" => {
                std::fs::write(
                    base.with_extension("qb"),
                    vox_formats::qb::write_qb(&self.doc),
                )
                .map_err(|e| e.to_string())?;
                Ok("export/model.qb".into())
            }
            "vox" => {
                std::fs::write(
                    base.with_extension("vox"),
                    vox_formats::write_vox(&self.doc),
                )
                .map_err(|e| e.to_string())?;
                Ok("export/model.vox".into())
            }
            "ice" => {
                let ice = vox_ice::IceDocument {
                    document: self.doc.clone(),
                    extra_sections: vec![],
                    warnings: vec![],
                };
                std::fs::write(base.with_extension("ice"), vox_ice::write_ice(&ice))
                    .map_err(|e| e.to_string())?;
                Ok("export/model.ice".into())
            }
            other => Err(format!("unsupported export format '{other}'")),
        })();
        self.status = match result {
            Ok(s) => format!("o: wrote {s}"),
            Err(e) => format!("o refused: {e}"),
        };
    }
}
