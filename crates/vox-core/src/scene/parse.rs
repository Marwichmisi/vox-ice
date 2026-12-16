//! Scene chunk parsing (nTRN/nGRP/nSHP/LAYR decode, extracted
//! from scene.rs; behaviour unchanged).

use crate::RawChunk;

use super::{decode_rotation, dict_get, Dict, Frame, Layer, Node, SceneGraph};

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
