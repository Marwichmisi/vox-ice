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

use crate::document::RawChunk;

pub type Dict = Vec<(String, String)>;

pub fn dict_get<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Signed-permutation rotation matrix (row-major), entries in {-1,0,1}.
pub type Rotation = [[i32; 3]; 3];

/// Decode the one-byte ROTATION encoding. Returns None when the two
/// stored row indices collide or exceed 2.
pub fn decode_rotation(code: u8) -> Option<Rotation> {
    let i0 = (code & 0b11) as usize;
    let i1 = ((code >> 2) & 0b11) as usize;
    if i0 > 2 || i1 > 2 || i0 == i1 {
        return None;
    }
    let i2 = 3 - i0 - i1;
    let signs = [
        if code & (1 << 4) != 0 { -1 } else { 1 },
        if code & (1 << 5) != 0 { -1 } else { 1 },
        if code & (1 << 6) != 0 { -1 } else { 1 },
    ];
    let idx = [i0, i1, i2];
    let mut m = [[0i32; 3]; 3];
    for row in 0..3 {
        m[row][idx[row]] = signs[row];
    }
    Some(m)
}

/// Encode a signed-permutation matrix back to the one-byte form.
pub fn encode_rotation(m: &Rotation) -> Option<u8> {
    let mut idx = [0usize; 3];
    let mut signs = [0u8; 3];
    for (row, row_values) in m.iter().enumerate() {
        let mut found = None;
        for (col, value) in row_values.iter().enumerate() {
            match *value {
                1 => {
                    found = Some(col);
                    signs[row] = 0;
                }
                -1 => {
                    found = Some(col);
                    signs[row] = 1;
                }
                0 => {}
                _ => return None,
            }
        }
        idx[row] = found?;
    }
    if idx[0] == idx[1] || idx[0] == idx[2] || idx[1] == idx[2] {
        return None;
    }
    Some(
        (idx[0] as u8)
            | ((idx[1] as u8) << 2)
            | (signs[0] << 4)
            | (signs[1] << 5)
            | (signs[2] << 6),
    )
}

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

#[derive(Debug, thiserror::Error)]
pub enum SceneError {
    #[error("scene chunk truncated at offset {0}")]
    Truncated(usize),
    #[error("invalid scene chunk: {0}")]
    Invalid(String),
}

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn i32(&mut self) -> Result<i32, SceneError> {
        let s = self
            .b
            .get(self.at..self.at + 4)
            .ok_or(SceneError::Truncated(self.at))?;
        self.at += 4;
        Ok(i32::from_le_bytes(s.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, SceneError> {
        let len = self.i32()?;
        if len < 0 {
            return Err(SceneError::Invalid(format!("negative string length {len}")));
        }
        let s = self
            .b
            .get(self.at..self.at + len as usize)
            .ok_or(SceneError::Truncated(self.at))?;
        self.at += len as usize;
        Ok(String::from_utf8_lossy(s).into_owned())
    }
    fn dict(&mut self) -> Result<Dict, SceneError> {
        let n = self.i32()?;
        if !(0..=4096).contains(&n) {
            return Err(SceneError::Invalid(format!("dict count {n}")));
        }
        let mut out = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let k = self.string()?;
            let v = self.string()?;
            out.push((k, v));
        }
        Ok(out)
    }
}

fn parse_frame(attrs: Dict) -> Frame {
    let translation = dict_get(&attrs, "_t")
        .and_then(|s| {
            let mut it = s.split_whitespace().filter_map(|t| t.parse::<i32>().ok());
            Some([it.next()?, it.next()?, it.next()?])
        })
        .unwrap_or([0; 3]);
    let rotation_code = dict_get(&attrs, "_r")
        .and_then(|s| s.trim().parse::<i32>().ok())
        .map(|v| v as u8);
    let rotation =
        rotation_code
            .and_then(decode_rotation)
            .unwrap_or([[1, 0, 0], [0, 1, 0], [0, 0, 1]]);
    let frame_index = dict_get(&attrs, "_f").and_then(|s| s.trim().parse().ok());
    Frame {
        attrs,
        translation,
        rotation,
        rotation_code,
        frame_index,
    }
}

/// Decode all scene chunks from a document's raw chunk list.
/// Non-scene chunks are ignored; malformed scene chunks are an error
/// (callers may fall back to the preserved raw form).
pub fn parse_scene(chunks: &[RawChunk]) -> Result<SceneGraph, SceneError> {
    let mut graph = SceneGraph::default();
    for c in chunks {
        let mut cur = Cursor {
            b: &c.content,
            at: 0,
        };
        match &c.id {
            b"nTRN" => {
                let id = cur.i32()?;
                let attrs = cur.dict()?;
                let child_id = cur.i32()?;
                let _reserved = cur.i32()?;
                let layer_id = cur.i32()?;
                let n = cur.i32()?;
                if !(0..=10000).contains(&n) {
                    return Err(SceneError::Invalid(format!("nTRN frame count {n}")));
                }
                let mut frames = Vec::new();
                for _ in 0..n {
                    frames.push(parse_frame(cur.dict()?));
                }
                graph.nodes.push(Node::Transform {
                    id,
                    attrs,
                    child_id,
                    layer_id,
                    frames,
                });
            }
            b"nGRP" => {
                let id = cur.i32()?;
                let attrs = cur.dict()?;
                let n = cur.i32()?;
                if !(0..=100000).contains(&n) {
                    return Err(SceneError::Invalid(format!("nGRP child count {n}")));
                }
                let mut children = Vec::new();
                for _ in 0..n {
                    children.push(cur.i32()?);
                }
                graph.nodes.push(Node::Group {
                    id,
                    attrs,
                    children,
                });
            }
            b"nSHP" => {
                let id = cur.i32()?;
                let attrs = cur.dict()?;
                let n = cur.i32()?;
                if !(0..=10000).contains(&n) {
                    return Err(SceneError::Invalid(format!("nSHP model count {n}")));
                }
                let mut models = Vec::new();
                for _ in 0..n {
                    let mid = cur.i32()?;
                    let attrs = cur.dict()?;
                    models.push((mid, attrs));
                }
                graph.nodes.push(Node::Shape { id, attrs, models });
            }
            b"LAYR" => {
                let id = cur.i32()?;
                let attrs = cur.dict()?;
                let reserved = cur.i32()?;
                graph.layers.push(Layer {
                    id,
                    attrs,
                    reserved,
                });
            }
            _ => {}
        }
    }
    Ok(graph)
}

fn encode_dict(dict: &Dict, out: &mut Vec<u8>) {
    out.extend_from_slice(&(dict.len() as i32).to_le_bytes());
    for (k, v) in dict {
        out.extend_from_slice(&(k.len() as i32).to_le_bytes());
        out.extend_from_slice(k.as_bytes());
        out.extend_from_slice(&(v.len() as i32).to_le_bytes());
        out.extend_from_slice(v.as_bytes());
    }
}

/// Re-encode one node/layer to its raw chunk (inverse of parsing).
pub fn encode_node(node: &Node) -> RawChunk {
    let mut content = Vec::new();
    let id = match node {
        Node::Transform {
            id,
            attrs,
            child_id,
            layer_id,
            frames,
        } => {
            content.extend_from_slice(&id.to_le_bytes());
            encode_dict(attrs, &mut content);
            content.extend_from_slice(&child_id.to_le_bytes());
            content.extend_from_slice(&(-1i32).to_le_bytes());
            content.extend_from_slice(&layer_id.to_le_bytes());
            content.extend_from_slice(&(frames.len() as i32).to_le_bytes());
            for f in frames {
                encode_dict(&f.attrs, &mut content);
            }
            *b"nTRN"
        }
        Node::Group {
            id,
            attrs,
            children,
        } => {
            content.extend_from_slice(&id.to_le_bytes());
            encode_dict(attrs, &mut content);
            content.extend_from_slice(&(children.len() as i32).to_le_bytes());
            for ch in children {
                content.extend_from_slice(&ch.to_le_bytes());
            }
            *b"nGRP"
        }
        Node::Shape { id, attrs, models } => {
            content.extend_from_slice(&id.to_le_bytes());
            encode_dict(attrs, &mut content);
            content.extend_from_slice(&(models.len() as i32).to_le_bytes());
            for (mid, mattrs) in models {
                content.extend_from_slice(&mid.to_le_bytes());
                encode_dict(mattrs, &mut content);
            }
            *b"nSHP"
        }
    };
    RawChunk {
        id,
        content,
        children: Vec::new(),
    }
}

pub fn encode_layer(layer: &Layer) -> RawChunk {
    let mut content = Vec::new();
    content.extend_from_slice(&layer.id.to_le_bytes());
    encode_dict(&layer.attrs, &mut content);
    content.extend_from_slice(&layer.reserved.to_le_bytes());
    RawChunk {
        id: *b"LAYR",
        content,
        children: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_round_trip_and_spec_example() {
        // Spec example: rows (0,1,0),(0,0,-1),(-1,0,0) -> code 0b1101001 = 105? w: (1)|(2<<2)|(0<<4)|(1<<5)|(1<<6) = 1+8+32+64=105
        let m = [[0, 1, 0], [0, 0, -1], [-1, 0, 0]];
        assert_eq!(encode_rotation(&m), Some(105));
        assert_eq!(decode_rotation(105), Some(m));
        // cars.vox node 2 rotation code 17: -90 deg about z (det +1)
        let c = decode_rotation(17).unwrap();
        assert_eq!(c, [[0, -1, 0], [1, 0, 0], [0, 0, 1]]);
        assert_eq!(encode_rotation(&c), Some(17));
        assert_eq!(decode_rotation(0b0000011), None); // colliding indices
    }

    #[test]
    fn node_encode_parse_round_trip() {
        let node = Node::Transform {
            id: 2,
            attrs: vec![("_name".into(), "leaf".into())],
            child_id: 3,
            layer_id: 0,
            frames: vec![Frame {
                attrs: vec![("_r".into(), "17".into()), ("_t".into(), "-28 7 6".into())],
                translation: [-28, 7, 6],
                rotation: [[0, -1, 0], [1, 0, 0], [0, 0, 1]],
                rotation_code: Some(17),
                frame_index: None,
            }],
        };
        let raw = encode_node(&node);
        let graph = parse_scene(std::slice::from_ref(&raw)).unwrap();
        assert_eq!(graph.nodes, vec![node]);
        assert_eq!(graph.root_id(), Some(2));
    }
}
