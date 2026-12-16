//! `.vox -> .ice -> .vox` fixture round-trip (env-gated like the
//! vox-formats fixture test): every shipped sample must survive the
//! native format with identical voxel/model/palette content.

#[test]
fn fixtures_survive_ice_round_trip() {
    let dir = std::env::var("VOX_FIXTURES_DIR")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata").to_string());
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("vox") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let report = vox_formats::parse_vox(&bytes).unwrap();
        let ice = vox_ice::IceDocument {
            document: report.document.clone(),
            extra_sections: vec![],
            warnings: vec![],
        };
        let encoded = vox_ice::write_ice(&ice);
        let back = vox_ice::read_ice(&encoded).unwrap();
        assert_eq!(
            back.document.models,
            report.document.models,
            "models drift: {}",
            path.display()
        );
        assert_eq!(
            back.document.palette,
            report.document.palette,
            "palette drift: {}",
            path.display()
        );
        assert_eq!(
            back.document.materials,
            report.document.materials,
            "materials drift: {}",
            path.display()
        );
        assert_eq!(
            back.document.raw_chunks.len(),
            report.document.raw_chunks.len(),
            "raw chunks: {}",
            path.display()
        );
        checked += 1;
    }
    assert!(checked > 0, "no fixtures in {dir}");
}
