//! Animation packing: canonical root->group->leaf->shape structure
//! with _f frame indices (mirrors shipped deer/T-Rex files).

use crate::scene::{dict_get, Frame, Layer, Node, SceneGraph};

use super::set_attr;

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

/// Unpack an animation graph into one transform->shape leaf per
/// frame model (dropping `_f`/`_loop`), keeping the layer table.
/// The original leaf transform's frames and layer, the shape's
/// other attrs, and per-model entry attrs (minus `_f`) are
/// preserved on every unpacked leaf.
/// Returns the input graph unchanged when it has no animation.
pub fn unpack_animation(graph: &SceneGraph) -> SceneGraph {
    let anims = animation_models(graph);
    if anims.is_empty() {
        return graph.clone();
    }
    // Source shape (first carrying `_f`) + its parent leaf transform.
    let (shape_attrs, entry_attrs, leaf_frames, leaf_layer) = graph
        .nodes
        .iter()
        .find_map(|n| match n {
            Node::Shape { id, attrs, models }
                if models.iter().any(|(_, a)| dict_get(a, "_f").is_some()) =>
            {
                let keep = |a: &Vec<(String, String)>, drop_key: &str| {
                    a.iter()
                        .filter(|(k, _)| k != drop_key)
                        .cloned()
                        .collect::<Vec<_>>()
                };
                let leaf = graph.nodes.iter().find_map(|m| match m {
                    Node::Transform {
                        child_id,
                        frames,
                        layer_id,
                        ..
                    } if child_id == id => Some((frames.clone(), *layer_id)),
                    _ => None,
                });
                let (frames, layer) = leaf.unwrap_or_else(|| (vec![Frame::new([0, 0, 0])], 0));
                let mut by_frame: Vec<(i32, Vec<(String, String)>)> = models
                    .iter()
                    .filter_map(|(_, a)| {
                        dict_get(a, "_f")
                            .and_then(|s| s.parse::<i32>().ok())
                            .map(|f| (f, keep(a, "_f")))
                    })
                    .collect();
                by_frame.sort_by_key(|(f, _)| *f);
                Some((keep(attrs, "_loop"), by_frame, frames, layer))
            }
            _ => None,
        })
        .unwrap_or_else(|| (Vec::new(), Vec::new(), vec![Frame::new([0, 0, 0])], 0));
    let mut nodes = vec![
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
            children: Vec::new(),
        },
    ];
    let mut next = 2;
    for &(_frame, mid) in &anims {
        let (tid, sid) = (next, next + 1);
        next += 2;
        if let Node::Group { children, .. } = &mut nodes[1] {
            children.push(tid);
        }
        let entry = entry_attrs
            .iter()
            .find(|(f, _)| *f == _frame)
            .map(|(_, a)| a.clone())
            .unwrap_or_default();
        nodes.push(Node::Transform {
            id: tid,
            attrs: vec![],
            child_id: sid,
            layer_id: leaf_layer,
            frames: leaf_frames.clone(),
        });
        nodes.push(Node::Shape {
            id: sid,
            attrs: shape_attrs.clone(),
            models: vec![(mid, entry)],
        });
    }
    SceneGraph {
        nodes,
        layers: graph.layers.clone(),
    }
}

/// Swap two frame indices in the `_f` attributes (`move frame`).
/// Returns false unless both indices exist.
pub fn swap_frame_indices(graph: &mut SceneGraph, a: i32, b: i32) -> bool {
    if a == b {
        return false;
    }
    let anims = animation_models(graph);
    if !anims.iter().any(|(f, _)| *f == a) || !anims.iter().any(|(f, _)| *f == b) {
        return false;
    }
    const TMP: i32 = i32::MIN / 2;
    for (from, to) in [(a, TMP), (b, a), (TMP, b)] {
        for n in graph.nodes.iter_mut() {
            if let Node::Shape { models, .. } = n {
                for (_, attrs) in models.iter_mut() {
                    let cur = dict_get(attrs, "_f").and_then(|s| s.parse::<i32>().ok());
                    if cur == Some(from) {
                        super::set_attr(attrs, "_f", &to.to_string());
                    }
                }
            }
        }
    }
    true
}

/// Set or clear `_loop = "1"` on the animation shape (loop toggle).
/// Returns false when the graph has no animation shape.
pub fn set_animation_loop(graph: &mut SceneGraph, on: bool) -> bool {
    let mut found = false;
    for n in graph.nodes.iter_mut() {
        if let Node::Shape { attrs, models, .. } = n {
            let is_anim = models.iter().any(|(_, a)| dict_get(a, "_f").is_some());
            if is_anim {
                found = true;
                if on {
                    super::set_attr(attrs, "_loop", "1");
                } else {
                    attrs.retain(|(k, _)| k != "_loop");
                }
            }
        }
    }
    found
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

/// Upsert frame `frame_id` -> `model_id` in the animation shape
/// (REA `aadd` semantics, report 12 §4: frames are an id-indexed
/// set rebuilt sorted by id; adding an existing id overwrites its
/// payload — Add IS the frame-replace path). Entries stay sorted
/// by `_f`. Returns false when no animation shape exists.
pub fn upsert_animation_frame(graph: &mut SceneGraph, frame_id: i32, model_id: i32) -> bool {
    for n in &mut graph.nodes {
        if let Node::Shape { models, .. } = n {
            let has = models.iter().any(|(_, a)| dict_get(a, "_f").is_some());
            if has {
                if let Some(entry) = models.iter_mut().find(|(_, a)| {
                    dict_get(a, "_f").and_then(|s| s.parse::<i32>().ok()) == Some(frame_id)
                }) {
                    entry.0 = model_id;
                } else {
                    models.push((model_id, vec![("_f".into(), frame_id.to_string())]));
                    models.sort_by_key(|(_, a)| {
                        dict_get(a, "_f")
                            .and_then(|s| s.parse::<i32>().ok())
                            .unwrap_or(i32::MAX)
                    });
                }
                return true;
            }
        }
    }
    false
}

/// Append a frame entry for `model_id` to the animation shape
/// (next dense id after the current maximum, via upsert).
pub fn add_animation_frame(graph: &mut SceneGraph, model_id: i32) -> bool {
    let mut next = 0i32;
    for n in &graph.nodes {
        if let Node::Shape { models, .. } = n {
            for (_, a) in models.iter() {
                if let Some(f) = dict_get(a, "_f").and_then(|s| s.parse::<i32>().ok()) {
                    next = next.max(f + 1);
                }
            }
        }
    }
    upsert_animation_frame(graph, next, model_id)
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
