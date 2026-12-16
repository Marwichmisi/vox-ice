//! `.vox` reader/writer (MagicaVoxel format, versions 150 and 200).
//!
//! Spec sources: public `ephtracy/voxel-model` specifications (MIT) plus
//! byte-exact analysis of the 12 samples shipped with 0.99.7.1
//! (`docs/reverse/02-formats-vox.md`). Semantics we model: `SIZE`, `XYZI`,
//! `RGBA` (shifted-by-one palette), `MATL`, `NOTE`, `IMAP` (preserved).
//! Everything else (`nTRN/nGRP/nSHP/LAYR/rOBJ/rCAM/PACK/META`, unknown
//! chunks) is preserved verbatim in `Document::raw_chunks`.

use vox_core::{Document, Model, Palette, RawChunk};

use crate::dict::{encode_dict, parse_dict, DictError};
use crate::{MAX_INPUT_BYTES, MAX_MODELS};

#[derive(Debug, thiserror::Error)]
pub enum VoxError {
    #[error("input too large: {0} bytes (cap {MAX_INPUT_BYTES})")]
    TooLarge(usize),
    #[error("bad magic: expected \"VOX \"")]
    BadMagic,
    #[error("unsupported .vox version {0} (expected 150 or 200)")]
    UnsupportedVersion(u32),
    #[error("truncated at offset {0}")]
    Truncated(usize),
    #[error(
        "chunk {id:?} at offset {offset} has invalid sizes content={content} children={children}"
    )]
    BadChunk {
        id: [u8; 4],
        offset: usize,
        content: i32,
        children: i32,
    },
    #[error("too many models (cap {MAX_MODELS})")]
    TooManyModels,
    #[error("XYZI without preceding SIZE")]
    OrphanXyzi,
    #[error("RGBA chunk must be 1024 bytes, got {0}")]
    BadRgba(usize),
    #[error("IMAP chunk must be 256 bytes, got {0}")]
    BadImap(usize),
    #[error("dict error: {0}")]
    Dict(#[from] DictError),
    #[error("core model error: {0}")]
    Model(#[from] vox_core::model::ModelError),
}

/// Result of a successful parse: the document plus non-fatal findings.
pub struct ParseReport {
    pub document: Document,
    pub warnings: Vec<String>,
    pub version: u32,
}

fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}
fn i32le(b: &[u8]) -> i32 {
    i32::from_le_bytes(b[..4].try_into().unwrap())
}

/// Parse a whole `.vox` file from memory. Bounded; see crate docs.
pub fn parse_vox(bytes: &[u8]) -> Result<ParseReport, VoxError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(VoxError::TooLarge(bytes.len()));
    }
    if bytes.len() < 20 || &bytes[0..4] != b"VOX " {
        return Err(VoxError::BadMagic);
    }
    let version = u32le(&bytes[4..8]);
    if version != 150 && version != 200 {
        return Err(VoxError::UnsupportedVersion(version));
    }
    // Root MAIN chunk.
    if &bytes[8..12] != b"MAIN" {
        return Err(VoxError::BadMagic);
    }
    let main_content = i32le(&bytes[12..16]) as usize;
    let main_children = i32le(&bytes[16..20]) as usize;
    let region_start = 20usize;
    let region_end = region_start
        .checked_add(main_content)
        .and_then(|e| e.checked_add(main_children))
        .ok_or(VoxError::Truncated(bytes.len()))?;
    if region_end > bytes.len() {
        return Err(VoxError::Truncated(region_end));
    }

    let mut doc = Document::default();
    let mut warnings = Vec::new();
    let mut pending_size: Option<[u32; 3]> = None;
    let mut saw_rgba = false;

    let mut off = region_start;
    while off < region_end {
        if off + 12 > region_end {
            return Err(VoxError::Truncated(off));
        }
        let id: [u8; 4] = bytes[off..off + 4].try_into().unwrap();
        let csize = i32le(&bytes[off + 4..off + 8]);
        let chsize = i32le(&bytes[off + 8..off + 12]);
        if csize < 0 || chsize < 0 {
            return Err(VoxError::BadChunk {
                id,
                offset: off,
                content: csize,
                children: chsize,
            });
        }
        let content_start = off + 12;
        let content_end = content_start
            .checked_add(csize as usize)
            .ok_or(VoxError::Truncated(off))?;
        let chunk_end = content_end
            .checked_add(chsize as usize)
            .ok_or(VoxError::Truncated(off))?;
        if chunk_end > region_end {
            return Err(VoxError::Truncated(chunk_end));
        }
        let content = &bytes[content_start..content_end];
        let children = &bytes[content_end..chunk_end];

        match &id {
            b"SIZE" => {
                if content.len() != 12 {
                    return Err(VoxError::Truncated(content_start));
                }
                pending_size = Some([
                    u32le(&content[0..4]),
                    u32le(&content[4..8]),
                    u32le(&content[8..12]),
                ]);
            }
            b"XYZI" => {
                let size = pending_size.take().ok_or(VoxError::OrphanXyzi)?;
                if doc.models.len() >= MAX_MODELS {
                    return Err(VoxError::TooManyModels);
                }
                let mut model = Model::new(size)?;
                if content.len() < 4 {
                    return Err(VoxError::Truncated(content_start));
                }
                let n = u32le(&content[0..4]) as usize;
                if content.len() != 4 + n * 4 {
                    return Err(VoxError::Truncated(content_start));
                }
                let volume = (size[0] as u64) * (size[1] as u64) * (size[2] as u64);
                if n as u64 > volume {
                    return Err(VoxError::Truncated(content_start));
                }
                for i in 0..n {
                    let o = 4 + i * 4;
                    let (x, y, z, idx) =
                        (content[o], content[o + 1], content[o + 2], content[o + 3]);
                    model.set(x as u32, y as u32, z as u32, idx)?;
                }
                doc.models.push(model);
            }
            b"RGBA" => {
                if content.len() != 1024 {
                    return Err(VoxError::BadRgba(content.len()));
                }
                doc.palette = Palette::from_vox_rgba_chunk(content)
                    .ok_or(VoxError::BadRgba(content.len()))?;
                saw_rgba = true;
            }
            b"MATL" => {
                if content.len() < 4 {
                    return Err(VoxError::Truncated(content_start));
                }
                let idv = i32le(&content[0..4]);
                let mut at = 4usize;
                let props = parse_dict(content, &mut at)?;
                if (1..=256).contains(&idv) {
                    let slot = &mut doc.materials[(idv - 1) as usize];
                    slot.id = idv as u16;
                    slot.props = props;
                } else {
                    warnings.push(format!(
                        "MATL id {idv} out of 1..=256 preserved as raw chunk"
                    ));
                    doc.raw_chunks.push(raw(&id, content, children));
                }
            }
            b"IMAP" => {
                if content.len() != 256 {
                    return Err(VoxError::BadImap(content.len()));
                }
                doc.imap = Some(content.to_vec());
                warnings.push(
                    "IMAP present: preserved verbatim (remap semantics unresolved — see audit §02)"
                        .into(),
                );
            }
            b"NOTE" => {
                let notes = parse_notes(content)?;
                // Artefact of the original writer: the first stored string is
                // the literal chunk id "NOTE" in all 12 samples. Normalize it
                // away (documented) instead of reproducing the bug on write.
                let mut notes = if notes.first().map(|s| s.as_str()) == Some("NOTE") {
                    warnings.push(
                        "NOTE artefact: dropped leading literal \"NOTE\" writer artefact".into(),
                    );
                    notes.into_iter().skip(1).collect::<Vec<String>>()
                } else {
                    notes
                };
                // Normalize to the format's fixed 32 note lines so a
                // read->write->read cycle is stable (artefact removal
                // would otherwise shrink 32 -> 31 entries).
                notes.truncate(32);
                while notes.len() < 32 {
                    notes.push(String::new());
                }
                doc.notes = notes;
            }
            _ => {
                doc.raw_chunks.push(raw(&id, content, children));
            }
        }
        off = chunk_end;
    }

    if !saw_rgba {
        warnings.push("no RGBA chunk: palette left as defaults".into());
    }
    if pending_size.is_some() {
        warnings.push("trailing SIZE without XYZI ignored".into());
    }
    Ok(ParseReport {
        document: doc,
        warnings,
        version,
    })
}

fn raw(id: &[u8; 4], content: &[u8], children: &[u8]) -> RawChunk {
    RawChunk {
        id: *id,
        content: content.to_vec(),
        children: children.to_vec(),
    }
}

fn parse_notes(content: &[u8]) -> Result<Vec<String>, VoxError> {
    let mut at = 0usize;
    let read_count = |at: &mut usize| -> Result<u32, VoxError> {
        let s = content.get(*at..*at + 4).ok_or(VoxError::Truncated(*at))?;
        *at += 4;
        Ok(u32le(s))
    };
    let count = read_count(&mut at)?;
    if count > 4096 {
        return Err(VoxError::Truncated(at));
    }
    let mut notes = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let len = read_count(&mut at)? as usize;
        let s = content.get(at..at + len).ok_or(VoxError::Truncated(at))?;
        at += len;
        notes.push(String::from_utf8_lossy(s).into_owned());
    }
    Ok(notes)
}

fn chunk_bytes(id: &[u8; 4], content: &[u8], children: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + content.len() + children.len());
    out.extend_from_slice(id);
    out.extend_from_slice(&(content.len() as i32).to_le_bytes());
    out.extend_from_slice(&(children.len() as i32).to_le_bytes());
    out.extend_from_slice(content);
    out.extend_from_slice(children);
    out
}

/// Serialize a document as `.vox` version 200, in the chunk order observed
/// in the samples: models → graph/layer raw chunks → `RGBA` → `IMAP` →
/// `MATL`×256 → render raw chunks → `NOTE`.
pub fn write_vox(doc: &Document) -> Vec<u8> {
    let mut body: Vec<u8> = Vec::new();
    for model in &doc.models {
        let [sx, sy, sz] = model.size();
        let mut size = Vec::with_capacity(12);
        for d in [sx, sy, sz] {
            size.extend_from_slice(&d.to_le_bytes());
        }
        body.extend(chunk_bytes(b"SIZE", &size, &[]));

        let mut xyzi = Vec::new();
        let voxels: Vec<_> = model.voxels().collect();
        xyzi.extend_from_slice(&(voxels.len() as u32).to_le_bytes());
        for v in voxels {
            xyzi.extend_from_slice(&[v.x, v.y, v.z, v.index]);
        }
        body.extend(chunk_bytes(b"XYZI", &xyzi, &[]));
    }

    let is_render = |id: &[u8; 4]| id == b"rOBJ" || id == b"rCAM";
    for c in doc.raw_chunks.iter().filter(|c| !is_render(&c.id)) {
        body.extend(chunk_bytes(&c.id, &c.content, &c.children));
    }

    body.extend(chunk_bytes(b"RGBA", &doc.palette.to_vox_rgba_chunk(), &[]));

    if let Some(imap) = &doc.imap {
        if imap.len() == 256 {
            body.extend(chunk_bytes(b"IMAP", imap, &[]));
        }
    }

    for m in &doc.materials {
        let mut content = Vec::new();
        content.extend_from_slice(&(m.id as i32).to_le_bytes());
        content.extend_from_slice(&encode_dict(&m.props));
        body.extend(chunk_bytes(b"MATL", &content, &[]));
    }

    for c in doc.raw_chunks.iter().filter(|c| is_render(&c.id)) {
        body.extend(chunk_bytes(&c.id, &c.content, &c.children));
    }

    // NOTE: 32 lines; pad with empties (parity with comment.ui's 32 fields).
    let mut note_content = Vec::new();
    let count = 32u32;
    note_content.extend_from_slice(&count.to_le_bytes());
    for i in 0..32 {
        let s = doc.notes.get(i as usize).map(|s| s.as_str()).unwrap_or("");
        note_content.extend_from_slice(&(s.len() as u32).to_le_bytes());
        note_content.extend_from_slice(s.as_bytes());
    }
    body.extend(chunk_bytes(b"NOTE", &note_content, &[]));

    let mut out = Vec::with_capacity(20 + body.len());
    out.extend_from_slice(b"VOX ");
    out.extend_from_slice(&200u32.to_le_bytes());
    out.extend_from_slice(b"MAIN");
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&(body.len() as i32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_parse_minimal() {
        let mut doc = Document::default();
        let mut m = Model::new([2, 2, 2]).unwrap();
        m.set(0, 0, 0, 5).unwrap();
        m.set(1, 1, 1, 255).unwrap();
        doc.models.push(m);
        doc.palette.set(5, vox_core::Rgba::new(9, 8, 7, 255));
        let bytes = write_vox(&doc);
        let report = parse_vox(&bytes).unwrap();
        assert_eq!(report.document.models.len(), 1);
        assert_eq!(report.document.voxel_total(), 2);
        assert_eq!(report.document.models[0].get(1, 1, 1).unwrap(), 255);
        assert_eq!(
            report.document.palette.get(5),
            vox_core::Rgba::new(9, 8, 7, 255)
        );
        assert_eq!(report.version, 200);
    }

    #[test]
    fn accepts_version_150_header() {
        // The public spec documents version 150; shipped samples are 200.
        // Patching the version field of a v200 file must still parse
        // (same chunk layout), proving multi-generation tolerance.
        let mut doc = Document::default();
        let mut m = Model::new([2, 2, 2]).unwrap();
        m.set(0, 0, 0, 4).unwrap();
        doc.models.push(m);
        let mut bytes = write_vox(&doc);
        bytes[4..8].copy_from_slice(&150u32.to_le_bytes());
        let report = parse_vox(&bytes).unwrap();
        assert_eq!(report.version, 150);
        assert_eq!(report.document.voxel_total(), 1);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_vox(b"NOPE").is_err());
        assert!(parse_vox(&[0u8; 3]).is_err());
    }
}
