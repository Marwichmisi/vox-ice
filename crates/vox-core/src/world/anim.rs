//! Animation packing: canonical root->group->leaf->shape structure
//! with _f frame indices (mirrors shipped deer/T-Rex files).

use crate::scene::{dict_get, Frame, Layer, Node, SceneGraph};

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
