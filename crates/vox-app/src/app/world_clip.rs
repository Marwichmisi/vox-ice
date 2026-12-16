//! World object clipboard and boolean operations (extracted from
//! world_ops.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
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
        self.world_copy_object(false);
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

    /// World boolean (`union/intersect/subtract/replace`): combine
    /// the selected object (A) with the other multi-selected object
    /// (B, Shift+click in the outline), offset by their frame-0
    /// translation difference; the result becomes a new object at
    /// A's transform.
    pub(super) fn world_boolean(&mut self, op: vox_core::world::BoolOp) {
        let Some(a_id) = self.selected_node else {
            self.status = "boolean: select an object first".into();
            return;
        };
        let Some(b_id) = self.multi_sel.iter().copied().find(|x| *x != a_id) else {
            self.status = "boolean: Shift+click a second object in the outline".into();
            return;
        };
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        let bound = |g: &vox_core::scene::SceneGraph, tid: i32| -> Option<(i32, [i32; 3], i32)> {
            let vox_core::scene::Node::Transform {
                child_id,
                frames,
                layer_id,
                ..
            } = g.node(tid)?
            else {
                return None;
            };
            let vox_core::scene::Node::Shape { models, .. } = g.node(*child_id)? else {
                return None;
            };
            let mid = models.first().map(|m| m.0)?;
            let t = frames.first().map(|f| f.translation).unwrap_or([0; 3]);
            Some((mid, t, *layer_id))
        };
        let (Some((amid, ta, layer_a)), Some((bmid, tb, _))) = (bound(&g, a_id), bound(&g, b_id))
        else {
            self.status = "boolean: both selections must be objects".into();
            return;
        };
        let (Some(ma), Some(mb)) = (
            self.doc.models.get(amid as usize).cloned(),
            self.doc.models.get(bmid as usize).cloned(),
        ) else {
            return;
        };
        let offset = [tb[0] - ta[0], tb[1] - ta[1], tb[2] - ta[2]];
        let result = match vox_core::world::boolean_models(&ma, &mb, offset, op) {
            Ok(m) => m,
            Err(e) => {
                self.status = format!("boolean refused: {e}");
                return;
            }
        };
        let size = result.size();
        let voxels: Vec<VoxelEdit> = result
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
            self.status = "boolean: model add refused".into();
            return;
        }
        let new_mid = (self.doc.models.len() - 1) as i32;
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::ReplaceModel {
                model: new_mid as usize,
                size,
                voxels,
            },
        );
        let mut new_tid: Option<i32> = None;
        self.apply_scene_op("boolean", |gr| {
            let tid = vox_core::world::add_object(gr, new_mid, layer_a, ta);
            new_tid = Some(tid);
            tid >= 0
        });
        if let Some(nt) = new_tid {
            self.selected_node = Some(nt);
            self.status = format!("boolean {op:?}: new object {nt} (model {new_mid})");
        }
    }
}
