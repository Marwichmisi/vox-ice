//! World-editor operations on the typed scene graph (pure functions).
//!
//! These mirror the reference world editor (objects, groups, layers,
//! transforms — audit §1.3). They operate on [`SceneGraph`] values;
//! journaling happens one layer up via `Command::ReplaceScene`, which
//! stores the previous raw chunks so undo is byte-exact.

mod anim;
pub mod boolean;
pub use anim::{
    animation_models, frame_index_at, pack_animation, set_animation_loop, swap_frame_indices,
    unpack_animation,
};
pub use boolean::{boolean_models, BoolOp};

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

/// Rotated bounding box (lo, hi) of a frame's model corners.
fn rotated_bbox(rotation: &Rotation, model_size: [u32; 3]) -> ([i32; 3], [i32; 3]) {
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
            rotation[0][0] * corner[0] + rotation[0][1] * corner[1] + rotation[0][2] * corner[2],
            rotation[1][0] * corner[0] + rotation[1][1] * corner[1] + rotation[1][2] * corner[2],
            rotation[2][0] * corner[0] + rotation[2][1] * corner[1] + rotation[2][2] * corner[2],
        ];
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (lo, hi)
}

/// Align kind for one axis (reference align min/center/max buttons).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignKind {
    Min,
    Center,
    Max,
}

/// Align a transform along one axis so its rotated bounding box is
/// flush-min, centred, or flush-max at the axis origin (world 0).
pub fn align_transform_axis(
    graph: &mut SceneGraph,
    id: i32,
    axis: usize,
    kind: AlignKind,
    model_size: [u32; 3],
) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let Some(f) = frames.first_mut() else {
        return false;
    };
    let (lo, hi) = rotated_bbox(&f.rotation, model_size);
    f.translation[axis] = match kind {
        AlignKind::Min => -lo[axis],
        AlignKind::Center => -(lo[axis] + hi[axis]) / 2,
        AlignKind::Max => -hi[axis],
    };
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
    let (lo, hi) = rotated_bbox(&f.rotation, model_size);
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

/// Step a transform one slot forward/backward among its siblings
/// (parent group's children list; node-vector order at the root).
pub fn step_object(graph: &mut SceneGraph, transform_id: i32, forward: bool) -> bool {
    for n in graph.nodes.iter_mut() {
        if let Node::Group { children, .. } = n {
            if let Some(pos) = children.iter().position(|&c| c == transform_id) {
                let other = if forward {
                    pos.checked_sub(1)
                } else if pos + 1 < children.len() {
                    Some(pos + 1)
                } else {
                    None
                };
                if let Some(o) = other {
                    children.swap(pos, o);
                    return true;
                }
                return false;
            }
        }
    }
    // Root-level: step the (shape, transform) pair in the node vector.
    let Some(Node::Transform { child_id, .. }) = graph.node(transform_id).cloned() else {
        return false;
    };
    let mut pair: Vec<Node> = Vec::new();
    let mut first_idx = usize::MAX;
    for (i, n) in graph.nodes.iter().enumerate() {
        if n.id() == transform_id || n.id() == child_id {
            first_idx = first_idx.min(i);
        }
    }
    if first_idx == usize::MAX {
        return false;
    }
    let mut rest: Vec<Node> = Vec::new();
    for n in std::mem::take(&mut graph.nodes) {
        if n.id() == transform_id || n.id() == child_id {
            pair.push(n);
        } else {
            rest.push(n);
        }
    }
    // Original pair order in the vector was (shape, transform) in
    // samples; `pair` kept encounter order above.
    let insert_at = if forward {
        first_idx.saturating_sub(1)
    } else {
        (first_idx + 1).min(rest.len())
    };
    let insert_at = insert_at.min(rest.len());
    for (k, n) in pair.into_iter().enumerate() {
        rest.insert(insert_at + k, n);
    }
    graph.nodes = rest;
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

/// Set a layer's display colour (`_color` = "r g b").
pub fn set_layer_color(graph: &mut SceneGraph, layer_id: i32, rgb: [u8; 3]) -> bool {
    let Some(l) = graph.layers.iter_mut().find(|l| l.id == layer_id) else {
        return false;
    };
    set_attr(
        &mut l.attrs,
        "_color",
        &format!("{} {} {}", rgb[0], rgb[1], rgb[2]),
    );
    true
}

/// Sort layers by name (unnamed layers keep relative order at the end
/// of their name group via a stable sort on the name or "").
pub fn sort_layers_by_name(graph: &mut SceneGraph) {
    graph
        .layers
        .sort_by(|a, b| a.name().unwrap_or("").cmp(b.name().unwrap_or("")));
}

/// Ensure layers 0..count exist (the reference layer table is 32).
pub fn ensure_layers(graph: &mut SceneGraph, count: i32) {
    for id in 0..count {
        if !graph.layers.iter().any(|l| l.id == id) {
            graph.layers.push(Layer {
                id,
                attrs: vec![],
                reserved: -1,
            });
        }
    }
    graph.layers.sort_by_key(|l| l.id);
}

/// Transform node ids assigned to a layer, in graph order.
pub fn transforms_on_layer(graph: &SceneGraph, layer_id: i32) -> Vec<i32> {
    graph
        .nodes
        .iter()
        .filter_map(|n| match n {
            Node::Transform {
                id, layer_id: l, ..
            } if *l == layer_id => Some(*id),
            _ => None,
        })
        .collect()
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

    #[test]
    fn step_and_align_axis() {
        // Two leaf transforms under one group; stepping swaps siblings.
        let leaf = |id: i32, child: i32| Node::Transform {
            id,
            attrs: vec![],
            child_id: child,
            layer_id: 0,
            frames: vec![Frame::new([0, 0, 0])],
        };
        let shape = |id: i32, mid: i32| Node::Shape {
            id,
            attrs: vec![],
            models: vec![(mid, vec![])],
        };
        let mut g = SceneGraph {
            nodes: vec![
                Node::Group {
                    id: 1,
                    attrs: vec![],
                    children: vec![2, 4],
                },
                leaf(2, 3),
                shape(3, 0),
                leaf(4, 5),
                shape(5, 1),
            ],
            layers: vec![],
        };
        let group_children = |g: &SceneGraph| match g.node(1) {
            Some(Node::Group { children, .. }) => children.clone(),
            _ => panic!("node 1 must be the group"),
        };
        let before = group_children(&g);
        assert!(step_object(&mut g, 4, true), "leaf1 steps forward");
        let after = group_children(&g);
        assert_eq!(after[0], before[1]);
        assert_eq!(after[1], before[0]);
        assert!(step_object(&mut g, 4, false), "and back");
        assert_eq!(group_children(&g), before);
        assert!(!step_object(&mut g, 2, true), "already first");
        // Align axis: model 4^3 at identity rotation, translation set
        // far away; Min on X -> 0, Max on X -> -3, Center Z -> -1.
        let mut g2 = pack_animation(1, [100, 100, 100]);
        assert!(align_transform_axis(
            &mut g2,
            2,
            0,
            AlignKind::Min,
            [4, 4, 4]
        ));
        assert!(align_transform_axis(
            &mut g2,
            2,
            0,
            AlignKind::Max,
            [4, 4, 4]
        ));
        if let Some(Node::Transform { frames, .. }) = g2.node(2) {
            assert_eq!(frames[0].translation[0], -3);
        }
        assert!(align_transform_axis(
            &mut g2,
            2,
            2,
            AlignKind::Center,
            [4, 4, 4]
        ));
        if let Some(Node::Transform { frames, .. }) = g2.node(2) {
            assert_eq!(frames[0].translation[2], -1);
        }
    }

    #[test]
    fn anim_unpack_swap_loop_and_layers() {
        let mut g = pack_animation(3, [0, 0, 0]);
        assert_eq!(animation_models(&g), vec![(0, 0), (1, 1), (2, 2)]);
        // Swap frame indices 0 <-> 2 (move frame semantics).
        assert!(swap_frame_indices(&mut g, 0, 2));
        assert_eq!(animation_models(&g), vec![(0, 2), (1, 1), (2, 0)]);
        assert!(!swap_frame_indices(&mut g, 0, 9));
        // Loop toggle writes/removes _loop on the animation shape.
        assert!(set_animation_loop(&mut g, false));
        let loop_on = g.nodes.iter().any(|n| match n {
            Node::Shape { attrs, .. } => dict_get(attrs, "_loop").is_some(),
            _ => false,
        });
        assert!(!loop_on);
        assert!(set_animation_loop(&mut g, true));
        // Unpack: one leaf per model, no _f left, layers preserved.
        let u = unpack_animation(&g);
        assert!(animation_models(&u).is_empty());
        assert_eq!(u.layers.len(), 32);
        let shape_mids: Vec<i32> = u
            .nodes
            .iter()
            .filter_map(|n| match n {
                Node::Shape { models, .. } => models.first().map(|m| m.0),
                _ => None,
            })
            .collect();
        assert_eq!(shape_mids.len(), 3);
        assert!(shape_mids.contains(&0) && shape_mids.contains(&2));
        // Layers: colour round-trip, ensure-32, sort by name, select.
        let mut g2 = pack_animation(1, [0, 0, 0]);
        g2.layers.retain(|l| l.id < 2);
        ensure_layers(&mut g2, 32);
        assert_eq!(g2.layers.len(), 32);
        assert!(set_layer_color(&mut g2, 1, [10, 20, 30]));
        assert_eq!(
            g2.layers.iter().find(|l| l.id == 1).unwrap().color(),
            Some([10, 20, 30])
        );
        assert!(rename_layer(&mut g2, 0, "zeta"));
        assert!(rename_layer(&mut g2, 1, "alpha"));
        sort_layers_by_name(&mut g2);
        let pos = |n: &str| g2.layers.iter().position(|l| l.name() == Some(n)).unwrap();
        assert!(pos("alpha") < pos("zeta"));
        assert_eq!(transforms_on_layer(&g2, 0), vec![2]);
    }
}
