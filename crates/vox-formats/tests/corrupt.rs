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
