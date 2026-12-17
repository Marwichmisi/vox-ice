//! Console world/animation command families (`o*`, `a*`,
//! `mtl_*`, `cmd`) delegating to the same helpers as the panel
//! buttons and hotkeys. Extracted per-command-group from the
//! round-2 parity audit (G-01).

use super::*;

impl VoxIceApp {
    pub(super) fn exec_world_cmd(&mut self, cmd: &str, parts: &[&str]) -> bool {
        let arg = |i: usize| parts.get(i).copied();
        match cmd {
            "ocopy" => self.world_copy_object(arg(1) != Some("ref")),
            "opaste" => self.world_paste_object(),
            "ocut" => self.world_cut_object(),
            "ohide" => {
                let Some(id) = self.selected_node else {
                    self.status = "ohide: no object selected".into();
                    return true;
                };
                let explicit = match arg(1) {
                    Some("0") => Some(false),
                    Some("1") => Some(true),
                    _ => None,
                };
                self.apply_scene_op("ohide", |g| {
                    let cur = g.node(id).map(|n| n.is_hidden()).unwrap_or(false);
                    vox_core::world::set_node_hidden(g, id, explicit.unwrap_or(!cur));
                    true
                });
            }
            "ogroup" => self.world_group_selected(),
            "oungroup" => self.world_ungroup_selected(),
            "olevel" => match arg(1) {
                Some("-2") => self.olevel_enter(),
                Some("-1") => self.olevel_leave(),
                _ => self.status = "olevel: -2 enter | -1 leave".into(),
            },
            "osel_all" => self.osel_all(arg(1).and_then(|s| s.parse().ok()).unwrap_or(0)),
            "osel_none" => self.osel_none(),
            "osel_inv" => self.osel_inv(arg(1).and_then(|s| s.parse().ok()).unwrap_or(0)),
            "omove" => {
                let parsed = (|| {
                    let axis = Self::axis_of(arg(1)?)?;
                    let delta: i32 = arg(2)?.parse().ok()?;
                    Some((axis, delta))
                })();
                match (parsed, self.selected_node) {
                    (Some((axis, delta)), Some(id)) => {
                        let mut d = [0i32; 3];
                        d[axis] = delta;
                        self.apply_scene_op("omove", |g| vox_core::world::move_transform(g, id, d));
                    }
                    _ => self.status = "omove needs axis delta (e.g. omove x 2)".into(),
                }
            }
            "orot" => {
                let parsed = (|| {
                    let axis = Self::axis_of(arg(1)?)?;
                    let dir: i32 = match arg(2) {
                        Some("+1") | Some("1") => 1,
                        Some("-1") => -1,
                        _ => return None,
                    };
                    Some((axis, dir))
                })();
                match (parsed, self.selected_node) {
                    (Some((axis, dir)), Some(id)) => {
                        self.apply_scene_op("orot", |g| {
                            vox_core::world::rotate_transform(g, id, axis, dir)
                        });
                    }
                    _ => self.status = "orot needs axis +1|-1".into(),
                }
            }
            "ooper" => match arg(1) {
                Some("union") => self.world_boolean(vox_core::world::BoolOp::Union),
                Some("intersect") => self.world_boolean(vox_core::world::BoolOp::Intersect),
                Some("subtract") => self.world_boolean(vox_core::world::BoolOp::Subtract),
                Some("replace") => self.world_boolean(vox_core::world::BoolOp::Replace),
                _ => self.status = "ooper: union|intersect|subtract|replace".into(),
            },
            "opack" => {
                let n = self.doc.models.len() as i32;
                let t = self.selected_translation();
                self.apply_scene_op("opack", |g| {
                    *g = vox_core::world::pack_animation(n, t);
                    true
                });
            }
            "ounpack" => {
                self.apply_scene_op("ounpack", |g| {
                    *g = vox_core::world::unpack_animation(g);
                    true
                });
            }
            "oref2obj" => self.world_ref2obj(arg(1).and_then(|s| s.parse().ok()).unwrap_or(0)),
            "onew" => self.new_object(),
            "odel" => self.world_delete_selected(),
            "oname" => {
                let name = parts.get(1..).map(|r| r.join(" ")).unwrap_or_default();
                match (self.selected_node, name.is_empty()) {
                    (Some(id), false) => {
                        self.apply_scene_op("oname", |g| {
                            vox_core::world::rename_node(g, id, &name)
                        });
                    }
                    _ => self.status = "oname needs a name (object selected)".into(),
                }
            }
            "oexpand" => match arg(1) {
                Some("all") | Some("-1") => {
                    self.expand_all_groups();
                    self.status = "oexpand: all expanded".into();
                }
                Some("none") | Some("-2") => {
                    self.collapse_all_groups();
                    self.status = "oexpand: all collapsed".into();
                }
                _ => self.status = "oexpand: all|none".into(),
            },
            "oalign" => {
                // `oalign <axis> <min|center|max>` on the selected object.
                let parsed = (|| {
                    let axis = Self::axis_of(arg(1)?)?;
                    let kind = match arg(2)? {
                        "min" => vox_core::world::AlignKind::Min,
                        "center" | "ctr" => vox_core::world::AlignKind::Center,
                        "max" => vox_core::world::AlignKind::Max,
                        _ => return None,
                    };
                    Some((axis, kind))
                })();
                match (parsed, self.selected_node) {
                    (Some((axis, kind)), Some(id)) => {
                        let g =
                            vox_core::scene::parse_scene(&self.doc.raw_chunks).unwrap_or_default();
                        let msize = self.selected_model_size(&g, id);
                        self.apply_scene_op("oalign", |gr| {
                            vox_core::world::align_transform_axis(gr, id, axis, kind, msize)
                        });
                    }
                    _ => {
                        self.status = "oalign needs axis + min|center|max (object selected)".into()
                    }
                }
            }
            "oflip" => match (arg(1).and_then(Self::axis_of), self.selected_node) {
                (Some(axis), Some(id)) => {
                    self.apply_scene_op("oflip", |g| vox_core::world::flip_transform(g, id, axis));
                }
                _ => self.status = "oflip needs axis (object selected)".into(),
            },
            "osel_layer" => match arg(1).and_then(|s| s.parse::<i32>().ok()) {
                Some(layer) => {
                    let g = vox_core::scene::parse_scene(&self.doc.raw_chunks).unwrap_or_default();
                    let ids = vox_core::world::transforms_on_layer(&g, layer);
                    self.multi_sel = ids.clone();
                    if let Some(&first) = ids.first() {
                        self.selected_node = Some(first);
                    }
                    self.status = format!("osel_layer {layer}: {} object(s)", ids.len());
                }
                None => self.status = "osel_layer needs a layer id".into(),
            },
            "s_patt" => match arg(1).and_then(|s| s.parse::<usize>().ok()) {
                Some(mid) if mid < self.doc.models.len() => {
                    // `s_patt <model>`: reference that model (no copy)
                    // as the active pattern (side panel button logic).
                    self.pattern_model = mid;
                    self.status = format!("pattern references model {mid}");
                }
                _ => self.status = "s_patt needs a model index".into(),
            },
            "onewpatt" => {
                // Place the active pattern model as a new object.
                let mid = self.pattern_model as i32;
                let layer = self.selected_layer;
                self.apply_scene_op("onewpatt", move |g| {
                    vox_core::world::add_object(g, mid, layer, [0, 0, 0]) >= 0
                });
            }
            "ounion" => self.world_boolean(vox_core::world::BoolOp::Union),
            "ointer" => self.world_boolean(vox_core::world::BoolOp::Intersect),
            "osubtract" | "osub" => self.world_boolean(vox_core::world::BoolOp::Subtract),
            "oreplace" | "orep" => self.world_boolean(vox_core::world::BoolOp::Replace),
            "aadd" => self.console_add_frame(),
            "adel" => self.console_delete_frame(),
            "arev" => {
                self.apply_scene_op("arev", vox_core::world::reverse_animation);
            }
            "asel" => {
                let anims = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                    .map(|g| vox_core::world::animation_models(&g))
                    .unwrap_or_default();
                match arg(1).and_then(|s| s.parse::<usize>().ok()) {
                    Some(i) if i < anims.len() => {
                        self.anim_frame = i;
                        self.status = format!("asel {i}");
                    }
                    _ => self.status = "asel needs a frame index".into(),
                }
            }
            "astep" => self.console_astep(arg(1), arg(2)),
            "mtl_copy" | "m_copy" => self.material_copy(),
            "mtl_paste" | "m_paste" => self.material_paste(),
            "mtl_reset" => self.material_reset(),
            "cmd" => match arg(1) {
                Some("undo") => {
                    if self.journal.undo(&mut self.doc) {
                        self.status = "undo".into();
                    }
                }
                Some("redo") => {
                    if self.journal.redo(&mut self.doc) {
                        self.status = "redo".into();
                    }
                }
                _ => self.status = "cmd: undo|redo".into(),
            },
            _ => return false,
        }
        true
    }

    /// `aadd`: clone the current frame's model as a new last frame.
    fn console_add_frame(&mut self) {
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let anims = vox_core::world::animation_models(&g);
        let Some(&(_, cur_mid)) = anims.get(self.anim_frame) else {
            self.status = "aadd: no animation frames".into();
            return;
        };
        let Some(src) = self.doc.models.get(cur_mid as usize).cloned() else {
            return;
        };
        let size = src.size();
        let voxels: Vec<VoxelEdit> = src
            .voxels()
            .map(|v| VoxelEdit {
                x: v.x,
                y: v.y,
                z: v.z,
                index: v.index,
            })
            .collect();
        if vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::AddModel { size },
        )
        .is_err()
        {
            self.status = "aadd refused".into();
            return;
        }
        let new_id = (self.doc.models.len() - 1) as i32;
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::ReplaceModel {
                model: new_id as usize,
                size,
                voxels,
            },
        );
        self.apply_scene_op("aadd", |gr| {
            vox_core::world::add_animation_frame(gr, new_id)
        });
        self.anim_frame = anims.len();
    }

    /// `adel`: remove the current frame's model and entry.
    fn console_delete_frame(&mut self) {
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let anims = vox_core::world::animation_models(&g);
        let Some(&(fr, mid)) = anims.get(self.anim_frame) else {
            self.status = "adel: no animation frames".into();
            return;
        };
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::RemoveModel {
                index: mid as usize,
            },
        );
        self.apply_scene_op("adel", |gr| {
            vox_core::world::remove_animation_frame(gr, fr, mid)
        });
        if self.anim_frame >= anims.len().saturating_sub(1) && self.anim_frame > 0 {
            self.anim_frame -= 1;
        }
    }

    /// `astep time|key +1|-1`: step playback position or frame key.
    fn console_astep(&mut self, kind: Option<&str>, dir_s: Option<&str>) {
        let dir: i32 = match dir_s {
            Some("+1") | Some("1") => 1,
            Some("-1") => -1,
            _ => {
                self.status = "astep needs time|key and +1|-1".into();
                return;
            }
        };
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let anims = vox_core::world::animation_models(&g);
        if anims.is_empty() {
            self.status = "astep: no animation frames".into();
            return;
        }
        if kind == Some("key") {
            let cur_f = anims[self.anim_frame.min(anims.len() - 1)].0;
            let mut frames: Vec<i32> = anims.iter().map(|(f, _)| *f).collect();
            frames.sort_unstable();
            frames.dedup();
            let pos = frames.iter().position(|f| *f >= cur_f).unwrap_or(0);
            let idx = if dir > 0 {
                (pos + 1).min(frames.len() - 1)
            } else {
                pos.saturating_sub(1)
            };
            let target = frames[idx];
            if let Some(p) = anims.iter().position(|(f, _)| *f == target) {
                self.anim_frame = p;
            }
        } else {
            let n = anims.len() as i32;
            self.anim_frame = (self.anim_frame as i32 + dir).rem_euclid(n) as usize;
        }
        self.status = format!("astep: frame {}", self.anim_frame + 1);
    }
}
