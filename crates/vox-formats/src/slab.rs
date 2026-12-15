//! Slab6 `.vox` IO (legacy MagicaVoxel/Slab6 container).
//!
//! Layout (REA-verified, `FUN_1400976e0` import / `FUN_1400974a0` export):
//! 3×i32 dims `D0,D1,D2`, dense index bytes in `(d0, d1, d2)` order with
//! `d2` fastest (`0xFF` = empty, else internal index = byte+1), then a
//! 768-byte palette of 256 RGB triplets at 6 bits/channel (only entries
//! 0..254 are read, mapping to internal 1..255 with `min(255, v<<2)`).
//! Internal position mapping: `(d0, D1-1-d1, D2-1-d2)` — D1/D2 flipped.
//! Total size must be exactly `prod + 0x30C` on import (reference check).
//! Files starting with `"VOX "` are delegated to the MagicaVoxel parser
//! by the reference plugin; this module mirrors that dispatch.

use vox_core::{Model, Palette, Rgba};

use crate::vox::ParseReport;

#[derive(Debug, thiserror::Error)]
pub enum SlabError {
    #[error("slab dimensions invalid (need 1..=256 per axis)")]
    BadSize,
    #[error("slab file size mismatch: expected {expected} bytes, got {actual}")]
    SizeMismatch { expected: usize, actual: usize },
    #[error(transparent)]
    Vox(#[from] crate::vox::VoxError),
    #[error(transparent)]
    Model(#[from] vox_core::model::ModelError),
}

pub struct SlabImage {
    pub model: Model,
    pub palette: Palette,
}

fn u32at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Parse Slab6 bytes. A leading `"VOX "` magic delegates to the
/// MagicaVoxel `.vox` parser and yields its first model + palette.
pub fn parse_slab(bytes: &[u8]) -> Result<SlabImage, SlabError> {
    if bytes.len() >= 4 && &bytes[0..4] == b"VOX " {
        let ParseReport { document, .. } = crate::vox::parse_vox(bytes)?;
        let model = document
            .models
            .into_iter()
            .next()
            .ok_or(SlabError::BadSize)?;
        return Ok(SlabImage {
            model,
            palette: document.palette,
        });
    }
    if bytes.len() < 12 {
        return Err(SlabError::SizeMismatch {
            expected: 0x30C,
            actual: bytes.len(),
        });
    }
    let (d0, d1, d2) = (u32at(bytes, 0), u32at(bytes, 4), u32at(bytes, 8));
    if d0 == 0 || d1 == 0 || d2 == 0 || d0 > 256 || d1 > 256 || d2 > 256 {
        return Err(SlabError::BadSize);
    }
    let volume = (d0 * d1 * d2) as usize;
    let expected = volume + 0x30C;
    if bytes.len() != expected {
        return Err(SlabError::SizeMismatch {
            expected,
            actual: bytes.len(),
        });
    }
    let mut model = Model::new([d0, d1, d2])?;
    let data = &bytes[12..12 + volume];
    for a0 in 0..d0 as usize {
        for a1 in 0..d1 as usize {
            for a2 in 0..d2 as usize {
                let byte = data[a0 * (d1 as usize * d2 as usize) + a1 * d2 as usize + a2];
                if byte == 0xFF {
                    continue;
                }
                model.set(
                    a0 as u32,
                    (d1 as usize - 1 - a1) as u32,
                    (d2 as usize - 1 - a2) as u32,
                    byte + 1,
                )?;
            }
        }
    }
    let pal = &bytes[12 + volume..12 + volume + 768];
    let mut entries = [Rgba::TRANSPARENT; 256];
    for j in 0..255usize {
        let expand = |v: u8| (v as u16 * 4).min(255) as u8;
        entries[j + 1] = Rgba::new(
            expand(pal[j * 3]),
            expand(pal[j * 3 + 1]),
            expand(pal[j * 3 + 2]),
            255,
        );
    }
    Ok(SlabImage {
        model,
        palette: Palette::from_entries(entries),
    })
}

/// Serialize one model as Slab6 (255 usable colors; index 256 wraps to
/// the empty byte 0xFF on re-read — the reference has the same asymmetry).
pub fn write_slab(model: &Model, palette: &Palette) -> Vec<u8> {
    let [sx, sy, sz] = model.size();
    let mut out = Vec::with_capacity(12 + (sx * sy * sz) as usize + 768);
    for d in [sx, sy, sz] {
        out.extend_from_slice(&d.to_le_bytes());
    }
    let mut dense = vec![0xFFu8; (sx * sy * sz) as usize];
    for v in model.voxels() {
        let lin = v.x as usize * (sy as usize * sz as usize)
            + (sy as usize - 1 - v.y as usize) * sz as usize
            + (sz as usize - 1 - v.z as usize);
        dense[lin] = v.index - 1;
    }
    out.extend_from_slice(&dense);
    // Palette entries in internal order 1, 2, ..., 255, 0 at 6 bits.
    let order: Vec<u8> = (1..=255u8).chain(std::iter::once(0)).collect();
    for &idx in &order {
        let c = palette.get(idx);
        out.extend_from_slice(&[c.r >> 2, c.g >> 2, c.b >> 2]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slab_round_trip() {
        let mut m = Model::new([2, 3, 2]).unwrap();
        m.set(1, 0, 1, 250).unwrap();
        let mut p = Palette::default();
        p.set(250, Rgba::new(255, 128, 0, 255));
        let bytes = write_slab(&m, &p);
        assert_eq!(bytes.len(), 12 + 12 + 768);
        let back = parse_slab(&bytes).unwrap();
        assert_eq!(back.model, m);
        // 6-bit quantization: 128>>2=32 -> 32<<2=128 exact here; 255>>2=63 -> 252.
        assert_eq!(back.palette.get(250), Rgba::new(252, 128, 0, 255));
        // VOX magic delegation refuses garbage cleanly.
        assert!(parse_slab(b"VOX garbage").is_err());
    }
}
