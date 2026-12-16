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
}
