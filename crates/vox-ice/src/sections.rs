use vox_core::{Document, Material, Model, Palette, RawChunk, Rgba};

use crate::error::IceError;
use crate::{FORMAT_VERSION, HEADER_LEN, MAGIC};

/// A `.ice` document plus any extension sections we did not interpret.
#[derive(Clone, Debug, PartialEq)]
pub struct IceDocument {
    pub document: Document,
    /// Unknown sections (id, payload), preserved byte-for-byte.
    pub extra_sections: Vec<([u8; 4], Vec<u8>)>,
    pub warnings: Vec<String>,
}

// --- CRC-32 (IEEE, table-free bitwise; payloads are small enough) --------

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

// --- small LE helpers ------------------------------------------------------

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn get_u32(b: &[u8], at: &mut usize) -> Result<u32, IceError> {
    let s = b.get(*at..*at + 4).ok_or(IceError::Truncated(*at))?;
    *at += 4;
    Ok(u32::from_le_bytes(s.try_into().unwrap()))
}
fn get_u64(b: &[u8], at: &mut usize) -> Result<u64, IceError> {
    let s = b.get(*at..*at + 8).ok_or(IceError::Truncated(*at))?;
    *at += 8;
    Ok(u64::from_le_bytes(s.try_into().unwrap()))
}
fn get_bytes<'a>(b: &'a [u8], at: &mut usize, len: usize) -> Result<&'a [u8], IceError> {
    let s = b.get(*at..*at + len).ok_or(IceError::Truncated(*at))?;
    *at += len;
    Ok(s)
}

// DICT wire format is shared with .vox (i32 count + len-prefixed pairs).
fn encode_dict(pairs: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    put_u32(&mut out, pairs.len() as u32);
    for (k, v) in pairs {
        put_u32(&mut out, k.len() as u32);
        out.extend_from_slice(k.as_bytes());
        put_u32(&mut out, v.len() as u32);
        out.extend_from_slice(v.as_bytes());
    }
    out
}

fn decode_dict(b: &[u8], at: &mut usize) -> Result<Vec<(String, String)>, IceError> {
    let count = get_u32(b, at)? as usize;
    if count > 4096 {
        return Err(IceError::BadSection {
            id: *b"MAT1",
            len: count,
        });
    }
    let mut pairs = Vec::with_capacity(count);
    for _ in 0..count {
        let klen = get_u32(b, at)? as usize;
        let k = get_bytes(b, at, klen)?;
        let vlen = get_u32(b, at)? as usize;
        let v = get_bytes(b, at, vlen)?;
        pairs.push((
            String::from_utf8_lossy(k).into_owned(),
            String::from_utf8_lossy(v).into_owned(),
        ));
    }
    Ok(pairs)
}

// --- writing ---------------------------------------------------------------

fn section(out: &mut Vec<u8>, id: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(id);
    put_u64(out, payload.len() as u64);
    put_u32(out, crc32(payload));
    out.extend_from_slice(payload);
}

fn palette_payload(p: &Palette) -> Vec<u8> {
    let mut out = Vec::with_capacity(1024);
    for c in p.entries().iter() {
        out.extend_from_slice(&[c.r, c.g, c.b, c.a]);
    }
    out
}

fn models_payload(doc: &Document) -> Vec<u8> {
    let mut out = Vec::new();
    put_u32(&mut out, doc.models.len() as u32);
    for m in &doc.models {
        for d in m.size() {
            put_u32(&mut out, d);
        }
        let voxels: Vec<_> = m.voxels().collect();
        put_u32(&mut out, voxels.len() as u32);
        for v in voxels {
            out.extend_from_slice(&[v.x, v.y, v.z, v.index]);
        }
    }
    out
}

fn materials_payload(materials: &[Material]) -> Vec<u8> {
    let mut out = Vec::new();
    put_u32(&mut out, materials.len() as u32);
    for m in materials {
        let mut rec = Vec::new();
        rec.extend_from_slice(&m.id.to_le_bytes());
        rec.extend_from_slice(&encode_dict(&m.props));
        put_u32(&mut out, rec.len() as u32);
        out.extend_from_slice(&rec);
    }
    out
}

fn raw_payload(chunks: &[RawChunk]) -> Vec<u8> {
    let mut out = Vec::new();
    put_u32(&mut out, chunks.len() as u32);
    for c in chunks {
        out.extend_from_slice(&c.id);
        put_u32(&mut out, c.content.len() as u32);
        out.extend_from_slice(&c.content);
        put_u32(&mut out, c.children.len() as u32);
        out.extend_from_slice(&c.children);
    }
    out
}

fn notes_payload(notes: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    put_u32(&mut out, notes.len() as u32);
    for s in notes {
        put_u32(&mut out, s.len() as u32);
        out.extend_from_slice(s.as_bytes());
    }
    out
}

/// Serialize a document (plus preserved extra sections) to `.ice` v1 bytes.
pub fn write_ice(ice: &IceDocument) -> Vec<u8> {
    let doc = &ice.document;
    let mut sections: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"PAL1", palette_payload(&doc.palette)),
        (*b"MDL1", models_payload(doc)),
        (*b"MAT1", materials_payload(&doc.materials)),
        (*b"RAW1", raw_payload(&doc.raw_chunks)),
        (*b"NOTE", notes_payload(&doc.notes)),
        (*b"META", doc.revision.to_le_bytes().to_vec()),
    ];
    if let Some(imap) = &doc.imap {
        if imap.len() == 256 {
            sections.push((*b"IMP1", imap.clone()));
        }
    }
    if !doc.xs_args.is_empty() {
        sections.push((*b"ARG1", encode_dict(&doc.xs_args)));
    }
    for extra in &ice.extra_sections {
        sections.push(extra.clone());
    }

    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    put_u32(&mut out, HEADER_LEN as u32);
    put_u32(&mut out, FORMAT_VERSION);
    put_u32(&mut out, sections.len() as u32);
    out.resize(HEADER_LEN, 0);
    for (id, payload) in &sections {
        section(&mut out, id, payload);
    }
    out
}

// --- reading ---------------------------------------------------------------

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}
impl<'a> Cursor<'a> {
    fn u32(&mut self) -> Result<u32, IceError> {
        get_u32(self.b, &mut self.at)
    }
    fn bytes(&mut self, len: usize) -> Result<&'a [u8], IceError> {
        get_bytes(self.b, &mut self.at, len)
    }
}

/// Parse `.ice` bytes. Bounded and CRC-checked; see crate docs.
pub fn read_ice(bytes: &[u8]) -> Result<IceDocument, IceError> {
    if bytes.len() < HEADER_LEN || &bytes[0..4] != MAGIC {
        return Err(IceError::BadMagic);
    }
    let header_len = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    if header_len != HEADER_LEN {
        return Err(IceError::BadSection {
            id: *b"HDR?",
            len: header_len,
        });
    }
    let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if version == 0 || version > FORMAT_VERSION {
        return Err(IceError::UnsupportedVersion { version });
    }
    let section_count = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;

    let mut doc = Document::default();
    let mut extra_sections = Vec::new();
    let mut warnings = Vec::new();
    let mut seen: Vec<[u8; 4]> = Vec::new();

    let mut at = HEADER_LEN;
    for _ in 0..section_count {
        let id_bytes = get_bytes(bytes, &mut at, 4)?.to_vec();
        let id: [u8; 4] = id_bytes.try_into().unwrap();
        let len = get_u64(bytes, &mut at)? as usize;
        let stored_crc = get_u32(bytes, &mut at)?;
        if seen.contains(&id) && id != *b"XRAW" {
            // Duplicate known sections are an error; extension sections may repeat.
            if !id[0].eq_ignore_ascii_case(&b'X') {
                return Err(IceError::DuplicateSection(id));
            }
        }
        seen.push(id);
        let payload = get_bytes(bytes, &mut at, len)?.to_vec();
        let computed = crc32(&payload);
        if computed != stored_crc {
            return Err(IceError::CrcMismatch {
                id,
                stored: stored_crc,
                computed,
            });
        }
        match &id {
            b"PAL1" => {
                if payload.len() != 1024 {
                    return Err(IceError::BadSection {
                        id,
                        len: payload.len(),
                    });
                }
                let mut entries = [Rgba::TRANSPARENT; 256];
                for (i, e) in entries.iter_mut().enumerate() {
                    let o = i * 4;
                    *e = Rgba::new(payload[o], payload[o + 1], payload[o + 2], payload[o + 3]);
                }
                doc.palette = Palette::from_entries(entries);
            }
            b"MDL1" => {
                let mut c = Cursor { b: &payload, at: 0 };
                let count = c.u32()? as usize;
                if count > 4096 {
                    return Err(IceError::BadSection { id, len: count });
                }
                doc.models.clear();
                for _ in 0..count {
                    let size = [c.u32()?, c.u32()?, c.u32()?];
                    let n = c.u32()? as usize;
                    let mut model = Model::new(size)?;
                    for _ in 0..n {
                        let v = c.bytes(4)?;
                        model.set(v[0] as u32, v[1] as u32, v[2] as u32, v[3])?;
                    }
                    doc.models.push(model);
                }
            }
            b"MAT1" => {
                let mut c = Cursor { b: &payload, at: 0 };
                let count = c.u32()? as usize;
                doc.materials.clear();
                for _ in 0..count {
                    let reclen = c.u32()? as usize;
                    let rec_start = c.at;
                    let idb = c.bytes(2)?;
                    let mid = u16::from_le_bytes(idb.try_into().unwrap());
                    let props = decode_dict(&payload, &mut c.at)?;
                    if c.at - rec_start != reclen {
                        return Err(IceError::BadSection { id, len: reclen });
                    }
                    doc.materials.push(Material { id: mid, props });
                }
            }
            b"RAW1" => {
                let mut c = Cursor { b: &payload, at: 0 };
                let count = c.u32()? as usize;
                doc.raw_chunks.clear();
                for _ in 0..count {
                    let idb = c.bytes(4)?.to_vec();
                    let clen = c.u32()? as usize;
                    let content = c.bytes(clen)?.to_vec();
                    let chlen = c.u32()? as usize;
                    let children = c.bytes(chlen)?.to_vec();
                    doc.raw_chunks.push(RawChunk {
                        id: idb.try_into().unwrap(),
                        content,
                        children,
                    });
                }
            }
            b"IMP1" => {
                if payload.len() != 256 {
                    return Err(IceError::BadSection {
                        id,
                        len: payload.len(),
                    });
                }
                doc.imap = Some(payload);
            }
            b"NOTE" => {
                let mut c = Cursor { b: &payload, at: 0 };
                let count = c.u32()? as usize;
                doc.notes.clear();
                for _ in 0..count {
                    let len = c.u32()? as usize;
                    let s = c.bytes(len)?;
                    doc.notes.push(String::from_utf8_lossy(s).into_owned());
                }
            }
            b"ARG1" => {
                let mut c = Cursor { b: &payload, at: 0 };
                doc.xs_args = decode_dict(&payload, &mut c.at)?;
            }
            b"META" => {
                if payload.len() != 8 {
                    return Err(IceError::BadSection {
                        id,
                        len: payload.len(),
                    });
                }
                doc.revision = u64::from_le_bytes(payload.try_into().unwrap());
            }
            _ => {
                warnings.push(format!(
                    "unknown section {:?} preserved",
                    String::from_utf8_lossy(&id)
                ));
                extra_sections.push((id, payload));
            }
        }
    }
    Ok(IceDocument {
        document: doc,
        extra_sections,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_document() {
        let mut doc = Document::default();
        let mut m = Model::new([3, 2, 4]).unwrap();
        m.set(2, 1, 3, 200).unwrap();
        doc.models.push(m);
        doc.palette.set(200, Rgba::new(1, 2, 3, 4));
        doc.notes = vec!["hello".into()];
        let ice = IceDocument {
            document: doc.clone(),
            extra_sections: vec![],
            warnings: vec![],
        };
        let bytes = write_ice(&ice);
        let back = read_ice(&bytes).unwrap();
        assert_eq!(back.document, doc);
    }

    #[test]
    fn crc_detects_corruption() {
        let ice = IceDocument {
            document: Document::default(),
            extra_sections: vec![],
            warnings: vec![],
        };
        let mut bytes = write_ice(&ice);
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        assert!(read_ice(&bytes).is_err());
    }
}
