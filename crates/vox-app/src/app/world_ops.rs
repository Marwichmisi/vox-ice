//! World-editor operations shared by the scene panel buttons and
//! the hotkey handlers (extracted from scene_panel.rs to keep both
//! files reviewable; behaviour unchanged).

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
        // Inside an entered group (olevel), mode 0 selects that
        // group's descendant transforms instead of scene roots.
        if mode == 0 {
            if let Some(gid) = self
                .entered_group
                .filter(|gid| matches!(g.node(*gid), Some(vox_core::scene::Node::Group { .. })))
            {
                return g
                    .nodes
                    .iter()
                    .filter_map(|n| match n {
                        vox_core::scene::Node::Transform { id, .. }
                            if is_descendant_of(g, *id, gid) =>
                        {
                            Some(*id)
                        }
                        _ => None,
                    })
                    .collect();
            }
        }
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
    /// Wrap the selected object 3x3 (reference Wrap tool): clone
    /// it at `wrap_space` offsets (0 axis = model extent).
    pub(super) fn world_wrap_selected(&mut self) {
        let Some(tid) = self.selected_node else {
            self.status = "wrap: select an object first".into();
            return;
        };
        let Ok(graph) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let msize = self.selected_model_size(&graph, tid);
        let src_mid = graph.node(tid).and_then(|n| {
            if let vox_core::scene::Node::Transform { child_id, .. } = n {
                graph.node(*child_id).and_then(|sh| {
                    if let vox_core::scene::Node::Shape { models, .. } = sh {
                        models.first().map(|m| m.0)
                    } else {
                        None
                    }
                })
            } else {
                None
            }
        });
        let Some(mid) = src_mid else {
            self.status = "wrap: selection is not an object".into();
            return;
        };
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
        for dz in &dzs {
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 && *dz == 0 {
                        continue;
                    }
                    let delta = [dx * sp[0], dy * sp[1], dz * sp[2]];
                    self.apply_scene_op("Wrap Object", |gr| {
                        vox_core::world::duplicate_object(gr, tid, mid, delta).is_some()
                    });
                }
            }
        }
    }

    /// World Duplicate brush core (W-09): duplicate transform `tid`
    /// beside itself by the picked model's X extent (shared model,
    /// reference semantics), select the copy. `midx` is the picked
    /// model index used for the extent fallback. Returns the new
    /// transform id when the scene op applied.
    pub(super) fn world_duplicate_picked(&mut self, tid: i32, midx: usize) -> Option<i32> {
        self.selected_node = Some(tid);
        let parsed = vox_core::scene::parse_scene(&self.doc.raw_chunks).ok();
        let mid = parsed.as_ref().and_then(|gr| {
            let vox_core::scene::Node::Transform { child_id, .. } = gr.node(tid)? else {
                return None;
            };
            let vox_core::scene::Node::Shape { models, .. } = gr.node(*child_id)? else {
                return None;
            };
            models.first().map(|m| m.0)
        });
        let msize = self
            .doc
            .models
            .get(midx)
            .map(|m| m.size())
            .unwrap_or([1, 1, 1]);
        let mid = mid?;
        let mut new_tid: Option<i32> = None;
        let delta = [msize[0] as i32, 0, 0];
        self.apply_scene_op("Duplicate object", |gr| {
            new_tid = vox_core::world::duplicate_object(gr, tid, mid, delta);
            new_tid.is_some()
        });
        if let Some(nt) = new_tid {
            self.selected_node = Some(nt);
            self.status = format!("duplicated as object {nt}");
        }
        new_tid
    }

    /// World Pattern brush core (W-09): place the active pattern
    /// model as a new object at ground cell `ground` + pattern
    /// offset, rotated by `pattern_rot` quarter-turns about Z
    /// (composed Q^n, matching the voxel stamp sense). Returns the
    /// new transform id when the scene op applied.
    pub(super) fn world_place_pattern(&mut self, ground: [i32; 3]) -> Option<i32> {
        if self.pattern_model >= self.doc.models.len() {
            self.status = "pattern: no pattern model loaded".into();
            return None;
        }
        let trans = [
            ground[0] + self.pattern_offset[0],
            ground[1] + self.pattern_offset[1],
            ground[2] + self.pattern_offset[2],
        ];
        let mid = self.pattern_model as i32;
        let layer = self.selected_layer;
        let mut rot = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
        for _ in 0..self.pattern_rot % 4 {
            rot = vox_core::world::matmul(&vox_core::world::quarter_turn(2, 1), &rot);
        }
        let mut new_tid: Option<i32> = None;
        self.apply_scene_op("Place pattern", |gr| {
            let tid = vox_core::world::add_object(gr, mid, layer, trans);
            if tid < 0 {
                return false;
            }
            let ok = vox_core::world::set_transform_frame0(gr, tid, rot, trans);
            if ok {
                new_tid = Some(tid);
            }
            ok
        });
        if let Some(nt) = new_tid {
            self.selected_node = Some(nt);
            self.status = format!("pattern placed (object {nt})");
        }
        new_tid
    }

    /// World marquee select (`b_obj msel`): select leaf transforms
    /// whose world origin projects inside the drag rectangle.
    /// Plain replaces, SHIFT adds, SHIFT+ALT removes.
    pub(super) fn finish_world_marquee(
        &mut self,
        rect: egui::Rect,
        start: egui::Pos2,
        end: egui::Pos2,
        shift: bool,
        alt: bool,
    ) {
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let b = crate::camera::scene_basis(&self.camera, rect, &self.doc, &g);
        let (x0, x1) = (start.x.min(end.x), start.x.max(end.x));
        let (y0, y1) = (start.y.min(end.y), start.y.max(end.y));
        let mut hits: Vec<i32> = Vec::new();
        for n in &g.nodes {
            let vox_core::scene::Node::Transform { id, child_id, .. } = n else {
                continue;
            };
            if !matches!(g.node(*child_id), Some(vox_core::scene::Node::Shape { .. })) {
                continue;
            }
            if let Some(gid) = self.entered_group {
                if !is_descendant_of(&g, *id, gid) {
                    continue;
                }
            }
            let o = world_origin_of(&g, *id);
            let (pos, _) = crate::camera::project(&b, rect, o);
            if pos.x >= x0 && pos.x <= x1 && pos.y >= y0 && pos.y <= y1 {
                hits.push(*id);
            }
        }
        if shift && alt {
            self.multi_sel.retain(|x| !hits.contains(x));
        } else if shift {
            for h in hits {
                if !self.multi_sel.contains(&h) {
                    self.multi_sel.push(h);
                }
            }
        } else {
            self.multi_sel = hits;
        }
        if !self.multi_sel.contains(&self.selected_node.unwrap_or(-1)) {
            self.selected_node = self.multi_sel.first().copied();
        }
        self.status = format!("world marquee: {} object(s)", self.multi_sel.len());
    }

    /// Copy the selected transform's frame-0 rotation+translation.
    pub(super) fn world_copy_transform(&mut self) {
        let Some(id) = self.selected_node else { return };
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        if let Some(vox_core::scene::Node::Transform { frames, .. }) = g.node(id) {
            if let Some(f) = frames.first() {
                self.copied_transform = Some((f.rotation, f.translation));
                self.status = "transform copied".into();
            }
        }
    }

    /// Paste the copied transform onto the selected transform.
    pub(super) fn world_paste_transform(&mut self) {
        if let (Some(id), Some((rot, tr))) = (self.selected_node, self.copied_transform) {
            self.apply_scene_op("Paste Transform", |g| {
                vox_core::world::set_transform_frame0(g, id, rot, tr)
            });
        }
    }

    /// Frame-0 translation of the selected transform (or origin).
    pub(super) fn selected_translation(&self) -> [i32; 3] {
        let Some(id) = self.selected_node else {
            return [0; 3];
        };
        vox_core::scene::parse_scene(&self.doc.raw_chunks)
            .ok()
            .and_then(|g| match g.node(id) {
                Some(vox_core::scene::Node::Transform { frames, .. }) => {
                    frames.first().map(|f| f.translation)
                }
                _ => None,
            })
            .unwrap_or([0; 3])
    }

    /// Expand every outline group (`oexpand all`).
    pub(super) fn expand_all_groups(&mut self) {
        self.collapsed_groups.clear();
    }

    /// Collapse every outline group (`oexpand none`).
    pub(super) fn collapse_all_groups(&mut self) {
        if let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) {
            self.collapsed_groups = g
                .nodes
                .iter()
                .filter_map(|n| match n {
                    vox_core::scene::Node::Group { id, .. } => Some(*id),
                    _ => None,
                })
                .collect();
        }
    }
}

/// Parent node id of `id` (group for children, transform for its
/// shape child), if any.
pub(super) fn parent_of(graph: &vox_core::scene::SceneGraph, id: i32) -> Option<i32> {
    for n in &graph.nodes {
        match n {
            vox_core::scene::Node::Group {
                id: gid, children, ..
            } => {
                if children.contains(&id) {
                    return Some(*gid);
                }
            }
            vox_core::scene::Node::Transform {
                id: tid, child_id, ..
            } => {
                if *child_id == id {
                    return Some(*tid);
                }
            }
            vox_core::scene::Node::Shape { .. } => {}
        }
    }
    None
}

/// True when `ancestor` is `id` itself or one of its ancestors.
pub(super) fn is_descendant_of(
    graph: &vox_core::scene::SceneGraph,
    id: i32,
    ancestor: i32,
) -> bool {
    let mut cur = id;
    for _ in 0..4096 {
        if cur == ancestor {
            return true;
        }
        match parent_of(graph, cur) {
            Some(p) if p != cur => cur = p,
            _ => return false,
        }
    }
    false
}

/// World frame (rotation, translation) of `tid`: compose frame-0
/// rotations and translations from the root down to `tid` (the same
/// convention `world_origin_of` has always used for origins).
/// Groups carry no frames and are skipped. Shared by the viewport
/// painter, marquee projection and the world boolean so nested
/// objects compose identically everywhere (W-06).
pub(crate) fn world_frame_of(
    graph: &vox_core::scene::SceneGraph,
    tid: i32,
) -> ([[i32; 3]; 3], [i32; 3]) {
    let mut chain = vec![tid];
    let mut cur = tid;
    for _ in 0..4096 {
        match parent_of(graph, cur) {
            Some(p) if p != cur => {
                chain.push(p);
                cur = p;
            }
            _ => break,
        }
    }
    chain.reverse();
    let mut rot = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
    let mut trans = [0i32; 3];
    for id in chain {
        if let Some(vox_core::scene::Node::Transform { frames, .. }) = graph.node(id) {
            if let Some(f) = frames.first() {
                trans = [
                    trans[0]
                        + rot[0][0] * f.translation[0]
                        + rot[0][1] * f.translation[1]
                        + rot[0][2] * f.translation[2],
                    trans[1]
                        + rot[1][0] * f.translation[0]
                        + rot[1][1] * f.translation[1]
                        + rot[1][2] * f.translation[2],
                    trans[2]
                        + rot[2][0] * f.translation[0]
                        + rot[2][1] * f.translation[1]
                        + rot[2][2] * f.translation[2],
                ];
                rot = vox_core::world::matmul(&f.rotation, &rot);
            }
        }
    }
    (rot, trans)
}

/// World-space origin of a transform: compose frame-0 rotations
/// and translations from the root down to `tid`.
pub(super) fn world_origin_of(graph: &vox_core::scene::SceneGraph, tid: i32) -> [f32; 3] {
    let (_, trans) = world_frame_of(graph, tid);
    [trans[0] as f32, trans[1] as f32, trans[2] as f32]
}
