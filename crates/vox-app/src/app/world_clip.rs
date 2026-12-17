//! World object clipboard and boolean operations (extracted from
//! world_ops.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    /// Copy the selected leaf objects (`ocopy` deep / `ocopy ref`):
    /// the primary selection plus every multi-selected leaf object.
    pub(super) fn world_copy_object(&mut self, deep: bool) {
        let mut targets: Vec<i32> = Vec::new();
        if let Some(id) = self.selected_node {
            targets.push(id);
        }
        for id in &self.multi_sel {
            if !targets.contains(id) {
                targets.push(*id);
            }
        }
        if targets.is_empty() {
            self.status = "copy object: select an object first".into();
            return;
        }
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        // REA copy capture (report 12 §2.2): the payload is the
        // SELECTED CHILDREN of the primary selection's group
        // ancestor — selections outside that group are not captured.
        // Root-level selections (no group ancestor) keep capturing
        // the selected leaves (documented divergence D-08: the
        // reference fails the copy there instead of falling back).
        if let Some(primary) = self.selected_node {
            let in_group = |pid: i32| -> Option<i32> {
                let p = super::world_ops::parent_of(&g, pid)?;
                matches!(g.node(p), Some(vox_core::scene::Node::Group { .. })).then_some(p)
            };
            if let Some(group) = in_group(primary) {
                targets.retain(|id| in_group(*id) == Some(group));
            }
        }
        let mut clips: Vec<ObjClipboard> = Vec::new();
        for id in targets {
            let Some(vox_core::scene::Node::Transform { child_id, .. }) = g.node(id).cloned()
            else {
                continue;
            };
            let Some(shape) = g.node(child_id).cloned() else {
                continue;
            };
            let vox_core::scene::Node::Shape { models, .. } = &shape else {
                continue;
            };
            let Some(&(src_model_id, _)) = models.first() else {
                continue;
            };
            let Some(model) = self.doc.models.get(src_model_id as usize).cloned() else {
                continue;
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
            clips.push(ObjClipboard {
                transform: g.node(id).unwrap().clone(),
                shape,
                model,
                src_model_id,
                parent_group,
                deep,
            });
        }
        if clips.is_empty() {
            self.status = "copy object: selection has no leaf objects".into();
            return;
        }
        let n = clips.len();
        self.obj_clipboards = clips;
        self.status = if deep {
            format!("{n} object(s) copied")
        } else {
            format!("{n} object reference(s) copied")
        };
    }

    /// Paste the copied objects (`opaste`): deep pastes clone each
    /// model, reference pastes share the source models.
    pub(super) fn world_paste_object(&mut self) {
        if self.obj_clipboards.is_empty() {
            self.status = "paste object: clipboard empty".into();
            return;
        }
        let clips = self.obj_clipboards.clone();
        // Resolve target model ids first (deep clones append models).
        let mut plan: Vec<(ObjClipboard, i32)> = Vec::new();
        for clip in &clips {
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
            plan.push((clip.clone(), new_mid));
        }
        let mut new_tids: Vec<i32> = Vec::new();
        self.apply_scene_op("Paste objects", |g| {
            for (clip, new_mid) in &plan {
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
                        m.0 = *new_mid;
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
                new_tids.push(tid);
            }
            true
        });
        if let Some(first) = new_tids.first().copied() {
            self.selected_node = Some(first);
            self.multi_sel = new_tids[1..].to_vec();
            self.status = format!("{} object(s) pasted", new_tids.len());
        }
    }

    /// Cut as reference (`ocut`, per o_edit.ui): copy references,
    /// then delete every copied leaf object.
    pub(super) fn world_cut_object(&mut self) {
        self.world_copy_object(false);
        if self.obj_clipboards.is_empty() {
            return;
        }
        let mut ids: Vec<i32> = Vec::new();
        for clip in &self.obj_clipboards {
            if let vox_core::scene::Node::Transform { id, child_id, .. } = &clip.transform {
                ids.push(*id);
                ids.push(*child_id);
            }
        }
        self.apply_scene_op("Cut objects", |g| {
            vox_core::world::delete_nodes(g, &ids);
            true
        });
        self.selected_node = None;
        self.multi_sel.clear();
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
    /// the selected object (A) with every other multi-selected
    /// object (B, Shift+click in the outline) in **world space**
    /// (frame-0 rotations/translations applied), sequentially.
    /// Colour/precedence mirrors `world::boolean_models`: A wins
    /// Union/Intersect, B wins Replace inside its world bbox.
    /// The result becomes a new object in A's local space/rotation.
    pub(super) fn world_boolean(&mut self, op: vox_core::world::BoolOp) {
        let Some(a_id) = self.selected_node else {
            self.status = "boolean: select an object first".into();
            return;
        };
        let b_ids: Vec<i32> = self
            .multi_sel
            .iter()
            .copied()
            .filter(|x| *x != a_id)
            .collect();
        if b_ids.is_empty() {
            self.status = "boolean: Shift+click operand object(s) in the outline".into();
            return;
        }
        let Ok(g) = vox_core::scene::parse_scene(&self.doc.raw_chunks) else {
            return;
        };
        // (model_id, world rotation, world translation, layer) for
        // a leaf object. Ancestor transforms COMPOSE (W-06): the
        // same world_frame_of convention as the viewport painter
        // and marquee, so nested objects boolean where they render.
        type Bound = (i32, [[i32; 3]; 3], [i32; 3], i32);
        let bound = |tid: i32| -> Option<Bound> {
            let vox_core::scene::Node::Transform {
                child_id, layer_id, ..
            } = g.node(tid)?
            else {
                return None;
            };
            let vox_core::scene::Node::Shape { models, .. } = g.node(*child_id)? else {
                return None;
            };
            let mid = models.first().map(|m| m.0)?;
            let (rot, trans) = super::world_ops::world_frame_of(&g, tid);
            Some((mid, rot, trans, *layer_id))
        };
        let Some((amid, rot_a, ta, layer_a)) = bound(a_id) else {
            self.status = "boolean: selection is not an object".into();
            return;
        };
        let Some(ma) = self.doc.models.get(amid as usize).cloned() else {
            return;
        };
        type Cell = [i32; 3];
        let apply_rt = |rot: &[[i32; 3]; 3], t: [i32; 3], p: Cell| -> Cell {
            [
                rot[0][0] * p[0] + rot[0][1] * p[1] + rot[0][2] * p[2] + t[0],
                rot[1][0] * p[0] + rot[1][1] * p[1] + rot[1][2] * p[2] + t[1],
                rot[2][0] * p[0] + rot[2][1] * p[1] + rot[2][2] * p[2] + t[2],
            ]
        };
        let world_map = |model: &vox_core::Model,
                         rot: &[[i32; 3]; 3],
                         t: [i32; 3]|
         -> std::collections::HashMap<Cell, u8> {
            model
                .voxels()
                .map(|v| {
                    (
                        apply_rt(rot, t, [v.x as i32, v.y as i32, v.z as i32]),
                        v.index,
                    )
                })
                .collect()
        };
        let mut result: std::collections::HashMap<Cell, u8> = world_map(&ma, &rot_a, ta);
        for b_id in &b_ids {
            let Some((bmid, rot_b, tb, _)) = bound(*b_id) else {
                continue;
            };
            let Some(mb) = self.doc.models.get(bmid as usize).cloned() else {
                continue;
            };
            let bv = world_map(&mb, &rot_b, tb);
            // World bbox of B's model box (8 transformed corners).
            let bs = mb.size();
            let mut blo = [i32::MAX; 3];
            let mut bhi = [i32::MIN; 3];
            for mask in 0..8u32 {
                let c = [
                    if mask & 1 != 0 { bs[0] as i32 - 1 } else { 0 },
                    if mask & 2 != 0 { bs[1] as i32 - 1 } else { 0 },
                    if mask & 4 != 0 { bs[2] as i32 - 1 } else { 0 },
                ];
                let w = apply_rt(&rot_b, tb, c);
                for a in 0..3 {
                    blo[a] = blo[a].min(w[a]);
                    bhi[a] = bhi[a].max(w[a]);
                }
            }
            let in_b = |p: &Cell| {
                p[0] >= blo[0]
                    && p[1] >= blo[1]
                    && p[2] >= blo[2]
                    && p[0] <= bhi[0]
                    && p[1] <= bhi[1]
                    && p[2] <= bhi[2]
            };
            result = match op {
                vox_core::world::BoolOp::Union => {
                    let mut out = bv.clone();
                    out.extend(result);
                    out
                }
                vox_core::world::BoolOp::Intersect => result
                    .into_iter()
                    .filter(|(p, _)| bv.contains_key(p))
                    .collect(),
                vox_core::world::BoolOp::Subtract => {
                    result.retain(|p, _| !bv.contains_key(p));
                    result
                }
                vox_core::world::BoolOp::Replace => {
                    let mut out: std::collections::HashMap<Cell, u8> =
                        result.into_iter().filter(|(p, _)| !in_b(p)).collect();
                    out.extend(bv);
                    out
                }
            };
        }
        // Back to A-local space; result origin at A-transform + R*lo.
        let inv = |w: &Cell| -> Cell {
            let d = [w[0] - ta[0], w[1] - ta[1], w[2] - ta[2]];
            [
                rot_a[0][0] * d[0] + rot_a[1][0] * d[1] + rot_a[2][0] * d[2],
                rot_a[0][1] * d[0] + rot_a[1][1] * d[1] + rot_a[2][1] * d[2],
                rot_a[0][2] * d[0] + rot_a[1][2] * d[1] + rot_a[2][2] * d[2],
            ]
        };
        let local: Vec<(Cell, u8)> = result.iter().map(|(p, i)| (inv(p), *i)).collect();
        let (lo, size) = if local.is_empty() {
            ([0; 3], [1, 1, 1])
        } else {
            let mut lo = [i32::MAX; 3];
            let mut hi = [i32::MIN; 3];
            for (p, _) in &local {
                for a in 0..3 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
            (
                lo,
                [
                    (hi[0] - lo[0] + 1) as u32,
                    (hi[1] - lo[1] + 1) as u32,
                    (hi[2] - lo[2] + 1) as u32,
                ],
            )
        };
        let voxels: Vec<VoxelEdit> = local
            .iter()
            .map(|(p, idx)| VoxelEdit {
                x: (p[0] - lo[0]) as u8,
                y: (p[1] - lo[1]) as u8,
                z: (p[2] - lo[2]) as u8,
                index: *idx,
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
        let new_trans = apply_rt(&rot_a, ta, lo);
        // Operand nodes (transform + shape child) removed on success.
        let operand_ids: Vec<i32> = std::iter::once(a_id)
            .chain(b_ids.iter().copied())
            .flat_map(|tid| {
                let child = match g.node(tid) {
                    Some(vox_core::scene::Node::Transform { child_id, .. }) => Some(*child_id),
                    _ => None,
                };
                match child {
                    Some(c) => vec![tid, c],
                    None => vec![tid],
                }
            })
            .collect();
        let mut new_tid: Option<i32> = None;
        self.apply_scene_op("boolean", |gr| {
            let tid = vox_core::world::add_object(gr, new_mid, layer_a, new_trans);
            if tid < 0 {
                return false;
            }
            // add_object parents under the first group: convert the
            // desired WORLD frame (rot_a/new_trans, ancestor-
            // composed) into that parent's local frame so the
            // result renders exactly where the boolean computed it.
            let (lrot, ltrans) = match super::world_ops::parent_of(gr, tid) {
                Some(pid) => {
                    let (rp, tp) = super::world_ops::world_frame_of(gr, pid);
                    let transpose = |m: &[[i32; 3]; 3]| {
                        [
                            [m[0][0], m[1][0], m[2][0]],
                            [m[0][1], m[1][1], m[2][1]],
                            [m[0][2], m[1][2], m[2][2]],
                        ]
                    };
                    let rpt = transpose(&rp);
                    let d = [
                        new_trans[0] - tp[0],
                        new_trans[1] - tp[1],
                        new_trans[2] - tp[2],
                    ];
                    (
                        vox_core::world::matmul(&rpt, &rot_a),
                        apply_rt(&rpt, [0, 0, 0], d),
                    )
                }
                None => (rot_a, new_trans),
            };
            let ok = vox_core::world::set_transform_frame0(gr, tid, lrot, ltrans);
            if ok {
                // REA shared tail (report 12 §3): operands are
                // REMOVED, only the baked result stays in the scene
                // (their models remain in the document registry).
                vox_core::world::delete_nodes(gr, &operand_ids);
            }
            new_tid = Some(tid);
            ok
        });
        if let Some(nt) = new_tid {
            self.selected_node = Some(nt);
            self.status = format!("boolean {op:?}: new object {nt} (model {new_mid})");
        }
    }
}
