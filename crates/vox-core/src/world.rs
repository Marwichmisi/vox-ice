//! World-editor operations on the typed scene graph (pure functions).
//!
//! These mirror the reference world editor (objects, groups, layers,
//! transforms — audit §1.3). They operate on [`SceneGraph`] values;
//! journaling happens one layer up via `Command::ReplaceScene`, which
//! stores the previous raw chunks so undo is byte-exact.

use std::collections::HashMap;

use crate::scene::{
    dict_get, encode_layer, encode_node, Dict, Frame, Layer, Node, Rotation, SceneGraph,
};
use crate::RawChunk;

fn set_attr(dict: &mut Dict, key: &str, value: &str) {
    if let Some(slot) = dict.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value.to_string();
    } else {
        dict.push((key.to_string(), value.to_string()));
    }
}

fn fresh_id_pair(graph: &SceneGraph) -> (i32, i32) {
    let max_id = graph.nodes.iter().map(|n| n.id()).max().unwrap_or(-1);
    (max_id + 1, max_id + 2)
}

fn detach(graph: &mut SceneGraph, id: i32) {
    for n in &mut graph.nodes {
        if let Node::Group { children, .. } = n {
            children.retain(|c| *c != id);
        }
    }
}

/// Append a new object (Transform -> Shape) bound to `model_id`.
/// Returns the new Transform node id.
pub fn add_object(
    graph: &mut SceneGraph,
    model_id: i32,
    layer_id: i32,
    translation: [i32; 3],
) -> i32 {
    let (tid, sid) = fresh_id_pair(graph);
    graph.nodes.push(Node::Shape {
        id: sid,
        attrs: vec![("_name".into(), format!("object{model_id}"))],
        models: vec![(model_id, vec![])],
    });
    graph.nodes.push(Node::Transform {
        id: tid,
        attrs: vec![],
        child_id: sid,
        layer_id,
        frames: vec![Frame::new(translation)],
    });
    // Attach under the first group (or root transform's group chain):
    // samples attach the leaf transform under group 1 when present.
    if let Some(Node::Group { children, .. }) = graph
        .nodes
        .iter_mut()
        .find(|n| matches!(n, Node::Group { .. }))
    {
        children.push(tid);
    }
    tid
}

/// Remove nodes by id (and references to them from groups).
pub fn delete_nodes(graph: &mut SceneGraph, ids: &[i32]) {
    for id in ids {
        detach(graph, *id);
    }
    graph.nodes.retain(|n| !ids.contains(&n.id()));
}

/// Group `ids` under a new Group node; returns its id.
pub fn group_nodes(graph: &mut SceneGraph, ids: &[i32], name: &str) -> i32 {
    let (gid, _) = fresh_id_pair(graph);
    for id in ids {
        detach(graph, *id);
    }
    // Reparent transforms: a Transform whose child is grouped keeps
    // pointing at its Shape; groups here contain the given nodes.
    graph.nodes.push(Node::Group {
        id: gid,
        attrs: if name.is_empty() {
            vec![]
        } else {
            vec![("_name".into(), name.to_string())]
        },
        children: ids.to_vec(),
    });
    // Attach the new group where the first grouped node used to live:
    // under the first existing group (sample convention), else rootless.
    if let Some(Node::Group { children, .. }) = graph
        .nodes
        .iter_mut()
        .find(|n| matches!(n, Node::Group { id, .. } if *id != gid))
    {
        children.push(gid);
    }
    gid
}

/// Dissolve a group: its children move to the group's parent.
pub fn ungroup(graph: &mut SceneGraph, group_id: i32) -> bool {
    let children = match graph.node(group_id) {
        Some(Node::Group { children, .. }) => children.clone(),
        _ => return false,
    };
    // Parent group (if any) adopts the children in place of the group.
    for n in &mut graph.nodes {
        if let Node::Group {
            id, children: ch, ..
        } = n
        {
            if *id != group_id {
                if let Some(pos) = ch.iter().position(|c| *c == group_id) {
                    ch.remove(pos);
                    for (i, c) in children.iter().enumerate() {
                        ch.insert(pos + i, *c);
                    }
                }
            }
        }
    }
    graph.nodes.retain(|n| n.id() != group_id);
    true
}

/// Translate a Transform node (all frames), updating `_t` attrs.
pub fn move_transform(graph: &mut SceneGraph, id: i32, delta: [i32; 3]) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    for f in frames.iter_mut() {
        f.translation = [
            f.translation[0] + delta[0],
            f.translation[1] + delta[1],
            f.translation[2] + delta[2],
        ];
        set_attr(
            &mut f.attrs,
            "_t",
            &format!(
                "{} {} {}",
                f.translation[0], f.translation[1], f.translation[2]
            ),
        );
    }
    true
}

pub fn matmul(a: &Rotation, b: &Rotation) -> Rotation {
    let mut out = [[0i32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

/// Quarter-turn matrices (right-handed, same convention as transform::rot90).
pub fn quarter_turn(axis: usize, dir: i32) -> Rotation {
    // +90 about axis maps basis vectors; columns are images of e_x,e_y,e_z.
    let plus = dir >= 0;
    match (axis, plus) {
        (0, true) => [[1, 0, 0], [0, 0, -1], [0, 1, 0]],
        (0, false) => [[1, 0, 0], [0, 0, 1], [0, -1, 0]],
        (1, true) => [[0, 0, 1], [0, 1, 0], [-1, 0, 0]],
        (1, false) => [[0, 0, -1], [0, 1, 0], [1, 0, 0]],
        (_, true) => [[0, -1, 0], [1, 0, 0], [0, 0, 1]],
        _ => [[0, 1, 0], [-1, 0, 0], [0, 0, 1]],
    }
}

/// Rotate a Transform node by a quarter turn (composes all frames).
pub fn rotate_transform(graph: &mut SceneGraph, id: i32, axis: usize, dir: i32) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let q = quarter_turn(axis, dir);
    for f in frames.iter_mut() {
        f.rotation = matmul(&q, &f.rotation);
        if let Some(code) = crate::scene::encode_rotation(&f.rotation) {
            f.rotation_code = Some(code);
            set_attr(&mut f.attrs, "_r", &code.to_string());
        }
    }
    true
}

/// Assign a Transform node to a layer (world-editor layer panel).
pub fn set_node_layer(graph: &mut SceneGraph, id: i32, layer_id: i32) -> bool {
    let Some(Node::Transform { layer_id: slot, .. }) =
        graph.nodes.iter_mut().find(|n| n.id() == id)
    else {
        return false;
    };
    *slot = layer_id;
    true
}

/// Renumber `_f` frame indices of the animation shape sequentially
/// after a frame removal (entries keep model-id order of frames).
pub fn renumber_animation(graph: &mut SceneGraph) -> bool {
    for n in &mut graph.nodes {
        if let Node::Shape { models, .. } = n {
            let has_frames = models.iter().any(|(_, a)| dict_get(a, "_f").is_some());
            if has_frames {
                models.sort_by_key(|(_, a)| {
                    dict_get(a, "_f")
                        .and_then(|s| s.parse::<i32>().ok())
                        .unwrap_or(0)
                });
                for (i, (_, attrs)) in models.iter_mut().enumerate() {
                    set_attr(attrs, "_f", &i.to_string());
                }
                return true;
            }
        }
    }
    false
}

/// Append a frame entry for `model_id` to the animation shape.
pub fn add_animation_frame(graph: &mut SceneGraph, model_id: i32) -> bool {
    for n in &mut graph.nodes {
        if let Node::Shape { models, .. } = n {
            let has = models.iter().any(|(_, a)| dict_get(a, "_f").is_some());
            if has {
                let f = models.len() as i32;
                models.push((model_id, vec![("_f".into(), f.to_string())]));
                return true;
            }
        }
    }
    false
}

/// Remove the frame currently at position `frame` (by `_f` value) from
/// the animation shape, renumber `_f`, and decrement model ids greater
/// than `removed_model_id` (their models shifted after removal).
pub fn remove_animation_frame(graph: &mut SceneGraph, frame: i32, removed_model_id: i32) -> bool {
    for n in &mut graph.nodes {
        if let Node::Shape { models, .. } = n {
            let has = models.iter().any(|(_, a)| dict_get(a, "_f").is_some());
            if has {
                models.retain(|(_, a)| {
                    dict_get(a, "_f").and_then(|s| s.parse::<i32>().ok()) != Some(frame)
                });
                for (mid, _) in models.iter_mut() {
                    if *mid > removed_model_id {
                        *mid -= 1;
                    }
                }
                return renumber_animation(graph);
            }
        }
    }
    false
}

/// Duplicate a Transform+Shape object bound to `new_model_id`,
/// translated by `delta` from the source. Returns the new transform id.
pub fn duplicate_object(
    graph: &mut SceneGraph,
    transform_id: i32,
    new_model_id: i32,
    delta: [i32; 3],
) -> Option<i32> {
    let src = graph.node(transform_id)?.clone();
    let Node::Transform {
        child_id: src_shape,
        frames,
        ..
    } = &src
    else {
        return None;
    };
    let shape = graph.node(*src_shape)?.clone();
    let Node::Shape {
        attrs: shape_attrs, ..
    } = &shape
    else {
        return None;
    };
    let (tid, sid) = fresh_id_pair(graph);
    let mut new_frames = frames.clone();
    for f in &mut new_frames {
        f.translation = [
            f.translation[0] + delta[0],
            f.translation[1] + delta[1],
            f.translation[2] + delta[2],
        ];
        set_attr(
            &mut f.attrs,
            "_t",
            &format!(
                "{} {} {}",
                f.translation[0], f.translation[1], f.translation[2]
            ),
        );
    }
    graph.nodes.push(Node::Shape {
        id: sid,
        attrs: shape_attrs.clone(),
        models: vec![(new_model_id, vec![])],
    });
    graph.nodes.push(Node::Transform {
        id: tid,
        attrs: vec![],
        child_id: sid,
        layer_id: 0,
        frames: new_frames,
    });
    // Attach beside the source: same parent group if any.
    let mut parent: Option<usize> = None;
    for (i, n) in graph.nodes.iter().enumerate() {
        if let Node::Group { children, .. } = n {
            if children.contains(&transform_id) {
                parent = Some(i);
            }
        }
    }
    if let Some(pi) = parent {
        if let Node::Group { children, .. } = &mut graph.nodes[pi] {
            children.push(tid);
        }
    }
    Some(tid)
}

/// Move a Transform+Shape pair to the front/back of the node order
/// (draw-order bring first/last).
pub fn reorder_object(graph: &mut SceneGraph, transform_id: i32, to_front: bool) -> bool {
    let Some(Node::Transform { child_id, .. }) = graph.node(transform_id).cloned() else {
        return false;
    };
    let pair: Vec<Node> = graph
        .nodes
        .iter()
        .filter(|n| n.id() == transform_id || n.id() == child_id)
        .cloned()
        .collect();
    if pair.len() != 2 {
        return false;
    }
    graph
        .nodes
        .retain(|n| n.id() != transform_id && n.id() != child_id);
    if to_front {
        let mut rest = std::mem::take(&mut graph.nodes);
        graph.nodes = pair;
        graph.nodes.append(&mut rest);
    } else {
        graph.nodes.extend(pair);
    }
    true
}

/// Align a transform so its rotated bounding box rests on z=0
/// (Min) or is centred on x/z=0 (Center) in the target axes.
/// `model_size` is the local size of the bound model.
pub fn align_transform(
    graph: &mut SceneGraph,
    id: i32,
    mode: AlignMode,
    model_size: [u32; 3],
) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let Some(f) = frames.first_mut() else {
        return false;
    };
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    for mask in 0..8u32 {
        let corner = [
            if mask & 1 != 0 {
                model_size[0] as i32 - 1
            } else {
                0
            },
            if mask & 2 != 0 {
                model_size[1] as i32 - 1
            } else {
                0
            },
            if mask & 4 != 0 {
                model_size[2] as i32 - 1
            } else {
                0
            },
        ];
        let p = [
            f.rotation[0][0] * corner[0]
                + f.rotation[0][1] * corner[1]
                + f.rotation[0][2] * corner[2],
            f.rotation[1][0] * corner[0]
                + f.rotation[1][1] * corner[1]
                + f.rotation[1][2] * corner[2],
            f.rotation[2][0] * corner[0]
                + f.rotation[2][1] * corner[1]
                + f.rotation[2][2] * corner[2],
        ];
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    match mode {
        AlignMode::Ground => {
            f.translation[2] = -lo[2];
        }
        AlignMode::CenterXZ => {
            f.translation[0] = -(lo[0] + hi[0]) / 2;
            f.translation[1] = -(lo[1] + hi[1]) / 2;
        }
    }
    set_attr(
        &mut f.attrs,
        "_t",
        &format!(
            "{} {} {}",
            f.translation[0], f.translation[1], f.translation[2]
        ),
    );
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignMode {
    Ground,
    CenterXZ,
}

/// Rename any node (`_name` attribute).
pub fn rename_node(graph: &mut SceneGraph, id: i32, name: &str) -> bool {
    let Some(n) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let attrs = match n {
        Node::Transform { attrs, .. } | Node::Group { attrs, .. } | Node::Shape { attrs, .. } => {
            attrs
        }
    };
    set_attr(attrs, "_name", name);
    true
}

/// Reverse animation frame order in place (shape entries reversed,
/// `_f` renumbered). Model ids stay attached to their frames.
pub fn reverse_animation(graph: &mut SceneGraph) -> bool {
    for n in &mut graph.nodes {
        if let Node::Shape { models, .. } = n {
            let has = models.iter().any(|(_, a)| dict_get(a, "_f").is_some());
            if has {
                models.reverse();
                for (i, (_, attrs)) in models.iter_mut().enumerate() {
                    set_attr(attrs, "_f", &i.to_string());
                }
                return true;
            }
        }
    }
    false
}

/// Set a Transform node's frame-0 translation absolutely.
pub fn set_transform_translation(graph: &mut SceneGraph, id: i32, t: [i32; 3]) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let Some(f) = frames.first_mut() else {
        return false;
    };
    f.translation = t;
    set_attr(&mut f.attrs, "_t", &format!("{} {} {}", t[0], t[1], t[2]));
    true
}

/// Mirror a Transform node across a world plane (composes a reflection
/// into every frame rotation; the ROTATION byte stores signed
/// permutations, including determinant -1).
pub fn flip_transform(graph: &mut SceneGraph, id: i32, axis: usize) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let mut refl = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
    refl[axis][axis] = -1;
    for f in frames.iter_mut() {
        f.rotation = matmul(&refl, &f.rotation);
        if let Some(code) = crate::scene::encode_rotation(&f.rotation) {
            f.rotation_code = Some(code);
            set_attr(&mut f.attrs, "_r", &code.to_string());
        }
    }
    true
}

/// Replace frame-0 (rotation+translation) of a Transform node.
pub fn set_transform_frame0(
    graph: &mut SceneGraph,
    id: i32,
    rotation: crate::scene::Rotation,
    translation: [i32; 3],
) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let Some(f) = frames.first_mut() else {
        return false;
    };
    f.rotation = rotation;
    f.translation = translation;
    set_attr(
        &mut f.attrs,
        "_t",
        &format!("{} {} {}", translation[0], translation[1], translation[2]),
    );
    if let Some(code) = crate::scene::encode_rotation(&rotation) {
        f.rotation_code = Some(code);
        set_attr(&mut f.attrs, "_r", &code.to_string());
    }
    true
}

pub fn set_node_hidden(graph: &mut SceneGraph, id: i32, hidden: bool) {
    if let Some(n) = graph.nodes.iter_mut().find(|n| n.id() == id) {
        let attrs = match n {
            Node::Transform { attrs, .. }
            | Node::Group { attrs, .. }
            | Node::Shape { attrs, .. } => attrs,
        };
        set_attr(attrs, "_hidden", if hidden { "1" } else { "0" });
    }
}

pub fn rename_layer(graph: &mut SceneGraph, layer_id: i32, name: &str) -> bool {
    let Some(l) = graph.layers.iter_mut().find(|l| l.id == layer_id) else {
        return false;
    };
    set_attr(&mut l.attrs, "_name", name);
    true
}

pub fn set_layer_hidden(graph: &mut SceneGraph, layer_id: i32, hidden: bool) -> bool {
    let Some(l) = graph.layers.iter_mut().find(|l| l.id == layer_id) else {
        return false;
    };
    set_attr(&mut l.attrs, "_hidden", if hidden { "1" } else { "0" });
    true
}

/// Rebuild raw chunks for a graph: encoded nodes, then layers.
pub fn scene_chunks(graph: &SceneGraph) -> Vec<RawChunk> {
    let mut out: Vec<RawChunk> = graph.nodes.iter().map(encode_node).collect();
    out.extend(graph.layers.iter().map(encode_layer));
    out
}

pub fn is_scene_chunk(id: &[u8; 4]) -> bool {
    matches!(id, b"nTRN" | b"nGRP" | b"nSHP" | b"LAYR")
}

/// Replace the scene chunks inside a raw chunk list, preserving all
/// other chunks (render settings, unknown chunks) in relative order.
pub fn with_scene_chunks(mut raw: Vec<RawChunk>, graph: &SceneGraph) -> Vec<RawChunk> {
    raw.retain(|c| !is_scene_chunk(&c.id));
    let mut out = scene_chunks(graph);
    out.extend(raw);
    out
}

// --- Animation packing (mirrors the shipped deer/T-Rex structure) ---

/// Build the canonical animation scene: root T0 -> G1 -> leaf T2 -> S3
/// with `num_models` shape entries carrying `_f` frame indices and
/// `_loop = 1` on the shape node. `leaf_translation` is frame `_t`.
pub fn pack_animation(num_models: i32, leaf_translation: [i32; 3]) -> SceneGraph {
    let mut models = Vec::new();
    for i in 0..num_models {
        models.push((i, vec![("_f".into(), i.to_string())]));
    }
    SceneGraph {
        nodes: vec![
            Node::Transform {
                id: 0,
                attrs: vec![],
                child_id: 1,
                layer_id: -1,
                frames: vec![Frame::new([0, 0, 0])],
            },
            Node::Group {
                id: 1,
                attrs: vec![],
                children: vec![2],
            },
            Node::Transform {
                id: 2,
                attrs: vec![],
                child_id: 3,
                layer_id: 0,
                frames: vec![Frame::new(leaf_translation)],
            },
            Node::Shape {
                id: 3,
                attrs: vec![("_loop".into(), "1".into())],
                models,
            },
        ],
        layers: (0..32)
            .map(|i| Layer {
                id: i,
                attrs: vec![],
                reserved: -1,
            })
            .collect(),
    }
}

/// Frame-ordered (frame_index, model_id) pairs from the first Shape
/// node carrying `_f` attributes (the animation shape), if any.
pub fn animation_models(graph: &SceneGraph) -> Vec<(i32, i32)> {
    for n in &graph.nodes {
        if let Node::Shape { models, .. } = n {
            let mut pairs: Vec<(i32, i32)> = models
                .iter()
                .filter_map(|(mid, attrs)| {
                    dict_get(attrs, "_f")
                        .and_then(|s| s.parse::<i32>().ok())
                        .map(|f| (f, *mid))
                })
                .collect();
            if !pairs.is_empty() {
                pairs.sort();
                return pairs;
            }
        }
    }
    Vec::new()
}

/// Map a continuous time to a frame index in `[0, count)`.
/// Non-looping clamps; looping wraps (negative times wrap too).
pub fn frame_index_at(time: f32, count: usize, looping: bool) -> usize {
    if count == 0 {
        return 0;
    }
    let t = time.floor() as i64;
    let idx = if looping {
        t.rem_euclid(count as i64)
    } else {
        t.clamp(0, count as i64 - 1)
    };
    idx as usize
}

/// Voxel-set boolean between model `a` and model `b` placed at `offset`
/// (b's origin relative to a's). Returns a fresh model over the union
/// bounding box. Colors: a wins on Union/Intersect, b wins on Replace
/// inside b's bounds.
pub fn boolean_models(
    a: &crate::Model,
    b: &crate::Model,
    offset: [i32; 3],
    op: BoolOp,
) -> Result<crate::Model, crate::model::ModelError> {
    use std::collections::HashMap as Map;
    let mut av: Map<(i32, i32, i32), u8> = HashMap::new();
    for v in a.voxels() {
        av.insert((v.x as i32, v.y as i32, v.z as i32), v.index);
    }
    let mut bv: Map<(i32, i32, i32), u8> = HashMap::new();
    for v in b.voxels() {
        bv.insert(
            (
                v.x as i32 + offset[0],
                v.y as i32 + offset[1],
                v.z as i32 + offset[2],
            ),
            v.index,
        );
    }
    let bs = b.size();
    let in_b_bounds = |p: (i32, i32, i32)| {
        p.0 >= offset[0]
            && p.1 >= offset[1]
            && p.2 >= offset[2]
            && p.0 < offset[0] + bs[0] as i32
            && p.1 < offset[1] + bs[1] as i32
            && p.2 < offset[2] + bs[2] as i32
    };
    let mut lo = [0i32; 3];
    let mut hi = [0i32; 3];
    for a in 0..3 {
        lo[a] = lo[a].min(offset[a]);
        hi[a] = hi[a].max(offset[a] + [bs[0] as i32, bs[1] as i32, bs[2] as i32][a] - 1);
    }
    let sa = a.size();
    for a in 0..3 {
        hi[a] = hi[a].max(sa[a] as i32 - 1);
    }
    let size = [
        (hi[0] - lo[0] + 1) as u32,
        (hi[1] - lo[1] + 1) as u32,
        (hi[2] - lo[2] + 1) as u32,
    ];
    let mut out = crate::Model::new(size)?;
    let mut place = |p: (i32, i32, i32), idx: u8| -> Result<(), crate::model::ModelError> {
        out.set(
            (p.0 - lo[0]) as u32,
            (p.1 - lo[1]) as u32,
            (p.2 - lo[2]) as u32,
            idx,
        )
    };
    match op {
        BoolOp::Union => {
            for (p, idx) in &bv {
                place(*p, *idx)?;
            }
            for (p, idx) in &av {
                place(*p, *idx)?;
            }
        }
        BoolOp::Intersect => {
            for (p, idx) in &av {
                if bv.contains_key(p) {
                    place(*p, *idx)?;
                }
            }
        }
        BoolOp::Subtract => {
            for (p, idx) in &av {
                if !bv.contains_key(p) {
                    place(*p, *idx)?;
                }
            }
        }
        BoolOp::Replace => {
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        let p = (x, y, z);
                        if in_b_bounds(p) {
                            if let Some(idx) = bv.get(&p) {
                                place(p, *idx)?;
                            }
                        } else if let Some(idx) = av.get(&p) {
                            place(p, *idx)?;
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Intersect,
    Subtract,
    Replace,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Model;

    #[test]
    fn pack_animation_structure() {
        let g = pack_animation(4, [0, 0, 13]);
        assert_eq!(g.root_id(), Some(0));
        assert_eq!(g.layers.len(), 32);
        assert_eq!(animation_models(&g), vec![(0, 0), (1, 1), (2, 2), (3, 3)]);
        if let Node::Transform { frames, .. } = &g.nodes[2] {
            assert_eq!(frames[0].translation, [0, 0, 13]);
        } else {
            panic!("leaf must be transform");
        }
    }

    #[test]
    fn frame_index_wrap_and_clamp() {
        assert_eq!(frame_index_at(5.7, 4, true), 1);
        assert_eq!(frame_index_at(-1.2, 4, true), 2); // floor(-1.2) = -2, wraps to 2
        assert_eq!(frame_index_at(99.0, 4, false), 3);
        assert_eq!(frame_index_at(0.0, 0, true), 0);
    }

    #[test]
    fn object_lifecycle() {
        let mut g = pack_animation(2, [0, 0, 0]);
        let tid = add_object(&mut g, 7, 0, [10, 0, 0]);
        assert!(g.node(tid).is_some());
        assert!(move_transform(&mut g, tid, [0, 5, 0]));
        if let Some(Node::Transform { frames, .. }) = g.node(tid) {
            assert_eq!(frames[0].translation, [10, 5, 0]);
        }
        assert!(rotate_transform(&mut g, tid, 2, 1));
        if let Some(Node::Transform { frames, .. }) = g.node(tid) {
            assert_eq!(frames[0].rotation, [[0, -1, 0], [1, 0, 0], [0, 0, 1]]);
            assert_eq!(frames[0].rotation_code, Some(17));
        }
        let gid = group_nodes(&mut g, &[tid], "grp");
        assert!(ungroup(&mut g, gid));
        delete_nodes(&mut g, &[tid]);
        assert!(g.node(tid).is_none());
    }

    #[test]
    fn boolean_ops() {
        let mut a = Model::new([2, 2, 2]).unwrap();
        a.set(0, 0, 0, 3).unwrap();
        let mut b = Model::new([2, 2, 2]).unwrap();
        b.set(0, 0, 0, 9).unwrap();
        let u = boolean_models(&a, &b, [1, 0, 0], BoolOp::Union).unwrap();
        assert_eq!(u.voxel_count(), 2);
        let i = boolean_models(&a, &b, [0, 0, 0], BoolOp::Intersect).unwrap();
        assert_eq!(i.voxel_count(), 1);
        assert_eq!(i.get(0, 0, 0).unwrap(), 3);
        let s = boolean_models(&a, &b, [0, 0, 0], BoolOp::Subtract).unwrap();
        assert_eq!(s.voxel_count(), 0);
        let r = boolean_models(&a, &b, [0, 0, 0], BoolOp::Replace).unwrap();
        assert_eq!(r.get(0, 0, 0).unwrap(), 9);
    }

    #[test]
    fn duplicate_align_reorder() {
        let mut g = pack_animation(1, [0, 0, 5]);
        let dup = duplicate_object(&mut g, 2, 7, [10, 0, 0]).expect("duplicate");
        assert!(g.node(dup).is_some());
        if let Some(Node::Transform { frames, .. }) = g.node(dup) {
            assert_eq!(frames[0].translation, [10, 0, 5]);
        }
        assert!(align_transform(&mut g, dup, AlignMode::Ground, [4, 4, 4]));
        if let Some(Node::Transform { frames, .. }) = g.node(dup) {
            assert_eq!(frames[0].translation[2], 0);
        }
        assert!(align_transform(&mut g, dup, AlignMode::CenterXZ, [4, 4, 4]));
        if let Some(Node::Transform { frames, .. }) = g.node(dup) {
            assert_eq!(frames[0].translation[0], -1); // -(0+3)/2 truncates to -1
        }
        assert!(reorder_object(&mut g, dup, true));
        // Pair moved to front as [shape, transform] (stored order).
        assert_eq!(g.nodes[0].id(), dup + 1);
        assert_eq!(g.nodes[1].id(), dup);
    }
}
