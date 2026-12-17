#![allow(clippy::field_reassign_with_default)]

use super::*;
use vox_core::Model;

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

fn doc_with_metal5() -> Document {
    let mut doc = Document::default();
    doc.models.push(Model::new([2, 2, 2]).unwrap());
    doc.materials[4].props = vec![
        ("_type".into(), "_metal".into()),
        ("_metal".into(), "0.5".into()),
    ];
    doc
}

#[test]
fn fmt_g_matches_c_printf() {
    assert_eq!(fmt_g(0.0), "0");
    assert_eq!(fmt_g(0.1), "0.1");
    assert_eq!(fmt_g(1.5), "1.5");
    assert_eq!(fmt_g(100000.0), "100000");
    assert_eq!(fmt_g(1_000_000.0), "1e+06");
    assert_eq!(fmt_g(0.0001), "0.0001");
    assert_eq!(fmt_g(0.00001), "1e-05");
    assert_eq!(fmt_g(-2.5), "-2.5");
    assert_eq!(fmt_f(1.5), "1.500000");
}

#[test]
fn mtl_block_is_byte_exact_reference_shape() {
    let doc = doc_with_metal5();
    let text = export_component(&doc, "mtl").unwrap();
    assert!(
        text.contains("mtl : {\n    _id = '5'\n    _type = '_metal'\n    _metal = '0.5'\n}\n"),
        "exact block missing:\n{text}"
    );
    // Slot 256 always printed (seeded _id), diffuse default omitted.
    assert!(text.contains("    _id = '256'\n"));
    assert!(!text.contains("_type = '_diffuse'"));
}

#[test]
fn env_render_block_is_byte_exact() {
    let mut doc = Document::default();
    doc.models.push(Model::new([2, 2, 2]).unwrap());
    doc.raw_chunks.push(RawChunk {
        id: *b"rOBJ",
        children: Vec::new(),
        content: chunk_dict(&[("_mode", "1")], &[]),
    });
    let text = export_component(&doc, "render").unwrap();
    assert!(
        text.contains("render : {\n    _type = '_env'\n    _mode = '1'\n}\n"),
        "{text}"
    );
    // All 15 sub-dict blocks are always written.
    assert_eq!(text.matches("render : {").count(), 15);
}

#[test]
fn mtl_import_resets_then_applies_and_skips_bad_id() {
    let mut doc = doc_with_metal5();
    // Second block for same _id replaces from defaults (no merge).
    let text = "mtl : {\n    _id = '5'\n    _type = '_glass'\n    _ior = '1.5'\n}\n\
                mtl : {\n    _type = '_metal'\n}\n\
                mtl : {\n    _id = 'xyz'\n    _type = '_emit'\n}\n";
    import_component(&mut doc, "mtl", text).unwrap();
    let props = &doc.materials[4].props;
    assert!(
        props.contains(&("_type".to_string(), "_glass".to_string())),
        "{props:?}"
    );
    assert!(
        !props.iter().any(|(k, _)| k == "_metal"),
        "reset dropped old keys: {props:?}"
    );
    assert!(props.contains(&("_ior".to_string(), "1.5".to_string())));
}

#[test]
fn render_import_clamps_bounce_and_env() {
    let mut doc = Document::default();
    doc.raw_chunks.push(RawChunk {
        id: *b"rOBJ",
        children: Vec::new(),
        content: chunk_dict(&[("_diffuse", "3")], &[]),
    });
    let text = "render : {\n    _type = '_bounce'\n    _diffuse = '-3'\n    _specular = '99'\n    _energy = '99999'\n}\n\
                render : {\n    _type = '_env'\n    _mode = '7'\n}\n\
                render : {\n    _type = '_bogus'\n    _x = '1'\n}\n";
    import_component(&mut doc, "render", text).unwrap();
    let back = export_component(&doc, "render").unwrap();
    assert!(back.contains("_diffuse = '0'"), "{back}");
    assert!(back.contains("_specular = '15'"), "{back}");
    assert!(back.contains("_energy = '1'"), "{back}");
    assert!(back.contains("_mode = '2'"), "{back}");
    assert!(!back.contains("_bogus"), "unknown _type block ignored");
}

#[test]
fn camera_import_requires_id_and_maps_mode_names() {
    let mut doc = Document::default();
    doc.raw_chunks.push(RawChunk {
        id: *b"rCAM",
        children: Vec::new(),
        content: chunk_dict(&[("_fov", "50")], &2i32.to_le_bytes()),
    });
    let text = "camera : {\n    _id = '2'\n    _mode = 'iso'\n    _fov = '60'\n}\n\
                camera : {\n    _mode = 'pers'\n}\n";
    import_component(&mut doc, "CAMERA", text).unwrap();
    let back = export_component(&doc, "camera").unwrap();
    assert!(
        back.contains("camera : {\n    _id = '2'\n    _mode = 'iso'\n    _fov = '60'\n}"),
        "{back}"
    );
}

#[test]
fn note_and_arg_are_positional_bare_entries() {
    let mut doc = Document::default();
    doc.notes = vec!["first".into(), "second".into()];
    doc.xs_args = vec![
        ("m_radius".into(), "1.5".into()),
        ("m_count".into(), "2".into()),
    ];
    let notes = export_component(&doc, "note").unwrap();
    assert_eq!(notes, "note : {\n    'first'\n    'second'\n}\n");
    let args = export_component(&doc, "arg").unwrap();
    assert_eq!(args, "arg : {\n    '1.500000'\n    '2.000000'\n}\n");
    // Import: missing entries clear notes / zero args; never resize.
    let mut other = Document::default();
    other.notes = vec!["a".into(), "b".into(), "c".into()];
    other.xs_args = vec![("x".into(), "9".into()), ("y".into(), "8".into())];
    import_component(&mut other, "note", "note : {\n    'only'\n}\n").unwrap();
    assert_eq!(
        other.notes,
        vec!["only".to_string(), String::new(), String::new()]
    );
    assert_eq!(other.notes.len(), 3, "notes never resized");
    import_component(&mut other, "arg", "arg : {\n    '3.25'\n}\n").unwrap();
    assert_eq!(other.xs_args[0].1, "3.250000");
    assert_eq!(other.xs_args[1].1, "0.000000", "missing arg -> 0.0");
}

#[test]
fn lexer_tolerances_and_rejections() {
    let mut doc = doc_with_metal5();
    // // and /* */ comments, ':' separator, duplicate last-wins,
    // uppercase header (import), quoted escape in value.
    let text = "// comment\nMTL : /* inline */ {\n    _id = '5'\n    _type : '_metal'\n    _metal = '0.1'\n    _metal = '0.9'\n}\n";
    import_component(&mut doc, "MTL", text).unwrap();
    let m = &doc.materials[4].props;
    assert!(
        m.contains(&("_metal".to_string(), "0.9".to_string())),
        "last wins: {m:?}"
    );
    // '#' is a lexer error in the reference.
    assert!(import_component(&mut doc, "mtl", "# comment\nmtl : {\n}\n").is_err());
    // Export kind is verbatim: uppercase matches nothing (our API
    // surfaces this as UnknownKind instead of an empty file).
    assert!(export_component(&doc, "MTL").is_err());
    assert!(export_component(&doc, "bogus").is_err());
    // Escaped quote inside a note value.
    let mut n = Document::default();
    n.notes = vec!["it's".into()];
    import_component(&mut n, "note", "note : {\n    'it\\'s'\n}\n").unwrap();
    assert_eq!(n.notes[0], "it's");
    // Multi-line quoted string.
    let mut n2 = Document::default();
    n2.notes = vec!["x".into()];
    import_component(&mut n2, "note", "note : {\n    'line1\nline2'\n}\n").unwrap();
    assert_eq!(n2.notes[0], "line1\nline2");
}

#[test]
fn component_round_trips() {
    let mut doc = doc_with_metal5();
    doc.notes = vec!["hello".into()];
    doc.xs_args = vec![("m_radius".into(), "5".into())];
    let mtl = export_component(&doc, "mtl").unwrap();
    let mut other = Document::default();
    import_component(&mut other, "mtl", &mtl).unwrap();
    assert!(other.materials[4]
        .props
        .contains(&("_type".to_string(), "_metal".to_string())));
    assert!(other.materials[4]
        .props
        .contains(&("_metal".to_string(), "0.5".to_string())));
    let note = export_component(&doc, "note").unwrap();
    let mut other = Document::default();
    other.notes = vec![String::new()];
    import_component(&mut other, "note", &note).unwrap();
    assert_eq!(other.notes[0], "hello");
}
