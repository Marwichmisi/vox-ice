//! XRAW raw-volume IO.
//!
//! Layout (REA-verified, `FUN_140098a90`/`FUN_140098800`):
//! `magic "XRAW"` + four fixed bytes `[0, 4, 8, 8]` (semantics unknown,
//! values exact) + `SX, SY, SZ` u32le + `256` u32le + dense palette-index
//! bytes (`x + SX*(y + SY*z)`) + 256×u32le RGBA palette in internal
//! order. No compression.

use vox_core::{Model, Palette, Rgba};

#[derive(Debug, thiserror::Error)]
pub enum XrawError {
    #[error("bad XRAW magic or fixed header bytes")]
    BadHeader,
    #[error("truncated xraw at offset {0}")]
    Truncated(usize),
    #[error(transparent)]
    Model(#[from] vox_core::model::ModelError),
}

const FIXED: [u8; 4] = [0, 4, 8, 8];
pub struct XrawImage {
    pub model: Model,
    pub palette: Palette,
    pub warnings: Vec<String>,
}

pub fn parse_xraw(bytes: &[u8]) -> Result<XrawImage, XrawError> {
    if bytes.len() < 24 || &bytes[0..4] != b"XRAW" || bytes[4..8] != FIXED {
        return Err(XrawError::BadHeader);
    }
    let u32at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let (sx, sy, sz) = (u32at(8), u32at(12), u32at(16));
    if u32at(20) != 256 {
        return Err(XrawError::BadHeader);
    }
    let mut model = Model::new([sx, sy, sz])?;
    let volume = (sx as u64) * (sy as u64) * (sz as u64);
    let voxels_start = 24usize;
    let voxels_end = voxels_start + volume as usize;
    if bytes.len() < voxels_end {
        return Err(XrawError::Truncated(voxels_end));
    }
    for z in 0..sz as usize {
        for y in 0..sy as usize {
            for x in 0..sx as usize {
                let idx = bytes[voxels_start + x + sx as usize * (y + sy as usize * z)];
                if idx != 0 {
                    model.set(x as u32, y as u32, z as u32, idx)?;
                }
            }
        }
    }
    let mut warnings = Vec::new();
    let mut entries = [Rgba::TRANSPARENT; 256];
    let pal_bytes = &bytes[voxels_end..];
    if pal_bytes.len() < 1024 {
        warnings.push(format!(
            "xraw palette truncated ({} of 1024 bytes); remainder zero-filled",
            pal_bytes.len()
        ));
    }
    let avail = pal_bytes.len().min(1024) / 4;
    for (i, entry) in entries.iter_mut().enumerate().take(avail) {
        let o = i * 4;
        *entry = Rgba::new(
            pal_bytes[o],
            pal_bytes[o + 1],
            pal_bytes[o + 2],
            pal_bytes[o + 3],
        );
    }
    Ok(XrawImage {
        model,
        palette: Palette::from_entries(entries),
        warnings,
    })
}

pub fn write_xraw(model: &Model, palette: &Palette) -> Vec<u8> {
    let [sx, sy, sz] = model.size();
    let mut out = Vec::with_capacity(24 + (sx * sy * sz) as usize + 1024);
    out.extend_from_slice(b"XRAW");
    out.extend_from_slice(&FIXED);
    for d in [sx, sy, sz, 256] {
        out.extend_from_slice(&d.to_le_bytes());
    }
    let mut dense = vec![0u8; (sx * sy * sz) as usize];
    for v in model.voxels() {
        dense[v.x as usize + sx as usize * (v.y as usize + sy as usize * v.z as usize)] = v.index;
    }
    out.extend_from_slice(&dense);
    for c in palette.entries().iter() {
        out.extend_from_slice(&[c.r, c.g, c.b, c.a]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xraw_round_trip() {
        let mut m = Model::new([3, 2, 2]).unwrap();
        m.set(2, 1, 1, 7).unwrap();
        let mut p = Palette::default();
        p.set(7, Rgba::new(1, 2, 3, 4));
        p.set(0, Rgba::new(9, 9, 9, 9));
        let bytes = write_xraw(&m, &p);
        assert_eq!(bytes.len(), 24 + 12 + 1024);
        let back = parse_xraw(&bytes).unwrap();
        assert_eq!(back.model, m);
        assert_eq!(back.palette, p);
    }
}
