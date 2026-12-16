//! Scene layer table operations (extracted from world.rs;
//! behaviour unchanged).

use crate::scene::{Layer, Node, SceneGraph};

use super::set_attr;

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
