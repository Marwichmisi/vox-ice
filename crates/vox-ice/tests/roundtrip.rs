use vox_core::{Document, Model, Rgba};

#[test]
fn ice_round_trip_is_exact() {
    let mut doc = Document::default();
    let mut m = Model::new([5, 4, 3]).unwrap();
    m.set(4, 3, 2, 255).unwrap();
    m.set(0, 0, 0, 1).unwrap();
    doc.models.push(m);
    doc.palette.set(255, Rgba::new(17, 17, 17, 255));
    doc.revision = 7;
    let ice = vox_ice::IceDocument {
        document: doc.clone(),
        extra_sections: vec![],
        warnings: vec![],
    };
    let bytes = vox_ice::write_ice(&ice);
    let back = vox_ice::read_ice(&bytes).unwrap();
    assert_eq!(back.document, doc);
    assert_eq!(back.document.revision, 7);
}

#[test]
fn ice_rejects_truncated_and_bad_magic() {
    assert!(vox_ice::read_ice(b"VOX ").is_err());
    let ice = vox_ice::IceDocument {
        document: Document::default(),
        extra_sections: vec![],
        warnings: vec![],
    };
    let mut bytes = vox_ice::write_ice(&ice);
    bytes.truncate(bytes.len() - 3);
    assert!(vox_ice::read_ice(&bytes).is_err());
}
