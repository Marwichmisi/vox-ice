//! Side panel scene section: node outline, world ops, layers, animation.

use super::*;

impl VoxIceApp {
    pub(super) fn side_panel_scene(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.tr("Scene"));
        match vox_core::scene::parse_scene(&self.doc.raw_chunks) {
            Ok(graph) => {
                egui::ScrollArea::vertical()
                    .max_height(150.0)
                    .show(ui, |ui| {
                        // Hierarchical outline: roots first, depth-indented,
                        // collapsed groups hide their subtree.
                        let mut flat: Vec<(&vox_core::scene::Node, usize)> = Vec::new();
                        {
                            use std::collections::HashSet;
                            fn walk<'a>(
                                graph: &'a vox_core::scene::SceneGraph,
                                id: i32,
                                depth: usize,
                                collapsed: &HashSet<i32>,
                                visited: &mut HashSet<i32>,
                                out: &mut Vec<(&'a vox_core::scene::Node, usize)>,
                            ) {
                                if !visited.insert(id) {
                                    return;
                                }
                                let Some(node) = graph.node(id) else { return };
                                out.push((node, depth));
                                if !collapsed.contains(&id) {
                                    for c in graph.children_of(id) {
                                        walk(graph, c, depth + 1, collapsed, visited, out);
                                    }
                                }
                            }
                            let mut visited: HashSet<i32> = HashSet::new();
                            let roots: Vec<i32> = graph
                                .nodes
                                .iter()
                                .filter(|n| graph.root_id() == Some(n.id()))
                                .map(|n| n.id())
                                .collect();
                            for r in &roots {
                                walk(
                                    &graph,
                                    *r,
                                    0,
                                    &self.collapsed_groups,
                                    &mut visited,
                                    &mut flat,
                                );
                            }
                            for n in &graph.nodes {
                                walk(
                                    &graph,
                                    n.id(),
                                    0,
                                    &self.collapsed_groups,
                                    &mut visited,
                                    &mut flat,
                                );
                            }
                        }
                        for (n, depth) in flat {
                            let (kind, label) = match n {
                                vox_core::scene::Node::Transform { id, .. } => {
                                    ("T", format!("transform {id}"))
                                }
                                vox_core::scene::Node::Group { id, .. } => {
                                    ("G", format!("group {id}"))
                                }
                                vox_core::scene::Node::Shape { id, models, .. } => (
                                    "S",
                                    format!(
                                        "shape {id} (model {})",
                                        models.first().map(|m| m.0).unwrap_or(-1)
                                    ),
                                ),
                            };
                            let name = n.name().map(|s| format!(" {s}")).unwrap_or_default();
                            let shift = ui.ctx().input(|i| i.modifiers.shift);
                            let in_multi = self.multi_sel.contains(&n.id());
                            ui.horizontal(|ui| {
                                ui.label("  ".repeat(depth));
                                if matches!(n, vox_core::scene::Node::Group { .. }) {
                                    let is_collapsed = self.collapsed_groups.contains(&n.id());
                                    if ui.button(if is_collapsed { ">" } else { "v" }).clicked() {
                                        if is_collapsed {
                                            self.collapsed_groups.remove(&n.id());
                                        } else {
                                            self.collapsed_groups.insert(n.id());
                                        }
                                    }
                                }
                                if ui
                                    .selectable_label(
                                        self.selected_node == Some(n.id()) || in_multi,
                                        format!("[{kind}] {label}{name}"),
                                    )
                                    .clicked()
                                {
                                    if shift {
                                        if in_multi {
                                            self.multi_sel.retain(|x| *x != n.id());
                                        } else {
                                            self.multi_sel.push(n.id());
                                        }
                                    } else {
                                        self.selected_node = Some(n.id());
                                        self.multi_sel.clear();
                                    }
                                }
                            });
                        }
                    });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("New Object").clicked() {
                        self.new_object();
                    }
                    if ui.button("Delete").clicked() {
                        if let Some(id) = self.selected_node {
                            let child = match graph.node(id) {
                                Some(vox_core::scene::Node::Transform { child_id, .. }) => {
                                    Some(*child_id)
                                }
                                _ => None,
                            };
                            self.apply_scene_op("Delete node", |g| {
                                let mut ids = vec![id];
                                if let Some(c) = child {
                                    ids.push(c);
                                }
                                vox_core::world::delete_nodes(g, &ids);
                                true
                            });
                            self.selected_node = None;
                        }
                    }
                    if ui.button("Move +X").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Move +X", |g| {
                                vox_core::world::move_transform(g, id, [1, 0, 0])
                            });
                        }
                    }
                    if ui.button("Move +Z").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Move +Z", |g| {
                                vox_core::world::move_transform(g, id, [0, 0, 1])
                            });
                        }
                    }
                    if ui.button("Rotate Z").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Rotate Z", |g| {
                                vox_core::world::rotate_transform(g, id, 2, 1)
                            });
                        }
                    }
                    if ui.button("Rotate X").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Rotate X", |g| {
                                vox_core::world::rotate_transform(g, id, 0, 1)
                            });
                        }
                    }
                    if ui.button("Rotate Y").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Rotate Y", |g| {
                                vox_core::world::rotate_transform(g, id, 1, 1)
                            });
                        }
                    }
                    if ui.button("Reset Rotation").clicked() {
                        if let Some(id) = self.selected_node {
                            let t = match graph.node(id) {
                                Some(vox_core::scene::Node::Transform { frames, .. }) => {
                                    frames.first().map(|f| f.translation).unwrap_or([0; 3])
                                }
                                _ => [0; 3],
                            };
                            self.apply_scene_op("Reset Rotation", |g| {
                                vox_core::world::set_transform_frame0(
                                    g,
                                    id,
                                    [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
                                    t,
                                )
                            });
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Duplicate").clicked() {
                        if let Some(tid) = self.selected_node {
                            // Source model id from the shape this transform points to.
                            let src_mid = graph.node(tid).and_then(|n| {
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
                            if let Some(mid) = src_mid {
                                if let Some(src_model) = self.doc.models.get(mid as usize).cloned()
                                {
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
                                    let mut new_tid: Option<i32> = None;
                                    self.apply_scene_op("Duplicate", |g| {
                                        new_tid = vox_core::world::duplicate_object(
                                            g,
                                            tid,
                                            new_id,
                                            [4, 0, 0],
                                        );
                                        new_tid.is_some()
                                    });
                                    if let Some(nt) = new_tid {
                                        self.selected_node = Some(nt);
                                    }
                                }
                            }
                        }
                    }
                    if ui.button("Hide/Show").clicked() {
                        if let Some(id) = self.selected_node {
                            let cur = graph.node(id).map(|n| n.is_hidden()).unwrap_or(false);
                            self.apply_scene_op("hide toggle", |g| {
                                vox_core::world::set_node_hidden(g, id, !cur);
                                true
                            });
                        }
                    }
                    if ui.button("Ground").clicked() {
                        if let Some(id) = self.selected_node {
                            let msize = self.selected_model_size(&graph, id);
                            self.apply_scene_op("align ground", |g| {
                                vox_core::world::align_transform(
                                    g,
                                    id,
                                    vox_core::world::AlignMode::Ground,
                                    msize,
                                )
                            });
                        }
                    }
                    if ui.button("Wrap Object").clicked() {
                        if let Some(tid) = self.selected_node {
                            let msize = self.selected_model_size(&graph, tid);
                            let src_mid = graph.node(tid).and_then(|n| {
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
                            if let Some(mid) = src_mid {
                                for dy in -1i32..=1 {
                                    for dx in -1i32..=1 {
                                        if dx == 0 && dy == 0 {
                                            continue;
                                        }
                                        let delta = [dx * msize[0] as i32, dy * msize[1] as i32, 0];
                                        self.apply_scene_op("Wrap Object", |g| {
                                            vox_core::world::duplicate_object(g, tid, mid, delta)
                                                .is_some()
                                        });
                                    }
                                }
                            }
                        }
                    }
                    if ui.button("Center XZ").clicked() {
                        if let Some(id) = self.selected_node {
                            let msize = self.selected_model_size(&graph, id);
                            self.apply_scene_op("align center", |g| {
                                vox_core::world::align_transform(
                                    g,
                                    id,
                                    vox_core::world::AlignMode::CenterXZ,
                                    msize,
                                )
                            });
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Align axis:");
                    if let Some(id) = self.selected_node {
                        let msize = self.selected_model_size(&graph, id);
                        for (axis, an) in [(0, "X"), (1, "Y"), (2, "Z")] {
                            for (kind, kn) in [
                                (vox_core::world::AlignKind::Min, "Min"),
                                (vox_core::world::AlignKind::Center, "Ctr"),
                                (vox_core::world::AlignKind::Max, "Max"),
                            ] {
                                if ui.button(format!("{an}{kn}")).clicked() {
                                    self.apply_scene_op("align axis", |g| {
                                        vox_core::world::align_transform_axis(
                                            g, id, axis, kind, msize,
                                        )
                                    });
                                }
                            }
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Ref Duplicate").clicked() {
                        if let Some(tid) = self.selected_node {
                            let src_mid = self.selected_model_size(&graph, tid);
                            let _ = src_mid;
                            let mid_id = graph.node(tid).and_then(|n| {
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
                            if let Some(mid) = mid_id {
                                let mut new_tid: Option<i32> = None;
                                self.apply_scene_op("Ref Duplicate", |g| {
                                    new_tid =
                                        vox_core::world::duplicate_object(g, tid, mid, [4, 0, 0]);
                                    new_tid.is_some()
                                });
                                if let Some(nt) = new_tid {
                                    self.selected_node = Some(nt);
                                }
                            }
                        }
                    }
                    if ui.button("Group").clicked() {
                        let ids: Vec<i32> = if self.multi_sel.is_empty() {
                            self.selected_node.into_iter().collect()
                        } else {
                            self.multi_sel.clone()
                        };
                        if !ids.is_empty() {
                            let mut gid_new: Option<i32> = None;
                            self.apply_scene_op("Group", |g| {
                                let gid = vox_core::world::group_nodes(g, &ids, "group");
                                gid_new = Some(gid);
                                true
                            });
                            if let Some(gid) = gid_new {
                                self.selected_node = Some(gid);
                            }
                            self.multi_sel.clear();
                        }
                    }
                    if ui.button("Ungroup").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Ungroup", |g| vox_core::world::ungroup(g, id));
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Flip Object").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Flip Object", |g| {
                                vox_core::world::flip_transform(g, id, 0)
                            });
                        }
                    }
                    if ui.button("Flip Y").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Flip Y", |g| {
                                vox_core::world::flip_transform(g, id, 1)
                            });
                        }
                    }
                    if ui.button("Flip Z").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Flip Z", |g| {
                                vox_core::world::flip_transform(g, id, 2)
                            });
                        }
                    }
                    if ui.button("Copy Transform").clicked() {
                        if let Some(id) = self.selected_node {
                            if let Some(vox_core::scene::Node::Transform { frames, .. }) =
                                graph.node(id)
                            {
                                if let Some(f) = frames.first() {
                                    self.copied_transform = Some((f.rotation, f.translation));
                                    self.status = "transform copied".into();
                                }
                            }
                        }
                    }
                    if ui.button("Paste Transform").clicked() {
                        if let (Some(id), Some((rot, tr))) =
                            (self.selected_node, self.copied_transform)
                        {
                            self.apply_scene_op("Paste Transform", |g| {
                                vox_core::world::set_transform_frame0(g, id, rot, tr)
                            });
                        }
                    }
                    if ui.button("Bring First").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Bring First", |g| {
                                vox_core::world::reorder_object(g, id, true)
                            });
                        }
                    }
                    if ui.button("Bring Last").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Bring Last", |g| {
                                vox_core::world::reorder_object(g, id, false)
                            });
                        }
                    }
                    if ui.button("Bring Forward").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Bring Forward", |g| {
                                vox_core::world::step_object(g, id, true)
                            });
                        }
                    }
                    if ui.button("Bring Backward").clicked() {
                        if let Some(id) = self.selected_node {
                            self.apply_scene_op("Bring Backward", |g| {
                                vox_core::world::step_object(g, id, false)
                            });
                        }
                    }
                });
                // Numeric position of the selected transform.
                if let Some(id) = self.selected_node {
                    if self.synced_node != Some(id) {
                        if let Some(vox_core::scene::Node::Transform { frames, .. }) =
                            graph.node(id)
                        {
                            if let Some(f) = frames.first() {
                                self.pos_buf = f.translation;
                            }
                            self.node_name_buf = graph
                                .node(id)
                                .and_then(|n| n.name())
                                .unwrap_or("")
                                .to_string();
                        }
                        self.synced_node = Some(id);
                    }
                    ui.horizontal(|ui| {
                        ui.label("Pos:");
                        let mut changed = false;
                        for (axis, name) in [(0, "X"), (1, "Y"), (2, "Z")] {
                            let resp = ui.add(
                                egui::DragValue::new(&mut self.pos_buf[axis])
                                    .prefix(name)
                                    .range(-5000..=5000),
                            );
                            if resp.drag_stopped() {
                                changed = true;
                            }
                        }
                        if changed {
                            let t = self.pos_buf;
                            self.apply_scene_op("Set position", |g| {
                                vox_core::world::set_transform_translation(g, id, t)
                            });
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.node_name_buf)
                                .desired_width(110.0)
                                .hint_text("node name"),
                        );
                        if ui.button("Rename").clicked() {
                            let name = self.node_name_buf.clone();
                            self.apply_scene_op("rename node", |g| {
                                vox_core::world::rename_node(g, id, &name)
                            });
                        }
                    });
                }
                ui.label("Layers:");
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
                        if ui
                            .selectable_label(self.selected_layer == layer.id, label)
                            .clicked()
                        {
                            self.selected_layer = layer.id;
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if ui.button("Assign Sel. to Layer").clicked() {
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
                    if ui.button("Rename Layer").clicked() {
                        let lid = self.selected_layer;
                        let name = self.layer_name_buf.clone();
                        self.apply_scene_op("rename layer", |g| {
                            vox_core::world::rename_layer(g, lid, &name)
                        });
                    }
                });
                let anims = vox_core::world::animation_models(&graph);
                if !anims.is_empty() {
                    ui.label(format!("Animation: {} frame(s)", anims.len()));
                    if self.anim_frame >= anims.len() {
                        self.anim_frame = 0;
                    }
                    let mut f = self.anim_frame as f32;
                    if ui
                        .add(
                            egui::Slider::new(&mut f, 0.0..=((anims.len() - 1) as f32))
                                .text("Frame"),
                        )
                        .changed()
                    {
                        self.anim_frame = f as usize;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Prev").clicked() {
                            self.anim_frame =
                                self.anim_frame.checked_sub(1).unwrap_or(anims.len() - 1);
                        }
                        if ui
                            .button(if self.anim_playing { "Pause" } else { "Play" })
                            .clicked()
                        {
                            self.anim_playing = !self.anim_playing;
                            self.last_anim = None;
                        }
                        if ui.button("Next").clicked() {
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
                        if ui.button("Reverse Frames").clicked() {
                            self.apply_scene_op(
                                "Reverse Frames",
                                vox_core::world::reverse_animation,
                            );
                        }
                        if ui.button("Delete Sel Frames").clicked() {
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
                        if ui.button("Add Frame").clicked() {
                            if let Some(&(_, cur_mid)) = anims.get(self.anim_frame) {
                                if let Some(src_model) =
                                    self.doc.models.get(cur_mid as usize).cloned()
                                {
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
                        if ui.button("Delete Frame").clicked() {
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
                                if self.anim_frame >= anims.len().saturating_sub(1)
                                    && self.anim_frame > 0
                                {
                                    self.anim_frame -= 1;
                                }
                            }
                        }
                    });
                }
            }
            Err(e) => {
                ui.label(format!("scene unavailable: {e}"));
            }
        }
        ui.separator();
    }
}
