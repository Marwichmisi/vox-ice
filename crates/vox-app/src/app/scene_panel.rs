//! Side panel scene section: node outline, world ops, layers, animation.

use super::*;

impl VoxIceApp {
    pub(super) fn side_panel_scene(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr_key(&self.dict, "Scene"));
        match vox_core::scene::parse_scene(&self.doc.raw_chunks) {
            Ok(graph) => {
                if let Some(gid) = self.entered_group {
                    ui.horizontal(|ui| {
                        ui.label(format!("Level: group {gid}"));
                        if ui.button(tr_key(&self.dict, "Leave")).clicked() {
                            self.olevel_leave();
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if ui.button(tr_key(&self.dict, "Expand All")).clicked() {
                        self.collapsed_groups.clear();
                    }
                    if ui.button(tr_key(&self.dict, "Collapse All")).clicked() {
                        self.collapsed_groups = graph
                            .nodes
                            .iter()
                            .filter_map(|n| match n {
                                vox_core::scene::Node::Group { id, .. } => Some(*id),
                                _ => None,
                            })
                            .collect();
                    }
                });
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
                            if let Some(gid) = self.entered_group.filter(|g| {
                                matches!(graph.node(*g), Some(vox_core::scene::Node::Group { .. }))
                            }) {
                                for c in graph.children_of(gid) {
                                    walk(
                                        &graph,
                                        c,
                                        0,
                                        &self.collapsed_groups,
                                        &mut visited,
                                        &mut flat,
                                    );
                                }
                            } else {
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
                                let row_resp = ui.selectable_label(
                                    self.selected_node == Some(n.id()) || in_multi,
                                    format!("[{kind}] {label}{name}"),
                                );
                                if row_resp.double_clicked()
                                    && matches!(n, vox_core::scene::Node::Group { .. })
                                {
                                    self.entered_group = Some(n.id());
                                    self.collapsed_groups.remove(&n.id());
                                    self.status =
                                        format!("entered group {} (Shift+Tab to leave)", n.id());
                                }
                                if row_resp.clicked() {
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
                self.selection_ops_panel(ui, &graph);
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
                        ui.label(tr_key(&self.dict, "Pos:"));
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
                            // Per-axis reset (reference `set opos_x 0`).
                            if ui.small_button("0").clicked() {
                                self.pos_buf[axis] = 0;
                                let t = self.pos_buf;
                                self.apply_scene_op("Set position", |g| {
                                    vox_core::world::set_transform_translation(g, id, t)
                                });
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
                        ui.label(tr_key(&self.dict, "Name:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.node_name_buf)
                                .desired_width(110.0)
                                .hint_text("node name"),
                        );
                        if ui.button(tr_key(&self.dict, "Rename")).clicked() {
                            let name = self.node_name_buf.clone();
                            self.apply_scene_op("rename node", |g| {
                                vox_core::world::rename_node(g, id, &name)
                            });
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr_key(&self.dict, "Boolean (A x B):"));
                    for (label, op) in [
                        ("Union", vox_core::world::BoolOp::Union),
                        ("Intersect", vox_core::world::BoolOp::Intersect),
                        ("Subtract", vox_core::world::BoolOp::Subtract),
                        ("Replace", vox_core::world::BoolOp::Replace),
                    ] {
                        if ui.button(label).clicked() {
                            self.world_boolean(op);
                        }
                    }
                });
                self.layers_timeline_panel(ui, &graph);
            }
            Err(e) => {
                ui.label(format!("scene unavailable: {e}"));
            }
        }
        ui.separator();
    }
}
