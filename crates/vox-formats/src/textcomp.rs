//! Text components (`i_comp`/`o_comp`): palette/material/render/camera/
//! note/arg settings exchanged as plain text.
//!
//! The reference documents these IO panels (0.99.5) but not the exact
//! text layout or extensions (audit §02, unknown). Vox Ice defines a
//! simple, documented line format here (see `docs/formats/components.md`
//! in the repo): one `key = value` pair per line, `#` comments, keys
//! are dotted paths (`mat.164._type`, `render._env._mode`,
//! `camera.0._fov`, `note.0`, `arg.m_radius`). Values are the raw rest
//! of the line (trimmed), matching the DICT string values of `.vox`.

use vox_core::{Document, RawChunk};

pub type Dict = Vec<(String, String)>;

#[derive(Debug, thiserror::Error)]
pub enum TextCompError {
    #[error("malformed component line {line}: {text}")]
    Malformed { line: usize, text: String },
    #[error("unknown component kind '{0}' (expected mtl|render|camera|note|arg)")]
    UnknownKind(String),
}

pub fn render_dict(dict: &Dict) -> String {
    let mut out = String::from("# Vox Ice text component\n");
    for (k, v) in dict {
        out.push_str(&format!("{k} = {v}\n"));
    }
    out
}

pub fn parse_dict(text: &str) -> Result<Dict, TextCompError> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(TextCompError::Malformed {
                line: i + 1,
                text: raw.to_string(),
            });
        };
        out.push((k.trim().to_string(), v.trim().to_string()));
    }
    Ok(out)
}

fn set_prop(dict: &mut Dict, key: &str, value: &str) {
    if let Some(slot) = dict.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value.to_string();
    } else {
        dict.push((key.to_string(), value.to_string()));
    }
}

/// Serialize one component kind of `doc` to text DICT form.
pub fn export_component(doc: &Document, kind: &str) -> Result<String, TextCompError> {
    let mut dict: Dict = Vec::new();
    match kind {
        "mtl" => {
            for m in &doc.materials {
                for (k, v) in &m.props {
                    dict.push((format!("mat.{}.{}", m.id, k), v.clone()));
                }
            }
        }
        "render" => {
            for c in doc.raw_chunks.iter().filter(|c| &c.id == b"rOBJ") {
                push_chunk_dict(&c.content, false, &mut dict);
            }
        }
        "camera" => {
            for c in doc.raw_chunks.iter().filter(|c| &c.id == b"rCAM") {
                push_chunk_dict(&c.content, true, &mut dict);
            }
        }
        "note" => {
            for (i, note) in doc.notes.iter().enumerate() {
                dict.push((format!("note.{i}"), note.clone()));
            }
        }
        "arg" => {
            for (k, v) in &doc.xs_args {
                dict.push((format!("arg.{k}"), v.clone()));
            }
        }
        other => return Err(TextCompError::UnknownKind(other.to_string())),
    }
    Ok(render_dict(&dict))
}

/// Apply a text component to `doc` (materials, notes, xs args, or the
/// `rOBJ`/`rCAM` raw chunk dicts whose `_type`/slot matches).
pub fn import_component(doc: &mut Document, kind: &str, text: &str) -> Result<(), TextCompError> {
    let dict = parse_dict(text)?;
    match kind {
        "mtl" => {
            for (key, value) in &dict {
                let Some(rest) = key.strip_prefix("mat.") else {
                    continue;
                };
                let Some((id_s, prop)) = rest.split_once('.') else {
                    continue;
                };
                let Ok(id) = id_s.parse::<usize>() else {
                    continue;
                };
                if (1..=256).contains(&id) {
                    set_prop(&mut doc.materials[id - 1].props, prop, value);
                }
            }
        }
        "note" => {
            for (key, value) in &dict {
                let Some(idx) = key
                    .strip_prefix("note.")
                    .and_then(|s| s.parse::<usize>().ok())
                else {
                    continue;
                };
                if idx >= doc.notes.len() {
                    doc.notes.resize(idx + 1, String::new());
                }
                doc.notes[idx] = value.clone();
            }
        }
        "arg" => {
            doc.xs_args = dict
                .iter()
                .filter_map(|(k, v)| {
                    k.strip_prefix("arg.")
                        .map(|name| (name.to_string(), v.clone()))
                })
                .collect();
        }
        "render" | "camera" => {
            let chunk_id: &[u8; 4] = if kind == "render" { b"rOBJ" } else { b"rCAM" };
            for chunk in doc.raw_chunks.iter_mut().filter(|c| &c.id == chunk_id) {
                apply_dict_to_chunk(chunk, &dict);
            }
        }
        other => return Err(TextCompError::UnknownKind(other.to_string())),
    }
    Ok(())
}

fn push_chunk_dict(content: &[u8], is_cam: bool, dict: &mut Dict) {
    // rOBJ content is a bare DICT; rCAM carries an i32 slot id first.
    let at = if is_cam { 4 } else { 0 };
    if content.len() < at {
        return;
    }
    let mut cur = Cursor { b: content, at };
    let Ok(pairs) = cur.dict() else { return };
    for (k, v) in pairs {
        dict.push((k, v));
    }
}

fn apply_dict_to_chunk(chunk: &mut RawChunk, dict: &Dict) {
    let start = if &chunk.id == b"rCAM" { 4 } else { 0 };
    let mut cur = Cursor {
        b: &chunk.content,
        at: start,
    };
    let Ok(mut pairs) = cur.dict() else { return };
    for (k, v) in dict {
        set_prop(&mut pairs, k, v);
    }
    let mut content = Vec::new();
    if start == 4 {
        content.extend_from_slice(&chunk.content[0..4]);
    }
    content.extend_from_slice(&(pairs.len() as i32).to_le_bytes());
    for (k, v) in &pairs {
        content.extend_from_slice(&(k.len() as i32).to_le_bytes());
        content.extend_from_slice(k.as_bytes());
        content.extend_from_slice(&(v.len() as i32).to_le_bytes());
        content.extend_from_slice(v.as_bytes());
    }
    chunk.content = content;
}

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn i32(&mut self) -> Option<i32> {
        let s = self.b.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(i32::from_le_bytes(s.try_into().ok()?))
    }
    fn string(&mut self) -> Option<String> {
        let len = self.i32()? as usize;
        let s = self.b.get(self.at..self.at + len)?;
        self.at += len;
        Some(String::from_utf8_lossy(s).into_owned())
    }
    fn dict(&mut self) -> Result<Vec<(String, String)>, ()> {
        let n = self.i32().ok_or(())?;
        if !(0..=4096).contains(&n) {
            return Err(());
        }
        let mut out = Vec::new();
        for _ in 0..n {
            out.push((self.string().ok_or(())?, self.string().ok_or(())?));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::Model;

    #[test]
    fn component_round_trips() {
        let mut doc = Document::default();
        doc.models.push(Model::new([2, 2, 2]).unwrap());
        doc.notes = vec!["hello".into()];
        doc.xs_args = vec![("m_radius".into(), "5".into())];
        doc.materials[4].props = vec![
            ("_type".into(), "_metal".into()),
            ("_metal".into(), "0.5".into()),
        ];

        let mtl = export_component(&doc, "mtl").unwrap();
        assert!(mtl.contains("mat.5._type = _metal"));
        let mut other = Document::default();
        import_component(&mut other, "mtl", &mtl).unwrap();
        // Import merges into existing (default) props: our two keys land,
        // the exporter's full prop set is contained in the result.
        for want in &doc.materials[4].props {
            assert!(other.materials[4].props.contains(want), "missing {want:?}");
        }

        let note = export_component(&doc, "note").unwrap();
        let mut other = Document::default();
        import_component(&mut other, "note", &note).unwrap();
        assert_eq!(other.notes, doc.notes);

        let arg = export_component(&doc, "arg").unwrap();
        let mut other = Document::default();
        import_component(&mut other, "arg", &arg).unwrap();
        assert_eq!(other.xs_args, doc.xs_args);

        assert!(parse_dict("no equals here").is_err());
        assert!(export_component(&doc, "bogus").is_err());
    }

    fn chunk_dict(pairs: &[(&str, &str)], prefix: &[u8]) -> Vec<u8> {
        let mut c = Vec::new();
        c.extend_from_slice(prefix);
        c.extend_from_slice(&(pairs.len() as i32).to_le_bytes());
        for (k, v) in pairs {
            c.extend_from_slice(&(k.len() as i32).to_le_bytes());
            c.extend_from_slice(k.as_bytes());
            c.extend_from_slice(&(v.len() as i32).to_le_bytes());
            c.extend_from_slice(v.as_bytes());
        }
        c
    }

    #[test]
    fn render_and_camera_components_round_trip() {
        let mut doc = Document::default();
        doc.models.push(Model::new([2, 2, 2]).unwrap());
        doc.raw_chunks.push(vox_core::RawChunk {
            id: *b"rOBJ",
            children: Vec::new(),
            content: chunk_dict(&[("_env._mode", "1"), ("_bounces", "4")], &[]),
        });
        doc.raw_chunks.push(vox_core::RawChunk {
            id: *b"rCAM",
            children: Vec::new(),
            content: chunk_dict(&[("_fov", "50"), ("_name", "main")], &7i32.to_le_bytes()),
        });
        // Export contains the dict pairs from both chunks.
        let render = export_component(&doc, "render").unwrap();
        assert!(render.contains("_env._mode = 1"), "{render}");
        assert!(render.contains("_bounces = 4"), "{render}");
        let camera = export_component(&doc, "camera").unwrap();
        assert!(camera.contains("_fov = 50"), "{camera}");
        assert!(camera.contains("_name = main"), "{camera}");
        // Import into a doc whose chunks carry different values:
        // exported keys overwrite, unexported keys are preserved,
        // and the rCAM slot prefix survives byte-identically.
        let mut other = Document::default();
        other.raw_chunks.push(vox_core::RawChunk {
            id: *b"rOBJ",
            children: Vec::new(),
            content: chunk_dict(&[("_env._mode", "0"), ("_keep", "yes")], &[]),
        });
        other.raw_chunks.push(vox_core::RawChunk {
            id: *b"rCAM",
            children: Vec::new(),
            content: chunk_dict(&[("_fov", "90")], &7i32.to_le_bytes()),
        });
        import_component(&mut other, "render", &render).unwrap();
        let back = export_component(&other, "render").unwrap();
        assert!(back.contains("_env._mode = 1"), "{back}");
        assert!(
            back.contains("_keep = yes"),
            "unmentioned keys preserved: {back}"
        );
        import_component(&mut other, "camera", &camera).unwrap();
        let back_cam = export_component(&other, "camera").unwrap();
        assert!(back_cam.contains("_fov = 50"), "{back_cam}");
        assert!(back_cam.contains("_name = main"), "{back_cam}");
        let rcam = other.raw_chunks.iter().find(|c| &c.id == b"rCAM").unwrap();
        assert_eq!(
            &rcam.content[0..4],
            &7i32.to_le_bytes(),
            "slot prefix preserved"
        );
    }
}
