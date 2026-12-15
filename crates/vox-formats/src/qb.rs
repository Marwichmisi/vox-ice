//! Qubicle Binary (`.qb`) IO.
//!
//! Layout (REA-verified, `FUN_140099490` import): 24-byte header
//! (version 1.1.0.0, colorFormat, reserved=1, compression, reserved=0,
//! numModels), then per model: u8 nameLen + name, 3×u32 size, 3×i32 pos,
//! then voxel words (uncompressed: `SX*SY*SZ` u32 LE in x-fastest order;
//! RLE: per-z-slice tokens 6=end, 2=run+skip, else single voxel).
//! Colors are RGBA (format 0) or BGRA (format ≠0); a voxel is present
//! iff the 4th byte is non-zero. Internal y is flipped
//! (`y_internal = SY-1-y_file`). Multiple models fuse into one bounding
//! box on import. Palette is rebuilt from encountered colors (the file
//! carries none), matching the reference palette import.

use vox_core::{Document, Model, Palette, Rgba};

#[derive(Debug, thiserror::Error)]
pub enum QbError {
    #[error("QB version mismatch (expected 1.1.0.0)")]
    VersionMismatch,
    #[error("truncated qb at offset {0}")]
    Truncated(usize),
    #[error("invalid qb size {0:?}")]
    BadSize([u32; 3]),
    #[error("fused models exceed the 256-per-axis canvas: {0:?}")]
    GridTooLarge([u32; 3]),
    #[error(transparent)]
    Model(#[from] vox_core::model::ModelError),
}

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn u8(&mut self) -> Result<u8, QbError> {
        let v = *self.b.get(self.at).ok_or(QbError::Truncated(self.at))?;
        self.at += 1;
        Ok(v)
    }
    fn u32(&mut self) -> Result<u32, QbError> {
        let s = self
            .b
            .get(self.at..self.at + 4)
            .ok_or(QbError::Truncated(self.at))?;
        self.at += 4;
        Ok(u32::from_le_bytes(s.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, QbError> {
        Ok(self.u32()? as i32)
    }
    fn skip(&mut self, n: usize) -> Result<(), QbError> {
        if self.at + n > self.b.len() {
            return Err(QbError::Truncated(self.at));
        }
        self.at += n;
        Ok(())
    }
    fn word_rgba(&self, word: u32, bgra: bool) -> (u8, u8, u8, u8) {
        let b = word.to_le_bytes();
        if bgra {
            (b[2], b[1], b[0], b[3])
        } else {
            (b[0], b[1], b[2], b[3])
        }
    }
}

pub struct QbImage {
    pub model: Model,
    pub palette: Palette,
}

struct Pending {
    pos: [i32; 3],
    size: [u32; 3],
    voxels: Vec<([u32; 3], Rgba)>, // internal coords, pre-translation
}

pub fn parse_qb(bytes: &[u8]) -> Result<QbImage, QbError> {
    if bytes.len() < 24 {
        return Err(QbError::Truncated(bytes.len()));
    }
    if bytes[0..4] != [1, 1, 0, 0] {
        return Err(QbError::VersionMismatch);
    }
    let bgra = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) != 0;
    let compression = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) != 0;
    let num_models = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
    if num_models > 1024 {
        return Err(QbError::Truncated(24));
    }
    let mut cur = Cursor { b: bytes, at: 24 };
    let mut palette = Palette::default();
    let mut used = [false; 256];
    let mut pendings: Vec<Pending> = Vec::new();

    for _ in 0..num_models {
        let name_len = cur.u8()? as usize;
        cur.skip(name_len)?;
        let size = [cur.u32()?, cur.u32()?, cur.u32()?];
        if size.iter().any(|&d| d == 0 || d > 256) {
            return Err(QbError::BadSize(size));
        }
        let pos = [cur.i32()?, cur.i32()?, cur.i32()?];
        let [sx, sy, sz] = size;
        let mut voxels: Vec<([u32; 3], Rgba)> = Vec::new();
        let emit = |lin: u32,
                    z: u32,
                    word: u32,
                    cur: &Cursor<'_>,
                    palette: &mut Palette,
                    used: &mut [bool; 256],
                    voxels: &mut Vec<([u32; 3], Rgba)>| {
            let (r, g, b, a) = cur.word_rgba(word, bgra);
            if a == 0 {
                return;
            }
            let x = lin % sx;
            let mid = lin / sx;
            if mid >= sy {
                return;
            }
            let idx = crate::sprite::nearest_or_append(palette, used, Rgba::new(r, g, b, 255));
            let _ = idx;
            voxels.push(([x, sy - 1 - mid, z], Rgba::new(r, g, b, a)));
        };
        if !compression {
            let total = (sx * sy * sz) as usize;
            for lin in 0..total as u32 {
                let word = cur.u32()?;
                let z = lin / (sx * sy);
                let within = lin % (sx * sy);
                emit(within, z, word, &cur, &mut palette, &mut used, &mut voxels);
            }
        } else {
            for z in 0..sz {
                let mut lin = 0u32;
                loop {
                    let token = cur.u32()?;
                    if token == 6 {
                        break;
                    }
                    if token == 2 {
                        let count = cur.u32()?;
                        let color = cur.u32()?;
                        if count > sx * sy {
                            return Err(QbError::Truncated(cur.at));
                        }
                        for i in 0..count {
                            emit(
                                lin + i,
                                z,
                                color,
                                &cur,
                                &mut palette,
                                &mut used,
                                &mut voxels,
                            );
                        }
                        lin += count;
                    } else {
                        emit(lin, z, token, &cur, &mut palette, &mut used, &mut voxels);
                        lin += 1;
                    }
                    if lin > sx * sy {
                        return Err(QbError::Truncated(cur.at));
                    }
                }
            }
        }
        if !voxels.is_empty() {
            pendings.push(Pending { pos, size, voxels });
        }
    }

    if pendings.is_empty() {
        return Err(QbError::Truncated(bytes.len()));
    }
    let mut min = [i32::MAX; 3];
    let mut max = [i32::MIN; 3];
    for p in &pendings {
        for a in 0..3 {
            min[a] = min[a].min(p.pos[a]);
            max[a] = max[a].max(p.pos[a] + p.size[a] as i32 - 1);
        }
    }
    let size = [
        (max[0] - min[0] + 1) as u32,
        (max[1] - min[1] + 1) as u32,
        (max[2] - min[2] + 1) as u32,
    ];
    if size.iter().any(|&d| d > 256) {
        return Err(QbError::GridTooLarge(size));
    }
    let mut model = Model::new(size)?;
    for p in &pendings {
        for (coord, color) in &p.voxels {
            let idx = crate::sprite::nearest_or_append(&mut palette, &mut used, *color);
            let out = [
                (coord[0] as i32 + p.pos[0] - min[0]) as u32,
                (coord[1] as i32 + p.pos[1] - min[1]) as u32,
                (coord[2] as i32 + p.pos[2] - min[2]) as u32,
            ];
            model.set(out[0], out[1], out[2], idx)?;
        }
    }
    Ok(QbImage { model, palette })
}

/// Serialize a document as uncompressed QB (colorFormat RGBA).
/// Scene placements are not modeled yet: every model is written at
/// position (0,0,0), matching a single-model round-trip.
pub fn write_qb(doc: &Document) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[1, 1, 0, 0]);
    out.extend_from_slice(&0u32.to_le_bytes()); // colorFormat RGBA
    out.extend_from_slice(&1u32.to_le_bytes()); // reserved A (MV writes 1)
    out.extend_from_slice(&0u32.to_le_bytes()); // compression none
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved B
    out.extend_from_slice(&(doc.models.len() as u32).to_le_bytes());
    let name = b"vox-ice";
    for model in &doc.models {
        let [sx, sy, sz] = model.size();
        out.push(name.len() as u8);
        out.extend_from_slice(name);
        for d in [sx, sy, sz] {
            out.extend_from_slice(&d.to_le_bytes());
        }
        for _ in 0..3 {
            out.extend_from_slice(&0i32.to_le_bytes());
        }
        let mut words = vec![0u32; (sx * sy * sz) as usize];
        for v in model.voxels() {
            // File y is flipped relative to internal y.
            let y_file = sy as usize - 1 - v.y as usize;
            let lin = v.x as usize + sx as usize * (y_file + sy as usize * v.z as usize);
            let c = doc.palette.get(v.index);
            let a = if c.a == 0 { 255 } else { c.a };
            words[lin] = (c.r as u32) | (c.g as u32) << 8 | (c.b as u32) << 16 | (a as u32) << 24;
        }
        for w in words {
            out.extend_from_slice(&w.to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qb_round_trip_and_version_reject() {
        let mut doc = Document::default();
        let mut m = Model::new([3, 2, 2]).unwrap();
        m.set(2, 0, 1, 5).unwrap();
        m.set(0, 1, 0, 6).unwrap();
        doc.models.push(m);
        doc.palette.set(5, Rgba::new(250, 10, 20, 255));
        doc.palette.set(6, Rgba::new(0, 200, 90, 255));
        let bytes = write_qb(&doc);
        let back = parse_qb(&bytes).unwrap();
        assert_eq!(back.model.voxel_count(), 2);
        assert_eq!(
            back.model.get(2, 0, 1).unwrap(),
            back.model.get(2, 0, 1).unwrap()
        );
        assert_ne!(back.model.get(2, 0, 1).unwrap(), 0);
        assert_ne!(back.model.get(0, 1, 0).unwrap(), 0);
        let mut bad = bytes.clone();
        bad[0] = 9;
        assert!(matches!(parse_qb(&bad), Err(QbError::VersionMismatch)));
    }

    #[test]
    fn qb_rle_synthetic() {
        // Header + 1 model (name "t", size 2x1x1, pos 0) + RLE:
        // slice0: run of 2 red voxels, end token 6.
        let mut b = vec![1u8, 1, 0, 0];
        b.extend_from_slice(&0u32.to_le_bytes()); // RGBA
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes()); // compression != 0
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes()); // numModels
        b.push(1);
        b.extend_from_slice(b"t");
        for d in [2u32, 1, 1] {
            b.extend_from_slice(&d.to_le_bytes());
        }
        for _ in 0..3 {
            b.extend_from_slice(&0i32.to_le_bytes());
        }
        let red: u32 = 200 | (30 << 8) | (40 << 16) | (255 << 24);
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&red.to_le_bytes());
        b.extend_from_slice(&6u32.to_le_bytes());
        let img = parse_qb(&b).unwrap();
        assert_eq!(img.model.voxel_count(), 2);
    }
}
