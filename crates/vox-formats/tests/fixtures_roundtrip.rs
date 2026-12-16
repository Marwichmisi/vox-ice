//! Integration check against real `.vox` fixtures, when available.
//!
//! Set `VOX_FIXTURES_DIR` to a directory of `.vox` files (e.g. the samples
//! shipped with MagicaVoxel 0.99.7.1). The test is skipped when the variable
//! is unset, so CI without fixtures stays green; locally it proves the
//! reader on real-world files and the writer by re-reading its own output.

use std::path::Path;

#[test]
fn fixtures_parse_and_round_trip() {
    // Real shipped samples when VOX_FIXTURES_DIR is set; otherwise
    // the repo-local generated fixtures (keeps CI non-vacuous).
    let dir = std::env::var("VOX_FIXTURES_DIR")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata").to_string());
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("vox") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let report = vox_formats::parse_vox(&bytes)
            .unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
        // Writer output must re-parse to the same voxel content.
        let written = vox_formats::write_vox(&report.document);
        let again = vox_formats::parse_vox(&written).unwrap();
        assert_eq!(
            again.document.voxel_total(),
            report.document.voxel_total(),
            "voxel count drift on {}",
            path.display()
        );
        assert_eq!(again.document.models.len(), report.document.models.len());
        for (a, b) in again.document.models.iter().zip(&report.document.models) {
            assert_eq!(a.size(), b.size());
            assert_eq!(a, b, "model mismatch on {}", path.display());
        }
        assert_eq!(again.document.palette, report.document.palette);
        assert_eq!(
            again.document.materials,
            report.document.materials,
            "materials drift on {}",
            path.display()
        );
        assert_eq!(
            again.document.raw_chunks.len(),
            report.document.raw_chunks.len(),
            "raw chunk count drift on {}",
            path.display()
        );
        assert_eq!(
            again.document.raw_chunks,
            report.document.raw_chunks,
            "raw chunk content drift on {}",
            path.display()
        );
        assert_eq!(
            again.document.notes,
            report.document.notes,
            "notes drift on {}",
            path.display()
        );
        checked += 1;
        eprintln!(
            "ok {} ({} voxels, {} warnings)",
            path.display(),
            report.document.voxel_total(),
            report.warnings.len()
        );
        let _ = Path::new(&path);
    }
    assert!(checked > 0, "no .vox fixtures found in {dir}");
}
