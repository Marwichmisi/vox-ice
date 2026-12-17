//! Corrupt-input robustness (parity line F-09): mutated files must be
//! rejected (or accepted with warnings) — never panic, never hang.

use vox_core::{Document, Model};

fn sample_vox() -> Vec<u8> {
    let mut doc = Document::default();
    let mut m = Model::new([4, 4, 4]).unwrap();
    m.set(1, 2, 3, 9).unwrap();
    doc.models.push(m);
    vox_formats::write_vox(&doc)
}

#[test]
fn vox_corruptions_reject_cleanly() {
    let good = sample_vox();
    assert!(vox_formats::parse_vox(&good).is_ok());
    for cut in [
        0usize,
        3,
        7,
        19,
        20,
        21,
        40,
        80,
        good.len() / 2,
        good.len() - 1,
    ] {
        let r = std::panic::catch_unwind(|| vox_formats::parse_vox(&good[..cut]));
        assert!(r.is_ok(), "panic on truncation at {cut}");
        assert!(r.unwrap().is_err(), "truncation at {cut} must fail");
    }
    // Bad magic / version.
    let mut bad = good.clone();
    bad[0] = b'X';
    assert!(vox_formats::parse_vox(&bad).is_err());
    let mut bad = good.clone();
    bad[4..8].copy_from_slice(&999u32.to_le_bytes());
    assert!(vox_formats::parse_vox(&bad).is_err());
    // Inflated chunk size in MAIN header.
    let mut bad = good.clone();
    bad[16..20].copy_from_slice(&(u32::MAX).to_le_bytes());
    assert!(vox_formats::parse_vox(&bad).is_err());
    // Random byte flips: must never panic (accept-with-warnings is fine).
    let mut state = 0x1234_5678u64;
    for _ in 0..200 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let pos = ((state >> 33) as usize) % good.len();
        let mut bad = good.clone();
        bad[pos] ^= 0xFF;
        let r = std::panic::catch_unwind(|| vox_formats::parse_vox(&bad));
        assert!(r.is_ok(), "panic after byte flip at {pos}");
    }
}

#[test]
fn ice_corruptions_reject_cleanly() {
    let mut doc = Document::default();
    let mut m = Model::new([3, 3, 3]).unwrap();
    m.set(0, 0, 0, 2).unwrap();
    doc.models.push(m);
    let ice = vox_ice::IceDocument {
        document: doc,
        extra_sections: vec![],
        warnings: vec![],
    };
    let good = vox_ice::write_ice(&ice);
    assert!(vox_ice::read_ice(&good).is_ok());
    for cut in [0usize, 10, 47, 48, 60, good.len() - 1] {
        let r = std::panic::catch_unwind(|| vox_ice::read_ice(&good[..cut]));
        assert!(r.is_ok(), "panic on truncation at {cut}");
        if cut < good.len() {
            assert!(r.unwrap().is_err(), "truncation at {cut} must fail");
        }
    }
    // Single-byte flips in payload must trip CRC (or header checks).
    let mut state = 0xABCDu64;
    let mut rejected = 0;
    for _ in 0..100 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let pos = ((state >> 33) as usize) % good.len();
        let mut bad = good.clone();
        bad[pos] ^= 0xFF;
        let r = std::panic::catch_unwind(|| vox_ice::read_ice(&bad));
        assert!(r.is_ok(), "panic after byte flip at {pos}");
        if r.unwrap().is_err() {
            rejected += 1;
        }
    }
    assert!(
        rejected >= 90,
        "CRC should catch nearly all payload flips ({rejected}/100)"
    );
}

#[test]
fn other_importers_reject_garbage_and_truncations() {
    use vox_core::Palette;
    let garbage = vec![0xABu8; 64];
    // Pure garbage must be an Err (not a panic, not a silent Ok).
    // ACT has no magic (raw palette bytes), so garbage is accepted
    // as palette data by design — asserted only for non-panic.
    let _ = vox_formats::act::parse_act(&garbage);
    assert!(vox_formats::qb::parse_qb(&garbage).is_err(), "qb garbage");
    assert!(
        vox_formats::xraw::parse_xraw(&garbage).is_err(),
        "xraw garbage"
    );
    assert!(
        vox_formats::slab::parse_slab(&garbage).is_err(),
        "slab garbage"
    );
    assert!(
        vox_formats::hdr::parse_hdr(&garbage).is_err(),
        "hdr garbage"
    );
    assert!(
        vox_formats::palette_png::parse_palette_png(&garbage).is_err(),
        "palette png garbage"
    );

    // Truncated valid files: never panic.
    let mut doc = Document::default();
    let mut m = Model::new([4, 4, 4]).unwrap();
    m.set(1, 1, 1, 9).unwrap();
    doc.models.push(m.clone());
    let pal = Palette::default();
    let valid_qb = vox_formats::qb::write_qb(&doc);
    let valid_xraw = vox_formats::xraw::write_xraw(&m, &pal);
    let valid_slab = vox_formats::slab::write_slab(&m, &pal);
    for (name, bytes, parse) in [
        (
            "qb",
            &valid_qb,
            &parse_qb_any as &dyn Fn(&[u8]) -> Result<(), String>,
        ),
        ("xraw", &valid_xraw, &parse_xraw_any),
        ("slab", &valid_slab, &parse_slab_any),
    ] {
        for cut in [
            0usize,
            3,
            bytes.len() / 3,
            bytes.len() / 2,
            bytes.len().saturating_sub(1),
        ] {
            let slice = bytes[..cut].to_vec();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || parse(&slice)));
            assert!(r.is_ok(), "{name} truncated at {cut} panicked");
        }
    }
}

fn parse_qb_any(b: &[u8]) -> Result<(), String> {
    vox_formats::qb::parse_qb(b)
        .map(|_| ())
        .map_err(|e| e.to_string())
}
fn parse_xraw_any(b: &[u8]) -> Result<(), String> {
    vox_formats::xraw::parse_xraw(b)
        .map(|_| ())
        .map_err(|e| e.to_string())
}
fn parse_slab_any(b: &[u8]) -> Result<(), String> {
    vox_formats::slab::parse_slab(b)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn mutated_real_fixtures_never_panic() {
    // Local proof against the shipped samples when available
    // (skipped in CI, where the synthetic corpus above applies).
    let Ok(dir) = std::env::var("VOX_FIXTURES_DIR") else {
        return;
    };
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("vox") {
            continue;
        }
        let good = std::fs::read(&path).unwrap();
        for cut in [
            0usize,
            17,
            good.len() / 3,
            good.len() / 2,
            good.len().saturating_sub(1),
        ] {
            let slice = good[..cut].to_vec();
            let r = std::panic::catch_unwind(move || vox_formats::parse_vox(&slice));
            assert!(r.is_ok(), "truncated {} at {cut} panicked", path.display());
        }
        let mut mutated = good.clone();
        let mut i = 0usize;
        while i < mutated.len() {
            mutated[i] ^= 0xFF;
            i += 997;
        }
        let r = std::panic::catch_unwind(move || vox_formats::parse_vox(&mutated));
        assert!(r.is_ok(), "mutated {} panicked", path.display());
        checked += 1;
    }
    assert!(checked > 0, "no fixtures in {dir}");
}

#[test]
fn hdr_and_png_truncations_reject_cleanly() {
    // Valid synthetic flat RGBE (width 4 < 8, no RLE).
    let mut hdr: Vec<u8> = Vec::new();
    hdr.extend_from_slice(b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 4\n");
    for _ in 0..8 {
        hdr.extend_from_slice(&[128, 64, 32, 129]);
    }
    assert!(vox_formats::hdr::parse_hdr(&hdr).is_ok());
    for cut in [0usize, 5, 20, hdr.len() / 2, hdr.len() - 1] {
        let slice = hdr[..cut].to_vec();
        let r = std::panic::catch_unwind(move || vox_formats::hdr::parse_hdr(&slice));
        assert!(r.is_ok(), "hdr truncated at {cut} panicked");
        assert!(r.unwrap().is_err(), "hdr truncated at {cut} must fail");
    }
    // Valid palette PNG truncated at every structural boundary.
    let pal = vox_core::Palette::default();
    let png = vox_formats::palette_png::palette_to_png(&pal).unwrap();
    assert!(vox_formats::palette_png::parse_palette_png(&png).is_ok());
    for cut in [0usize, 8, 16, 33, png.len() / 2] {
        let slice = png[..cut].to_vec();
        let r =
            std::panic::catch_unwind(move || vox_formats::palette_png::parse_palette_png(&slice));
        assert!(r.is_ok(), "png truncated at {cut} panicked");
        assert!(r.unwrap().is_err(), "png truncated at {cut} must fail");
    }
    // Missing final CRC byte of the IEND chunk: the `image` decoder
    // tolerates it (pixel data is complete). Accept either a clean
    // rejection or the identical palette — never a panic, never
    // silently altered pixels.
    let slice = png[..png.len() - 1].to_vec();
    let r = std::panic::catch_unwind(move || vox_formats::palette_png::parse_palette_png(&slice));
    assert!(r.is_ok(), "png truncated at len-1 panicked");
    if let Ok(back) = r.unwrap() {
        assert_eq!(back, pal, "tolerated truncation must not alter pixels");
    }
    // RLE-encoded HDR (width >= 8) round-trip via flat fallback is
    // covered by shipped files when present; here a truncated RLE
    // header must still fail cleanly.
    let mut rle: Vec<u8> = Vec::new();
    rle.extend_from_slice(b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 16\n");
    rle.extend_from_slice(&[2, 2, 0, 16]);
    let r = std::panic::catch_unwind(move || vox_formats::hdr::parse_hdr(&rle));
    assert!(r.is_ok(), "hdr RLE truncation panicked");
    assert!(r.unwrap().is_err(), "truncated RLE scanline must fail");
}

#[test]
fn obj_sprite_textcomp_garbage_rejects_and_keeps_document() {
    use vox_core::Palette;
    // OBJ: empty / face-less / malformed-index text -> Err, no panic.
    let pal = Palette::default();
    let opts = vox_formats::mesh::MeshOptions::default();
    for bad in [
        "",
        "not an obj file\n",
        "v 0 0 0\nf 1 2 3\n",
        "f a b c\n",
        "v x y z\nf 1/2/3 4/5/6 7/8/9\n",
    ] {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            vox_formats::obj_import::import_obj_voxelize(bad, &opts, &pal)
        }));
        assert!(r.is_ok(), "obj import panicked on {bad:?}");
        assert!(r.unwrap().is_err(), "obj garbage must fail: {bad:?}");
    }
    // Sprite: garbage bytes in both declared formats -> Err.
    for fmt in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
        let mut p = Palette::default();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            vox_formats::sprite::parse_sprite(&[0xABu8; 32], fmt, &mut p)
        }));
        assert!(r.is_ok(), "sprite parse panicked");
        assert!(r.unwrap().is_err(), "sprite garbage must fail");
    }
    // Text components: unknown kind / garbage leave the document intact.
    let mut doc = Document::default();
    doc.models.push(Model::new([2, 2, 2]).unwrap());
    let before = doc.clone();
    for (kind, text) in [
        ("bogus", "anything"),
        ("mtl", "\u{0}\u{1} binary junk \u{fffd}"),
        ("camera", "not a camera line at all"),
    ] {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut d = before.clone();
            let res = vox_formats::textcomp::import_component(&mut d, kind, text);
            (res, d)
        }));
        assert!(r.is_ok(), "textcomp import panicked for {kind}");
        let (res, after) = r.unwrap();
        if res.is_err() {
            assert_eq!(after, before, "document mutated on failed {kind} import");
        }
    }
}
