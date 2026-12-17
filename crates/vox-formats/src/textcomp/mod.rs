//! Text components (`i_comp`/`o_comp`): byte-exact reference format
//! recovered by REA (report 13, `docs/reverse/13-rea-textcomp.md`).
//!
//! Writer emits blocks `kind : {\n    key = 'value'\n}\n` (bare
//! `'key'` when the value is empty; values raw and unescaped; C
//! `%g`/`%f` float formatting). Reader is the EPH lexer superset:
//! free whitespace, `//`/`/*…*/` comments (`#` is an error),
//! `:`/`=` interchangeable, duplicates last-wins, unknown keys
//! ignored, `_id` required for mtl/camera blocks.
//!
//! Documented divergences: unknown export kinds return an error
//! here (the reference silently writes an empty file); render
//! sub-dict key↔rOBJ translation is by key-set partition ([U] in
//! the report — the reference source is a typed settings struct
//! vox-ice does not model); camera keys beyond the documented set
//! are preserved raw rather than recomputed.

mod fields;
mod lex;

use lex::{parse_statements, Elem};
use vox_core::{Document, RawChunk};

pub use fields::{fmt_f, fmt_g};

#[derive(Debug, thiserror::Error)]
pub enum TextCompError {
    #[error("malformed component: {0}")]
    Malformed(String),
    #[error("unknown component kind '{0}' (expected mtl|render|camera|note|arg)")]
    UnknownKind(String),
}

type Dict = Vec<(String, String)>;

// ---------- writer ----------

fn render_blocks(blocks: &[(String, Dict)]) -> String {
    let mut out = String::new();
    for (header, dict) in blocks {
        if dict.is_empty() {
            continue;
        }
        out.push_str(&format!("{header} : {{\n"));
        for (k, v) in dict {
            if v.is_empty() {
                out.push_str(&format!("    '{k}'\n"));
            } else {
                out.push_str(&format!("    {k} = '{v}'\n"));
            }
        }
        out.push_str("}\n");
    }
    out
}

fn prop<'a>(props: &'a [(String, String)], key: &str) -> Option<&'a str> {
    props
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn fmt_float_or_raw(raw: &str) -> String {
    fields::parse_float_value(raw)
        .map(fields::fmt_g)
        .unwrap_or_else(|| raw.to_string())
}

fn fmt_vec3_or_raw(raw: &str) -> String {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.len() == 3 && parts.iter().all(|p| p.parse::<f64>().is_ok()) {
        parts
            .iter()
            .map(|p| fields::fmt_g(p.parse::<f64>().unwrap()))
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        raw.to_string()
    }
}

fn mtl_dict(props: &[(String, String)], id: u16) -> Dict {
    let mut dict: Dict = vec![("_id".into(), id.to_string())];
    if let Some(t) = prop(props, "_type") {
        if t != "_diffuse" {
            dict.push(("_type".into(), t.to_string()));
        }
    }
    // Media: name index != 0 gates both keys (report §2.3).
    let media_idx = prop(props, "_media_type")
        .and_then(|n| fields::MTL_MEDIA.iter().position(|m| *m == n))
        .or_else(|| {
            prop(props, "_media")
                .and_then(fields::parse_int_value)
                .filter(|&i| (0..4).contains(&i))
                .map(|i| i as usize)
        });
    if let Some(idx) = media_idx {
        if idx != 0 {
            dict.push(("_media_type".into(), fields::MTL_MEDIA[idx].into()));
            dict.push(("_media".into(), idx.to_string()));
        }
    }
    for key in fields::MTL_FLOAT_KEYS {
        if let Some(raw) = prop(props, key) {
            let v = fields::parse_float_value(raw);
            let is_default = v
                .map(|x| x == fields::mtl_float_default(key))
                .unwrap_or(false);
            if !is_default {
                dict.push((key.into(), fmt_float_or_raw(raw)));
            }
        }
    }
    dict
}

fn chunk_dict_pairs(chunk: &RawChunk) -> Dict {
    let at = if &chunk.id == b"rCAM" { 4 } else { 0 };
    let mut cur = Cursor {
        b: &chunk.content,
        at,
    };
    cur.dict().unwrap_or_default()
}

fn apply_dict_to_chunk(chunk: &mut RawChunk, dict: &[(String, String)]) {
    let start = if &chunk.id == b"rCAM" { 4 } else { 0 };
    let mut pairs = chunk_dict_pairs(chunk);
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

fn set_prop(dict: &mut Dict, key: &str, value: &str) {
    if let Some(slot) = dict.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value.to_string();
    } else {
        dict.push((key.to_string(), value.to_string()));
    }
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
    fn dict(&mut self) -> Result<Dict, ()> {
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

/// Serialize one component kind of `doc` (exact lowercase kind
/// only, matching the reference verbatim-export dispatch).
pub fn export_component(doc: &Document, kind: &str) -> Result<String, TextCompError> {
    let blocks: Vec<(String, Dict)> = match kind {
        "mtl" => (1..=256u16)
            .map(|i| {
                (
                    "mtl".into(),
                    mtl_dict(&doc.materials[(i - 1) as usize].props, i),
                )
            })
            .collect(),
        "render" => {
            let mut flat: Dict = Vec::new();
            for c in doc.raw_chunks.iter().filter(|c| &c.id == b"rOBJ") {
                flat.extend(chunk_dict_pairs(c));
            }
            fields::RENDER_SUBDICTS
                .iter()
                .map(|(ty, keys)| {
                    let mut d: Dict = vec![("_type".into(), ty.to_string())];
                    for k in *keys {
                        if let Some(v) = prop(&flat, k) {
                            d.push((k.to_string(), v.to_string()));
                        }
                    }
                    ("render".into(), d)
                })
                .collect()
        }
        "camera" => doc
            .raw_chunks
            .iter()
            .filter(|c| &c.id == b"rCAM")
            .map(|c| {
                let slot = if c.content.len() >= 4 {
                    i32::from_le_bytes(c.content[0..4].try_into().unwrap())
                } else {
                    0
                };
                let pairs = chunk_dict_pairs(c);
                let mut d: Dict = vec![("_id".into(), slot.to_string())];
                if let Some(mode_raw) = prop(&pairs, "_mode") {
                    let mapped = fields::parse_int_value(mode_raw)
                        .and_then(|i| fields::CAMERA_MODES.get(i as usize).map(|s| s.to_string()))
                        .unwrap_or_else(|| mode_raw.to_string());
                    d.push(("_mode".into(), mapped));
                }
                for key in ["_focus", "_angle"] {
                    if let Some(v) = prop(&pairs, key) {
                        d.push((key.into(), fmt_vec3_or_raw(v)));
                    }
                }
                for key in ["_radius", "_frustum", "_fov"] {
                    if let Some(v) = prop(&pairs, key) {
                        d.push((key.into(), fmt_float_or_raw(v)));
                    }
                }
                ("camera".into(), d)
            })
            .collect(),
        "note" => {
            let last = doc.notes.iter().rposition(|n| !n.is_empty());
            match last {
                Some(end) => vec![(
                    "note".into(),
                    doc.notes[..=end]
                        .iter()
                        .map(|n| (n.clone(), String::new()))
                        .collect(),
                )],
                None => Vec::new(),
            }
        }
        "arg" => {
            if doc.xs_args.is_empty() {
                Vec::new()
            } else {
                vec![(
                    "arg".into(),
                    doc.xs_args
                        .iter()
                        .map(|(_, v)| {
                            (
                                fields::parse_float_value(v)
                                    .map(fields::fmt_f)
                                    .unwrap_or_else(|| "0.000000".into()),
                                String::new(),
                            )
                        })
                        .collect(),
                )]
            }
        }
        other => return Err(TextCompError::UnknownKind(other.to_string())),
    };
    Ok(render_blocks(&blocks))
}

/// Re-export of the EPH lexer entry point for reuse/testing.
pub fn parse_dict(text: &str) -> Result<Dict, TextCompError> {
    // Retained for API compatibility: parses a single block's
    // entries. Prefer parse_blocks for component files.
    let blocks = parse_blocks(text)?;
    if blocks.len() == 1 {
        Ok(blocks.into_iter().next().unwrap().1)
    } else {
        Err(TextCompError::Malformed(
            "expected exactly one block".into(),
        ))
    }
}

/// Parse component text into `(header, entries)` blocks in order.
pub fn parse_blocks(text: &str) -> Result<Vec<(String, Dict)>, TextCompError> {
    let stmts = parse_statements(text).map_err(TextCompError::Malformed)?;
    let mut out = Vec::new();
    for stmt in &stmts {
        if stmt.len() >= 2 {
            if let Some(list) = stmt[1].as_list() {
                let header = stmt[0].text();
                out.push((header, fold_entries(list)));
                continue;
            }
        }
        // Non-block top-level statement: surface as a bare entry
        // under an empty header (note/arg positional fallback).
        out.push((String::new(), fold_stmt(stmt)));
    }
    Ok(out)
}

fn fold_stmt(stmt: &[Elem]) -> Dict {
    let mut d = Vec::new();
    if let Some(first) = stmt.first() {
        let key = first.text();
        let value = stmt.get(1).map(|e| e.text()).unwrap_or_default();
        d.push((key, value));
    }
    d
}

fn fold_entries(list: &[Vec<Elem>]) -> Dict {
    let mut dict: Dict = Vec::new();
    for stmt in list {
        for (k, v) in fold_stmt(stmt) {
            set_prop(&mut dict, &k, &v); // last duplicate wins
        }
    }
    dict
}

fn matching_blocks<'a>(blocks: &'a [(String, Dict)], kind: &str) -> Vec<&'a Dict> {
    blocks
        .iter()
        .filter(|(h, _)| h.eq_ignore_ascii_case(kind))
        .map(|(_, d)| d)
        .collect()
}

fn bare_pairs(blocks: &[(String, Dict)], kind: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (header, dict) in blocks {
        if header.eq_ignore_ascii_case(kind) || header.is_empty() {
            for (k, _) in dict {
                out.push(k.clone());
            }
        }
    }
    out
}

/// Apply a text component to `doc`. Kind is lowercased first
/// (reference Import slot9), so `MTL` works here.
pub fn import_component(doc: &mut Document, kind: &str, text: &str) -> Result<(), TextCompError> {
    let kind_lc = kind.to_ascii_lowercase();
    match kind_lc.as_str() {
        "mtl" | "render" | "camera" | "note" | "arg" => {}
        other => return Err(TextCompError::UnknownKind(other.to_string())),
    }
    let blocks = parse_blocks(text)?;
    match kind_lc.as_str() {
        "mtl" => {
            for dict in matching_blocks(&blocks, "mtl") {
                let Some(id) = prop(dict, "_id").and_then(fields::parse_int_value) else {
                    continue;
                };
                if !(1..=256).contains(&id) {
                    continue;
                }
                // Reset to defaults first (no merge), then apply
                // recognized keys (unknown keys ignored).
                let mat = &mut doc.materials[(id - 1) as usize];
                mat.props.clear();
                for (k, v) in dict {
                    if k == "_id" {
                        continue;
                    }
                    let store_key = if k == "_trans" { "_alpha" } else { k.as_str() };
                    let recognized = k == "_type"
                        || k == "_media_type"
                        || k == "_media"
                        || fields::MTL_FLOAT_KEYS.contains(&k.as_str())
                        || k == "_trans"
                        || matches!(
                            k.as_str(),
                            "_weight" | "_spec" | "_att" | "_spec_p" | "_g0" | "_g1" | "_gw"
                        );
                    if recognized {
                        set_prop(&mut mat.props, store_key, v);
                    }
                }
            }
        }
        "render" => {
            if !doc.raw_chunks.iter().any(|c| &c.id == b"rOBJ") {
                doc.raw_chunks.push(RawChunk {
                    id: *b"rOBJ",
                    content: {
                        let mut c = Vec::new();
                        c.extend_from_slice(&0i32.to_le_bytes());
                        c
                    },
                    children: Vec::new(),
                });
            }
            for dict in matching_blocks(&blocks, "render") {
                let Some(ty) = prop(dict, "_type") else {
                    continue;
                };
                if !fields::RENDER_SUBDICTS.iter().any(|(t, _)| *t == ty) {
                    continue;
                }
                let mut updates: Dict =
                    dict.iter().filter(|(k, _)| k != "_type").cloned().collect();
                // Documented clamps: _bounce ranges and _env mode.
                if ty == "_bounce" {
                    for (k, v) in updates.iter_mut() {
                        match k.as_str() {
                            "_diffuse" => {
                                if let Some(i) = fields::parse_int_value(v) {
                                    *v = i.clamp(0, 15).to_string();
                                }
                            }
                            "_specular" | "_scatter" => {
                                if let Some(i) = fields::parse_int_value(v) {
                                    *v = i.clamp(5, 15).to_string();
                                }
                            }
                            "_energy" => {
                                if let Some(f) = fields::parse_float_value(v) {
                                    if !(1.0..=5000.0).contains(&f) {
                                        *v = "1".into();
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                if ty == "_env" {
                    for (k, v) in updates.iter_mut() {
                        if k == "_mode" {
                            if let Some(i) = fields::parse_int_value(v) {
                                *v = i.clamp(0, 2).to_string();
                            }
                        }
                    }
                }
                for chunk in doc.raw_chunks.iter_mut().filter(|c| &c.id == b"rOBJ") {
                    apply_dict_to_chunk(chunk, &updates);
                }
            }
        }
        "camera" => {
            for dict in matching_blocks(&blocks, "camera") {
                let Some(id) = prop(dict, "_id").and_then(fields::parse_int_value) else {
                    continue;
                };
                let mut updates: Dict = Vec::new();
                for (k, v) in dict {
                    if k == "_id" {
                        continue;
                    }
                    if k == "_mode" {
                        // Unmatched mode name: not applied (reference
                        // stores the -1 sentinel and skips the apply).
                        if let Some(code) = fields::CAMERA_MODES
                            .iter()
                            .position(|m| m.eq_ignore_ascii_case(v))
                        {
                            updates.push((k.clone(), code.to_string()));
                        }
                    } else {
                        updates.push((k.clone(), v.clone()));
                    }
                }
                for chunk in doc.raw_chunks.iter_mut().filter(|c| &c.id == b"rCAM") {
                    let slot = if chunk.content.len() >= 4 {
                        i32::from_le_bytes(chunk.content[0..4].try_into().unwrap())
                    } else {
                        0
                    };
                    if slot as i64 == id {
                        apply_dict_to_chunk(chunk, &updates);
                    }
                }
            }
        }
        "note" => {
            let pairs = bare_pairs(&blocks, "note");
            for (i, note) in doc.notes.iter_mut().enumerate() {
                *note = pairs.get(i).cloned().unwrap_or_default();
            }
        }
        "arg" => {
            let pairs = bare_pairs(&blocks, "arg");
            for (i, entry) in doc.xs_args.iter_mut().enumerate() {
                let v = pairs
                    .get(i)
                    .and_then(|s| fields::parse_float_value(s))
                    .unwrap_or(0.0);
                entry.1 = fields::fmt_f(v);
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
