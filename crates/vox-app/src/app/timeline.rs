//! Layers list and animation timeline panels (extracted from
//! scene_panel.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    /// Replace Frame (A-01): overwrite the current animation frame's
    /// model content with the selection model's, in place (same
    /// model id, `_f` entries and frame count unchanged; undoable).
    /// Extracted from the timeline button so it is testable headlessly.
    pub(super) fn replace_current_frame(&mut self) -> bool {
        let anims = vox_core::scene::parse_scene(&self.doc.raw_chunks)
            .map(|g| vox_core::world::animation_models(&g))
            .unwrap_or_default();
        let Some(&(_, cur_mid)) = anims.get(self.anim_frame) else {
            self.status = "replace frame: no current frame".into();
            return false;
        };
        let Some(src) = self.doc.models.get(self.selection_model).cloned() else {
            self.status = "replace frame: no source model".into();
            return false;
        };
        self.apply_replace_model_on(cur_mid as usize, src, "Replace Frame");
        true
    }

    pub(super) fn layers_timeline_panel(
        &mut self,
        ui: &mut egui::Ui,
        graph: &vox_core::scene::SceneGraph,
    ) {
        ui.label(tr_key(&self.dict, "Layers:"));
        for layer in &graph.layers {
            ui.horizontal(|ui| {
                let hidden = layer.is_hidden();
                if ui.button(if hidden { "Show" } else { "Hide" }).clicked() {
                    let lid = layer.id;
                    self.apply_scene_op("toggle layer", |g| {
                        vox_core::world::set_layer_hidden(g, lid, !hidden)
                    });
                }
                let label = format!(
                    "#{} {}{}",
                    layer.id,
                    layer.name().unwrap_or(""),
                    if hidden { " (hidden)" } else { "" }
                );
                let mut rgb = layer.color().unwrap_or([128, 128, 128]);
                if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                    let lid = layer.id;
                    self.apply_scene_op("layer color", |g| {
                        vox_core::world::set_layer_color(g, lid, rgb)
                    });
                }
                if ui
                    .selectable_label(self.selected_layer == layer.id, label)
                    .clicked()
                {
                    self.selected_layer = layer.id;
                    self.multi_sel = vox_core::world::transforms_on_layer(graph, layer.id);
                    self.selected_node = self.multi_sel.first().copied();
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr_key(&self.dict, "Sort Layers")).clicked() {
                self.apply_scene_op("sort layers", |g| {
                    vox_core::world::sort_layers_by_name(g);
                    true
                });
            }
            if ui.button(tr_key(&self.dict, "Ensure 32 Layers")).clicked() {
                self.apply_scene_op("ensure layers", |g| {
                    vox_core::world::ensure_layers(g, 32);
                    true
                });
            }
        });
        ui.horizontal(|ui| {
            if ui
                .button(tr_key(&self.dict, "Assign Sel. to Layer"))
                .clicked()
            {
                if let Some(id) = self.selected_node {
                    let lid = self.selected_layer;
                    self.apply_scene_op("assign layer", |g| {
                        vox_core::world::set_node_layer(g, id, lid)
                    });
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.layer_name_buf)
                    .desired_width(120.0)
                    .hint_text("layer name"),
            );
            if ui.button(tr_key(&self.dict, "Rename Layer")).clicked() {
                let lid = self.selected_layer;
                let name = self.layer_name_buf.clone();
                self.apply_scene_op("rename layer", |g| {
                    vox_core::world::rename_layer(g, lid, &name)
                });
            }
        });
        let anims = vox_core::world::animation_models(graph);
        if !anims.is_empty() {
            ui.label(format!("Animation: {} frame(s)", anims.len()));
            if self.anim_frame >= anims.len() {
                self.anim_frame = 0;
            }
            let mut f = self.anim_frame as f32;
            if ui
                .add(egui::Slider::new(&mut f, 0.0..=((anims.len() - 1) as f32)).text("Frame"))
                .changed()
            {
                self.anim_frame = f as usize;
            }
            ui.horizontal(|ui| {
                if ui.button(tr_key(&self.dict, "Prev")).clicked() {
                    self.anim_frame = self.anim_frame.checked_sub(1).unwrap_or(anims.len() - 1);
                }
                if ui
                    .button(if self.anim_playing { "Pause" } else { "Play" })
                    .clicked()
                {
                    self.anim_playing = !self.anim_playing;
                    self.last_anim = None;
                }
                if ui.button(tr_key(&self.dict, "Next")).clicked() {
                    self.anim_frame = (self.anim_frame + 1) % anims.len();
                }
                ui.label(format!("{}/{}", self.anim_frame + 1, anims.len()));
            });
            ui.horizontal_wrapped(|ui| {
                let shift = ui.ctx().input(|i| i.modifiers.shift);
                for (i, (fr, _mid)) in anims.iter().enumerate() {
                    if ui
                        .selectable_label(
                            self.anim_frame == i || self.frame_multi.contains(&i),
                            format!("F{fr}"),
                        )
                        .clicked()
                    {
                        if shift {
                            if self.frame_multi.contains(&i) {
                                self.frame_multi.retain(|x| *x != i);
                            } else {
                                self.frame_multi.push(i);
                            }
                        } else {
                            self.anim_frame = i;
                            self.frame_multi.clear();
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button(tr_key(&self.dict, "Reverse Frames")).clicked() {
                    self.apply_scene_op("Reverse Frames", vox_core::world::reverse_animation);
                }
                if ui.button(tr_key(&self.dict, "Delete Sel Frames")).clicked() {
                    let mut targets = self.frame_multi.clone();
                    targets.sort_by(|a, b| b.cmp(a));
                    for f in targets {
                        let cur = vox_core::scene::parse_scene(&self.doc.raw_chunks)
                            .map(|g| vox_core::world::animation_models(&g))
                            .unwrap_or_default();
                        if let Some(&(fr, mid)) = cur.get(f) {
                            let _ = vox_core::apply(
                                &mut self.doc,
                                &mut self.journal,
                                &Command::RemoveModel {
                                    index: mid as usize,
                                },
                            );
                            self.apply_scene_op("Delete Frame", |g| {
                                vox_core::world::remove_animation_frame(g, fr, mid)
                            });
                        }
                    }
                    self.frame_multi.clear();
                    self.anim_frame = 0;
                }
            });
            ui.horizontal(|ui| {
                if ui.button(tr_key(&self.dict, "Add Frame")).clicked() {
                    if let Some(&(_, cur_mid)) = anims.get(self.anim_frame) {
                        if let Some(src_model) = self.doc.models.get(cur_mid as usize).cloned() {
                            let size = src_model.size();
                            let voxels: Vec<VoxelEdit> = src_model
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
                            self.apply_scene_op("Add Frame", |g| {
                                vox_core::world::add_animation_frame(g, new_id)
                            });
                            self.anim_frame = anims.len();
                        }
                    }
                }
                if ui.button(tr_key(&self.dict, "Replace Frame")).clicked() {
                    self.replace_current_frame();
                }
                if ui.button(tr_key(&self.dict, "Delete Frame")).clicked() {
                    if let Some(&(fr, mid)) = anims.get(self.anim_frame) {
                        let _ = vox_core::apply(
                            &mut self.doc,
                            &mut self.journal,
                            &Command::RemoveModel {
                                index: mid as usize,
                            },
                        );
                        self.apply_scene_op("Delete Frame", |g| {
                            vox_core::world::remove_animation_frame(g, fr, mid)
                        });
                        if self.anim_frame >= anims.len().saturating_sub(1) && self.anim_frame > 0 {
                            self.anim_frame -= 1;
                        }
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                        if ui.button(tr_key(&self.dict, "Move Frame Left")).clicked() && self.anim_frame > 0 {
                            let (cur_fr, prev_fr) =
                                (anims[self.anim_frame].0, anims[self.anim_frame - 1].0);
                            let mut moved = false;
                            self.apply_scene_op("Move Frame Left", |g| {
                                moved = vox_core::world::swap_frame_indices(g, prev_fr, cur_fr);
                                moved
                            });
                            if moved {
                                self.anim_frame -= 1;
                            }
                        }
                        if ui.button(tr_key(&self.dict, "Move Frame Right")).clicked()
                            && self.anim_frame + 1 < anims.len()
                        {
                            let (cur_fr, next_fr) =
                                (anims[self.anim_frame].0, anims[self.anim_frame + 1].0);
                            let mut moved = false;
                            self.apply_scene_op("Move Frame Right", |g| {
                                moved = vox_core::world::swap_frame_indices(g, cur_fr, next_fr);
                                moved
                            });
                            if moved {
                                self.anim_frame += 1;
                            }
                        }
                        let loop_on = graph.nodes.iter().any(|n| {
                            matches!(n, vox_core::scene::Node::Shape { attrs, .. } if vox_core::scene::dict_get(attrs, "_loop") == Some("1"))
                        });
                        if ui.button(if loop_on { "Loop: On" } else { "Loop: Off" }).clicked() {
                            let target = !loop_on;
                            self.apply_scene_op("Loop toggle", |g| {
                                vox_core::world::set_animation_loop(g, target)
                            });
                        }
                    });
            ui.horizontal_wrapped(|ui| {
                let mut use_range = self.anim_range.is_some();
                if ui
                    .checkbox(&mut use_range, tr_key(&self.dict, "Range"))
                    .changed()
                {
                    self.anim_range = if use_range {
                        Some((0, anims.len() - 1))
                    } else {
                        None
                    };
                }
                if let Some((lo, hi)) = self.anim_range {
                    let mut lo_v = lo as i32;
                    let mut hi_v = hi as i32;
                    let maxf = (anims.len() - 1) as i32;
                    if ui
                        .add(
                            egui::DragValue::new(&mut lo_v)
                                .range(0..=maxf)
                                .prefix("from"),
                        )
                        .changed()
                    {
                        self.anim_range =
                            Some((lo_v.max(0) as usize, hi.max(lo_v.max(0) as usize)));
                    }
                    if ui
                        .add(egui::DragValue::new(&mut hi_v).range(0..=maxf).prefix("to"))
                        .changed()
                    {
                        self.anim_range =
                            Some((lo.min(hi_v.max(0) as usize), hi_v.max(0) as usize));
                    }
                }
                ui.add(egui::Slider::new(&mut self.anim_speed, 0.25..=4.0).text("Speed"));
                let interval = 0.12 / self.anim_speed.max(0.05);
                let lo = self.anim_range.map(|r| r.0).unwrap_or(0);
                let local_t = (self.anim_frame.saturating_sub(lo)) as f32 * interval;
                let global_t = self.anim_frame as f32 * interval;
                ui.label(format!("t local {local_t:.2}s / global {global_t:.2}s"));
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr_key(&self.dict, "Pack Animation")).clicked() {
                let n = self.doc.models.len() as i32;
                let t = self.selected_translation();
                self.apply_scene_op("Pack Animation", |g| {
                    *g = vox_core::world::pack_animation(n, t);
                    true
                });
            }
            if ui.button(tr_key(&self.dict, "Unpack Animation")).clicked() {
                self.apply_scene_op("Unpack Animation", |g| {
                    let u = vox_core::world::unpack_animation(g);
                    *g = u;
                    true
                });
            }
        });
    }
}
