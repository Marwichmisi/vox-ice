//! Side panel scene section: node outline, world ops, layers, animation.

use super::*;

impl VoxIceApp {
    /// Delete the selected node (and its shape child), if any.
    pub(super) fn world_delete_selected(&mut self) {
        let Some(id) = self.selected_node else { return };
        let Ok(graph) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let child = match graph.node(id) {
            Some(vox_core::scene::Node::Transform { child_id, .. }) => Some(*child_id),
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
        self.multi_sel.retain(|x| *x != id);
    }

    /// Group the current selection into a new group (`ogroup`).
    pub(super) fn world_group_selected(&mut self) {
        let ids: Vec<i32> = if self.multi_sel.is_empty() {
            self.selected_node.into_iter().collect()
        } else {
            self.multi_sel.clone()
        };
        if ids.is_empty() {
            return;
        }
        let mut gid_new: Option<i32> = None;
        self.apply_scene_op("Group", |g| {
            gid_new = Some(vox_core::world::group_nodes(g, &ids, "group"));
            true
        });
        if let Some(gid) = gid_new {
            self.selected_node = Some(gid);
        }
        self.multi_sel.clear();
    }

    /// Ungroup the selected group (`oungroup`).
    pub(super) fn world_ungroup_selected(&mut self) {
        if let Some(id) = self.selected_node {
            self.apply_scene_op("Ungroup", |g| vox_core::world::ungroup(g, id));
        }
    }

    /// Toggle hidden on the selected node (`ohide`, Ctrl+H).
    pub(super) fn world_hide_toggle(&mut self) {
        let Some(id) = self.selected_node else { return };
        let Ok(graph) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let cur = graph.node(id).map(|n| n.is_hidden()).unwrap_or(false);
        self.apply_scene_op("hide toggle", |g| {
            vox_core::world::set_node_hidden(g, id, !cur);
            true
        });
    }

    /// Drop the selected object on the ground plane (`omove g`, key G).
    pub(super) fn world_ground_selected(&mut self) {
        let Some(id) = self.selected_node else { return };
        let Ok(graph) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let msize = self.selected_model_size(&graph, id);
        self.apply_scene_op("align ground", |g| {
            vox_core::world::align_transform(g, id, vox_core::world::AlignMode::Ground, msize)
        });
    }

    /// Copy the selected leaf object (`ocopy` deep / `ocopy ref`).
    pub(super) fn world_copy_object(&mut self, deep: bool) {
        let Some(id) = self.selected_node else {
            self.status = "copy object: select an object first".into();
            return;
        };
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let Some(vox_core::scene::Node::Transform { child_id, .. }) = g.node(id).cloned() else {
            self.status = "copy object: selection is not an object".into();
            return;
        };
        let Some(shape) = g.node(child_id).cloned() else {
            return;
        };
        let vox_core::scene::Node::Shape { models, .. } = &shape else {
            self.status = "copy object: selection is not an object".into();
            return;
        };
        let Some(&(src_model_id, _)) = models.first() else {
            return;
        };
        let Some(model) = self.doc.models.get(src_model_id as usize).cloned() else {
            return;
        };
        let parent_group = g.nodes.iter().find_map(|n| {
            if let vox_core::scene::Node::Group {
                id: gid, children, ..
            } = n
            {
                children.contains(&id).then_some(*gid)
            } else {
                None
            }
        });
        self.obj_clipboard = Some(ObjClipboard {
            transform: g.node(id).unwrap().clone(),
            shape,
            model,
            src_model_id,
            parent_group,
            deep,
        });
        self.status = if deep {
            "object copied".into()
        } else {
            "object reference copied".into()
        };
    }

    /// Paste a copied object (`opaste`): deep pastes clone the model,
    /// reference pastes share the source model.
    pub(super) fn world_paste_object(&mut self) {
        let Some(clip) = self.obj_clipboard.clone() else {
            self.status = "paste object: clipboard empty".into();
            return;
        };
        let new_mid = if clip.deep {
            let size = clip.model.size();
            let voxels: Vec<VoxelEdit> = clip
                .model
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
                self.status = "paste object: model add refused".into();
                return;
            }
            let nid = (self.doc.models.len() - 1) as i32;
            let _ = vox_core::apply(
                &mut self.doc,
                &mut self.journal,
                &Command::ReplaceModel {
                    model: nid as usize,
                    size,
                    voxels,
                },
            );
            nid
        } else {
            clip.src_model_id
        };
        let mut new_tid: Option<i32> = None;
        self.apply_scene_op("Paste object", |g| {
            let max_id = g.nodes.iter().map(|n| n.id()).max().unwrap_or(-1);
            let (tid, sid) = (max_id + 1, max_id + 2);
            let mut transform = clip.transform.clone();
            if let vox_core::scene::Node::Transform {
                id: t, child_id, ..
            } = &mut transform
            {
                *t = tid;
                *child_id = sid;
            }
            let mut shape = clip.shape.clone();
            if let vox_core::scene::Node::Shape { id: s, models, .. } = &mut shape {
                *s = sid;
                for m in models.iter_mut() {
                    m.0 = new_mid;
                }
            }
            g.nodes.push(shape);
            g.nodes.push(transform);
            if let Some(pg) = clip.parent_group {
                if let Some(vox_core::scene::Node::Group { children, .. }) =
                    g.nodes.iter_mut().find(|n| n.id() == pg)
                {
                    children.push(tid);
                }
            }
            new_tid = Some(tid);
            true
        });
        if let Some(nt) = new_tid {
            self.selected_node = Some(nt);
            self.multi_sel.clear();
            self.status = "object pasted".into();
        }
    }

    /// Copy (deep) then delete (`ocut`).
    pub(super) fn world_cut_object(&mut self) {
        self.world_copy_object(true);
        self.world_delete_selected();
    }

    /// Convert the selected object between reference and independent
    /// (`oref2obj 0/1`): 0 deepens (fresh model copy), 1 rebinds to an
    /// identical existing model.
    pub(super) fn world_ref2obj(&mut self, mode: i32) {
        let Some(id) = self.selected_node else { return };
        let Ok(graph) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let Some(vox_core::scene::Node::Transform { child_id, .. }) = graph.node(id) else {
            self.status = "ref2obj: select an object".into();
            return;
        };
        let Some(vox_core::scene::Node::Shape { models, .. }) = graph.node(*child_id) else {
            return;
        };
        let Some(&(src_mid, _)) = models.first() else {
            return;
        };
        let Some(src_model) = self.doc.models.get(src_mid as usize).cloned() else {
            return;
        };
        let target_mid = if mode == 0 {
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
            if vox_core::apply(
                &mut self.doc,
                &mut self.journal,
                &Command::AddModel { size },
            )
            .is_err()
            {
                self.status = "ref2obj: model add refused".into();
                return;
            }
            let nid = (self.doc.models.len() - 1) as i32;
            let _ = vox_core::apply(
                &mut self.doc,
                &mut self.journal,
                &Command::ReplaceModel {
                    model: nid as usize,
                    size,
                    voxels,
                },
            );
            nid
        } else {
            let found = self.doc.models.iter().enumerate().find_map(|(i, m)| {
                (i as i32 != src_mid
                    && m.size() == src_model.size()
                    && m.voxels().eq(src_model.voxels()))
                .then_some(i)
            });
            match found {
                Some(i) => i as i32,
                None => {
                    self.status = "ref2obj: no identical model to reference".into();
                    return;
                }
            }
        };
        let sid = *child_id;
        self.apply_scene_op("ref2obj", |g| {
            if let Some(vox_core::scene::Node::Shape { models, .. }) =
                g.nodes.iter_mut().find(|n| n.id() == sid)
            {
                if let Some(m) = models.first_mut() {
                    m.0 = target_mid;
                }
                return true;
            }
            false
        });
    }

    /// Enter the selected group (or its parent group) (`olevel -2`, Tab).
    pub(super) fn olevel_enter(&mut self) {
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let target = match self.selected_node {
            Some(id) if matches!(g.node(id), Some(vox_core::scene::Node::Group { .. })) => Some(id),
            Some(id) => g.nodes.iter().find_map(|n| {
                if let vox_core::scene::Node::Group {
                    id: gid, children, ..
                } = n
                {
                    children.contains(&id).then_some(*gid)
                } else {
                    None
                }
            }),
            None => self.entered_group,
        };
        if let Some(gid) = target {
            self.entered_group = Some(gid);
            self.collapsed_groups.remove(&gid);
            self.status = format!("entered group {gid} (Shift+Tab to leave)");
        } else {
            self.status = "olevel: no group to enter".into();
        }
    }

    /// Leave one scene-graph level (`olevel -1`, Shift+Tab).
    pub(super) fn olevel_leave(&mut self) {
        let Some(cur) = self.entered_group else {
            return;
        };
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        self.entered_group = g.nodes.iter().find_map(|n| {
            if let vox_core::scene::Node::Group {
                id: gid, children, ..
            } = n
            {
                children.contains(&cur).then_some(*gid)
            } else {
                None
            }
        });
        match self.entered_group {
            Some(gid) => self.status = format!("entered group {gid}"),
            None => self.status = "left to scene root".into(),
        }
    }

    /// Object selection sets (`osel_all/inv 0|1`): mode 0 = root-level
    /// nodes, mode 1 = every transform in the graph.
    fn osel_set(&self, g: &vox_core::scene::SceneGraph, mode: i32) -> Vec<i32> {
        if mode == 1 {
            return g
                .nodes
                .iter()
                .filter_map(|n| match n {
                    vox_core::scene::Node::Transform { id, .. } => Some(*id),
                    _ => None,
                })
                .collect();
        }
        let nested: std::collections::HashSet<i32> = g
            .nodes
            .iter()
            .filter_map(|n| match n {
                vox_core::scene::Node::Group { children, .. } => Some(children.iter().copied()),
                _ => None,
            })
            .flatten()
            .collect();
        g.nodes
            .iter()
            .map(|n| n.id())
            .filter(|id| !nested.contains(id))
            .collect()
    }

    pub(super) fn osel_all(&mut self, mode: i32) {
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        self.multi_sel = self.osel_set(&g, mode);
        self.selected_node = self.multi_sel.first().copied();
        self.status = format!("selected {} object(s)", self.multi_sel.len());
    }

    pub(super) fn osel_none(&mut self) {
        self.multi_sel.clear();
        self.selected_node = None;
        self.status = "object selection cleared".into();
    }

    pub(super) fn osel_inv(&mut self, mode: i32) {
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let base = self.osel_set(&g, mode);
        let cur: std::collections::HashSet<i32> = self
            .multi_sel
            .iter()
            .copied()
            .chain(self.selected_node)
            .collect();
        self.multi_sel = base.into_iter().filter(|id| !cur.contains(id)).collect();
        self.selected_node = self.multi_sel.first().copied();
        self.status = format!("selected {} object(s)", self.multi_sel.len());
    }

    pub(super) fn side_panel_scene(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.tr("Scene"));
        match vox_core::scene::parse_scene(&self.doc.raw_chunks) {
            Ok(graph) => {
                if let Some(gid) = self.entered_group {
                    ui.horizontal(|ui| {
                        ui.label(format!("Level: group {gid}"));
                        if ui.button("Leave").clicked() {
                            self.olevel_leave();
                        }
                    });
                }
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
                ui.horizontal_wrapped(|ui| {
                    if ui.button("New Object").clicked() {
                        self.new_object();
                    }
                    if ui.button("Delete").clicked() {
                        self.world_delete_selected();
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
                        self.world_hide_toggle();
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
                            // Wrap spacing (b_wrap_space_x/y/z): a 0
                            // axis falls back to the model extent.
                            let sp = [
                                if self.wrap_space[0] != 0 {
                                    self.wrap_space[0]
                                } else {
                                    msize[0] as i32
                                },
                                if self.wrap_space[1] != 0 {
                                    self.wrap_space[1]
                                } else {
                                    msize[1] as i32
                                },
                                if self.wrap_space[2] != 0 {
                                    self.wrap_space[2]
                                } else {
                                    msize[2] as i32
                                },
                            ];
                            let dzs: Vec<i32> = if self.wrap_space[2] != 0 {
                                vec![-1, 0, 1]
                            } else {
                                vec![0]
                            };
                            if let Some(mid) = src_mid {
                                for dz in &dzs {
                                    for dy in -1i32..=1 {
                                        for dx in -1i32..=1 {
                                            if dx == 0 && dy == 0 && *dz == 0 {
                                                continue;
                                            }
                                            let delta = [dx * sp[0], dy * sp[1], dz * sp[2]];
                                            self.apply_scene_op("Wrap Object", |g| {
                                                vox_core::world::duplicate_object(
                                                    g, tid, mid, delta,
                                                )
                                                .is_some()
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.label("Wrap spacing (0=model size):");
                        for axis in 0..3 {
                            ui.add(
                                egui::DragValue::new(&mut self.wrap_space[axis])
                                    .range(0..=256)
                                    .prefix(["X", "Y", "Z"][axis]),
                            );
                        }
                    });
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
                        self.world_group_selected();
                    }
                    if ui.button("Ungroup").clicked() {
                        self.world_ungroup_selected();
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
