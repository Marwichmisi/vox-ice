//! Typed scene graph decoded from `.vox` raw chunks.
//!
//! The writer (`vox-formats`) preserves `nTRN/nGRP/nSHP/LAYR` chunks
//! verbatim; this module gives them semantics without changing storage:
//! [`parse_scene`] reads a document's raw chunks into typed nodes, and
//! [`encode_node`] reproduces a chunk byte-for-byte from its parsed form
//! (attribute DICTs are preserved in order).
//!
//! Layouts follow the public `ephtracy/voxel-model` extension spec
//! (MIT): STRING = i32 len + bytes (no NUL), DICT = i32 pairs,
//! ROTATION = one byte (row indices in bits 0..3, signs in bits 4..6).

use serde::{Deserialize, Serialize};

pub type Dict = Vec<(String, String)>;

mod codec;
mod parse;

pub use codec::{decode_rotation, dict_get, encode_layer, encode_node, encode_rotation, Rotation};
pub use parse::parse_scene;

/// One animation/transform frame of a Transform node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    pub attrs: Dict,
    /// `_t` translation "x y z" (zeros when absent).
    pub translation: [i32; 3],
    /// `_r` decoded rotation (identity when absent/invalid).
    pub rotation: Rotation,
    /// Raw `_r` code when present (round-trip).
    pub rotation_code: Option<u8>,
    /// `_f` frame index when present.
    pub frame_index: Option<i32>,
}

impl Frame {
    pub fn new(translation: [i32; 3]) -> Self {
        Self {
            attrs: vec![(
                "_t".into(),
                format!("{} {} {}", translation[0], translation[1], translation[2]),
            )],
            translation,
            rotation: [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
            rotation_code: None,
            frame_index: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Node {
    Transform {
        id: i32,
        attrs: Dict,
        child_id: i32,
        layer_id: i32,
        frames: Vec<Frame>,
    },
    Group {
        id: i32,
        attrs: Dict,
        children: Vec<i32>,
    },
    Shape {
        id: i32,
        attrs: Dict,
        /// (model_id, per-model attrs) in stored order.
        models: Vec<(i32, Dict)>,
    },
}

impl Node {
    pub fn id(&self) -> i32 {
        match self {
            Node::Transform { id, .. } | Node::Group { id, .. } | Node::Shape { id, .. } => *id,
        }
    }
    pub fn name(&self) -> Option<&str> {
        let attrs = match self {
            Node::Transform { attrs, .. }
            | Node::Group { attrs, .. }
            | Node::Shape { attrs, .. } => attrs,
        };
        dict_get(attrs, "_name").filter(|s| !s.is_empty())
    }
    pub fn is_hidden(&self) -> bool {
        let attrs = match self {
            Node::Transform { attrs, .. }
            | Node::Group { attrs, .. }
            | Node::Shape { attrs, .. } => attrs,
        };
        dict_get(attrs, "_hidden") == Some("1")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    pub id: i32,
    pub attrs: Dict,
    pub reserved: i32,
}

impl Layer {
    pub fn name(&self) -> Option<&str> {
        dict_get(&self.attrs, "_name")
    }
    pub fn color(&self) -> Option<[u8; 3]> {
        let s = dict_get(&self.attrs, "_color")?;
        let mut it = s.split_whitespace().filter_map(|t| t.parse::<i32>().ok());
        Some([it.next()? as u8, it.next()? as u8, it.next()? as u8])
    }
    pub fn is_hidden(&self) -> bool {
        dict_get(&self.attrs, "_hidden") == Some("1")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneGraph {
    pub nodes: Vec<Node>,
    pub layers: Vec<Layer>,
}

impl SceneGraph {
    pub fn node(&self, id: i32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id() == id)
    }
    /// Children reachable from a Group node (empty for other kinds).
    pub fn children_of(&self, id: i32) -> Vec<i32> {
        match self.node(id) {
            Some(Node::Group { children, .. }) => children.clone(),
            Some(Node::Transform { child_id, .. }) => vec![*child_id],
            _ => Vec::new(),
        }
    }
    /// Root: the transform node that is no group's/transform's child
    /// (convention: id 0 in all shipped samples).
    pub fn root_id(&self) -> Option<i32> {
        let mut referenced = std::collections::HashSet::new();
        for n in &self.nodes {
            match n {
                Node::Group { children, .. } => {
                    referenced.extend(children.iter().copied());
                }
                Node::Transform { child_id, .. } => {
                    referenced.insert(*child_id);
                }
                Node::Shape { .. } => {}
            }
        }
        self.nodes
            .iter()
            .map(|n| n.id())
            .find(|id| !referenced.contains(id))
    }
}

#[cfg(test)]
mod tests;
