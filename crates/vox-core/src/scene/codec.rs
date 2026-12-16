//! Scene dict/rotation codecs and chunk encoders (extracted from
//! scene.rs; behaviour unchanged).

use crate::RawChunk;

use super::{Dict, Layer, Node};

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
