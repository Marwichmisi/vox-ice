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

    pub(super) fn axis_of(s: &str) -> Option<usize> {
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
        if self.exec_model_cmd(cmd, &parts, midx) {
            return;
        }
        if self.exec_world_cmd(cmd, &parts) {
            return;
        }
        match *cmd {
            "help" => {
                self.status = "console: set pt_mode|cam_slot|opos_x|y|z|pt_b_*|rm_b_*|b_mirror_*|b_axis_* · cam focus|face|save|load|x|y|z · sel_all|sel_none|sel_inv|sel_col · copy|cut|paste · zero|full|fill|inv · size|shrink|fit · flip|loop|rot90|rot|scale|x2|xh|repeat|mir|dia <axis> · dil|ero|flood|floodfill · prim <shape> [r] · pal_sel|pal_set|pal_add|pal_mul · xs|xs_load <path> · task play|stop|photo|spin|anim · denoise exec|save|close [name] · o <fmt> · lay_name|lay_vis|lay_col|lay_sort · oalign|oflip|osel_layer|s_patt|onewpatt|ounion|ointer".into();
            }
            "task" => match arg(1) {
                Some("stop") => {
                    self.pt_playing = false;
                    if let Some(c) = &self.turntable_cancel {
                        c.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    if let Some(c) = &self.anim_cancel {
                        c.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.status = "task stopped".into();
                }
                Some("play") => {
                    self.render_pt = true;
                    self.mode = Mode::Render;
                    self.pt_playing = true;
                    if self.pt_passes >= 256 {
                        self.pt_accum = None;
                        self.pt_passes = 0;
                        self.pt_auto_done = false;
                    }
                    self.status = "task play: progressive PT running".into();
                }
                Some("photo") => match self.doc.models.first().cloned() {
                    Some(m) => {
                        let f = self.render_current_frame(&m, self.render_size, 0);
                        let path = std::path::Path::new(&self.prefs.export_dir).join("photo.png");
                        self.save_frame_png(&f, &path, "task photo");
                    }
                    None => self.status = "task photo: no model".into(),
                },
                Some("spin") => {
                    // Synchronous turntable sweep via the shared job
                    // runner (R-07); the UI button uses the same
                    // runner on a cancellable background thread.
                    match self.doc.models.first().cloned() {
                        Some(m) => {
                            let frames = self.turntable_frames.max(1);
                            let job = super::turntable_job::TurntableJob {
                                model: m,
                                palette: self.doc.palette.clone(),
                                materials: self.doc.materials.clone(),
                                frames,
                                angle_deg: self.turntable_angle_deg / frames as f32,
                                azimuth0_deg: 45.0,
                                elevation_deg: 35.0,
                                blur: false,
                                pt_opts: None,
                                size: 256u32.min(self.prefs.render_buffer.max(64)),
                                ambient: self.prefs.ambient,
                                lego_inset: if self.render_shape == RenderShape::Lego {
                                    self.lego_inset
                                } else {
                                    0.0
                                },
                                export_dir: self.prefs.export_dir.clone(),
                            };
                            let cancel = std::sync::atomic::AtomicBool::new(false);
                            let written = super::turntable_job::run_turntable_job(&job, &cancel);
                            self.status = format!("task spin: wrote {written} frame(s)");
                        }
                        None => self.status = "task spin: no model".into(),
                    }
                }
                Some("anim") => {
                    // Synchronous anim render via the shared job
                    // runner (R-07); the Render tab button uses the
                    // same runner on a cancellable background thread.
                    let anims = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                        .map(|g| vox_core::world::animation_models(&g))
                        .unwrap_or_default();
                    if anims.is_empty() {
                        self.status = "task anim: no animation frames".into();
                    } else {
                        let frames: Vec<(i32, Model)> = anims
                            .iter()
                            .enumerate()
                            .filter(|(pos, _)| match self.anim_range {
                                Some((lo, hi)) => *pos >= lo && *pos <= hi,
                                None => true,
                            })
                            .filter_map(|(_, (fr, mid))| {
                                self.doc
                                    .models
                                    .get(*mid as usize)
                                    .cloned()
                                    .map(|m| (*fr, m))
                            })
                            .collect();
                        let job = super::turntable_job::AnimJob {
                            frames,
                            palette: self.doc.palette.clone(),
                            materials: self.doc.materials.clone(),
                            shape: self.render_shape,
                            pt_opts: if self.render_pt {
                                Some(self.pt_opts_for(0))
                            } else {
                                None
                            },
                            pt_edge: self.pt_edge,
                            size: 256u32.min(self.prefs.render_buffer.max(64)),
                            ambient: self.prefs.ambient,
                            cell_size: self.cell_size,
                            lego_inset: self.lego_inset,
                            export_dir: self.prefs.export_dir.clone(),
                        };
                        let cancel = std::sync::atomic::AtomicBool::new(false);
                        let written = super::turntable_job::run_anim_job(&job, &cancel);
                        self.status = format!("task anim: wrote {written} frame(s)");
                    }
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
                Some("b_mode") => match arg(2) {
                    Some("vox") => self.brush_mode = BrushMode::Vox,
                    Some("face") => self.brush_mode = BrushMode::Face,
                    Some("box") => self.brush_mode = BrushMode::Box,
                    Some("geo") => self.brush_mode = BrushMode::GeoLine,
                    Some("code") => self.brush_mode = BrushMode::Code,
                    Some("pattern") => self.brush_mode = BrushMode::Pattern,
                    _ => {
                        self.status = "b_mode: vox|face|box|geo|code|pattern".into();
                    }
                },
                Some("b_type") => match arg(2) {
                    Some("attach") => self.tool = Tool::Attach,
                    Some("erase") => self.tool = Tool::Erase,
                    Some("paint") => self.tool = Tool::Paint,
                    Some("msel") => self.brush_mode = BrushMode::Marquee,
                    Some("asel") => self.brush_mode = BrushMode::Select,
                    _ => {
                        self.status = "b_type: attach|erase|paint|msel|asel".into();
                    }
                },
                Some("b_obj") => match arg(2) {
                    Some("move") => self.world_brush = WorldBrush::Move,
                    Some("msel") => self.world_brush = WorldBrush::Marquee,
                    Some("wrap") => self.world_brush = WorldBrush::Wrap,
                    Some("patt") => self.world_brush = WorldBrush::Pattern,
                    Some("dup") => self.world_brush = WorldBrush::Duplicate,
                    _ => {
                        self.status = "b_obj: move|msel|wrap|patt|dup".into();
                    }
                },
                Some(var @ ("opos_x" | "opos_y" | "opos_z")) => {
                    // `set opos_<axis> <int>`: absolute frame-0
                    // translation component of the selected object.
                    let axis = Self::axis_of(&var["opos_".len()..]).unwrap_or(0);
                    let val: Option<i32> = arg(2).and_then(|s| s.parse().ok());
                    match (val, self.selected_node) {
                        (Some(v), Some(id)) => {
                            self.apply_scene_op("set opos", |g| {
                                let cur = match g.node(id) {
                                    Some(vox_core::scene::Node::Transform { frames, .. }) => {
                                        frames.first().map(|f| f.translation).unwrap_or([0; 3])
                                    }
                                    _ => [0; 3],
                                };
                                let mut t = cur;
                                t[axis] = v;
                                vox_core::world::set_transform_translation(g, id, t)
                            });
                        }
                        _ => self.status = "set opos needs int + selected object".into(),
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
                        "pt_b_grid" => flip(&mut self.pt_grid),
                        "pt_b_gd" | "pt_b_gd_grid" => flip(&mut self.pt_ground),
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
                Some("save") | Some("load") => {
                    let slot: Option<usize> = arg(2)
                        .and_then(|s| s.parse().ok())
                        .filter(|n: &usize| *n < 10)
                        .or(Some(self.cam_slot));
                    match (arg(1), slot) {
                        (Some("save"), Some(n)) => {
                            self.cam_slots[n] = Some(self.camera);
                            self.prefs.cam_slots = self.cam_slots;
                            self.status = format!("cam save slot {n}");
                        }
                        (Some("load"), Some(n)) => match self.cam_slots[n] {
                            Some(cam) => {
                                self.camera = cam;
                                self.cam_slot = n;
                                self.status = format!("cam load slot {n}");
                            }
                            None => self.status = format!("cam load: slot {n} empty"),
                        },
                        _ => self.status = "cam save|load needs slot 0..9".into(),
                    }
                }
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
            "xs_load" => match arg(1) {
                Some(p) => {
                    self.xs_path = p.to_string();
                    self.execute_xs();
                }
                None => self.status = "xs_load needs a shader path".into(),
            },
            "xs" => match arg(1) {
                Some(p) => {
                    self.xs_path = p.to_string();
                    self.execute_xs();
                }
                None => self.status = "xs needs a shader path".into(),
            },
            "denoise" => self.console_denoise(arg(1), arg(2)),
            "o" => self.console_export(arg(1)),
            "lay_name" => {
                let id: Option<i32> = arg(1).and_then(|s| s.parse().ok());
                let name = parts
                    .get(2..)
                    .map(|rest| rest.join(" "))
                    .unwrap_or_default();
                match id {
                    Some(id) if !name.is_empty() => self.apply_scene_op("rename layer", |g| {
                        vox_core::world::ensure_layers(g, 32);
                        vox_core::world::rename_layer(g, id, &name)
                    }),
                    _ => self.status = "lay_name needs id and name".into(),
                }
            }
            "lay_vis" => {
                // `lay_vis <id> <0|1>`: 1 = shown, 0 = hidden.
                let parsed = (
                    arg(1).and_then(|s| s.parse::<i32>().ok()),
                    arg(2).and_then(|s| s.parse::<i32>().ok()),
                );
                match parsed {
                    (Some(id), Some(v)) => {
                        self.apply_scene_op("lay_vis", |g| {
                            vox_core::world::ensure_layers(g, 32);
                            vox_core::world::set_layer_hidden(g, id, v == 0)
                        });
                    }
                    _ => self.status = "lay_vis needs id and 0|1".into(),
                }
            }
            "lay_col" => {
                // `lay_col <id> <r> <g> <b>` (0..255 each).
                let rgb = (|| {
                    Some([
                        arg(2)?.parse::<u8>().ok()?,
                        arg(3)?.parse::<u8>().ok()?,
                        arg(4)?.parse::<u8>().ok()?,
                    ])
                })();
                match (arg(1).and_then(|s| s.parse::<i32>().ok()), rgb) {
                    (Some(id), Some(c)) => {
                        self.apply_scene_op("lay_col", |g| {
                            vox_core::world::ensure_layers(g, 32);
                            vox_core::world::set_layer_color(g, id, c)
                        });
                    }
                    _ => self.status = "lay_col needs id r g b".into(),
                }
            }
            "lay_sort" => {
                self.apply_scene_op("lay_sort", |g| {
                    vox_core::world::ensure_layers(g, 32);
                    vox_core::world::sort_layers_by_name(g);
                    true
                });
            }
            other => {
                self.status = format!("unknown command '{other}' (type help)");
            }
        }
    }
}
