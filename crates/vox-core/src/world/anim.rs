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
/// Returns the input graph unchanged when it has no animation.
pub fn unpack_animation(graph: &SceneGraph) -> SceneGraph {
    let anims = animation_models(graph);
    if anims.is_empty() {
        return graph.clone();
    }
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
        nodes.push(Node::Transform {
            id: tid,
            attrs: vec![],
            child_id: sid,
            layer_id: 0,
            frames: vec![Frame::new([0, 0, 0])],
        });
        nodes.push(Node::Shape {
            id: sid,
            attrs: vec![],
            models: vec![(mid, vec![])],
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
