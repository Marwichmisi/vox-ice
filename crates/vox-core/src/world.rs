//! World-editor operations on the typed scene graph (pure functions).
//!
//! These mirror the reference world editor (objects, groups, layers,
//! transforms — audit §1.3). They operate on [`SceneGraph`] values;
//! journaling happens one layer up via `Command::ReplaceScene`, which
//! stores the previous raw chunks so undo is byte-exact.

mod anim;
pub mod boolean;
mod transforms;
pub use anim::{
    add_animation_frame, animation_models, frame_index_at, pack_animation, remove_animation_frame,
    renumber_animation, reverse_animation, set_animation_loop, swap_frame_indices,
    unpack_animation,
};
pub use boolean::{boolean_models, BoolOp};
pub use transforms::{
    align_transform, align_transform_axis, flip_transform, matmul, move_transform, quarter_turn,
    rotate_transform, set_transform_frame0, set_transform_translation, AlignKind, AlignMode,
};

use crate::scene::{encode_layer, encode_node, Dict, Frame, Layer, Node, SceneGraph};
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
mod tests;
