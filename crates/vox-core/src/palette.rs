use serde::{Deserialize, Serialize};

/// One palette entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);
}

/// 256-entry palette. Entry 0 is the empty/transparent slot; user-visible
/// colors are 1..=255 (`ColorIndex`).
///
/// MagicaVoxel `.vox` files store 256 RGBA records where file record `i`
/// (0-based) is palette index `i + 1` for `i` in 0..=254, and file record
/// 255 is a transparent sentinel for palette index 0 (observed on all
/// 12 shipped samples; see `docs/reverse/02-formats-vox.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    // serde has no `Deserialize` impl for `[T; 256]` (only small arrays), so
    // deserialization is implemented manually below via `Vec<Rgba>`.
    entries: [Rgba; 256],
}

impl serde::Serialize for Palette {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(Some(256))?;
        for entry in self.entries.iter() {
            seq.serialize_element(entry)?;
        }
        seq.end()
    }
}

impl<'de> serde::Deserialize<'de> for Palette {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let vec = Vec::<Rgba>::deserialize(deserializer)?;
        if vec.len() != 256 {
            return Err(serde::de::Error::custom(format!(
                "Palette needs exactly 256 entries, got {}",
                vec.len()
            )));
        }
        let mut entries = [Rgba::TRANSPARENT; 256];
        entries.copy_from_slice(&vec);
        Ok(Self { entries })
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            entries: [Rgba::TRANSPARENT; 256],
        }
    }
}

impl Palette {
    pub fn get(&self, index: u8) -> Rgba {
        self.entries[index as usize]
    }

    pub fn set(&mut self, index: u8, color: Rgba) {
        self.entries[index as usize] = color;
    }

    pub fn entries(&self) -> &[Rgba; 256] {
        &self.entries
    }

    pub fn from_entries(entries: [Rgba; 256]) -> Self {
        Self { entries }
    }

    /// Decode the 1024-byte `RGBA` chunk payload of a `.vox` file
    /// (file order shifted by one; record 255 is the sentinel).
    pub fn from_vox_rgba_chunk(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 1024 {
            return None;
        }
        let mut entries = [Rgba::TRANSPARENT; 256];
        for file_idx in 0..255usize {
            let palette_idx = file_idx + 1;
            let o = file_idx * 4;
            entries[palette_idx] = Rgba::new(bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]);
        }
        // File record 255 (bytes 1020..1024) is the transparent sentinel for
        // internal index 0; palette 255 keeps file record 254 (set above).
        entries[0] = Rgba::TRANSPARENT;
        Some(Self { entries })
    }

    /// Encode back to the 1024-byte `.vox` `RGBA` payload (inverse of
    /// [`Self::from_vox_rgba_chunk`]).
    pub fn to_vox_rgba_chunk(&self) -> [u8; 1024] {
        let mut out = [0u8; 1024];
        for (palette_idx, c) in self.entries.iter().enumerate().skip(1) {
            let c = *c;
            let file_idx = palette_idx - 1;
            out[file_idx * 4] = c.r;
            out[file_idx * 4 + 1] = c.g;
            out[file_idx * 4 + 2] = c.b;
            out[file_idx * 4 + 3] = c.a;
        }
        // Sentinel record 255: always transparent in observed samples.
        out[255 * 4..255 * 4 + 4].copy_from_slice(&[0, 0, 0, 0]);
        out
    }

    /// Indices actually referenced by at least one voxel, plus 0.
    pub fn used_indices<'a>(&self, models: impl IntoIterator<Item = &'a crate::Model>) -> Vec<u8> {
        let mut used = vec![false; 256];
        used[0] = true;
        for m in models {
            for v in m.voxels() {
                used[v.index as usize] = true;
            }
        }
        (0..256).filter(|&i| used[i]).map(|i| i as u8).collect()
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}

/// Four built-in starter palettes (computed, no external assets):
/// 0 rainbow sweep, 1 grayscale, 2 warm earth, 3 cool depths.
pub fn generated_palettes() -> [Palette; 4] {
    let mut out = [
        Palette::default(),
        Palette::default(),
        Palette::default(),
        Palette::default(),
    ];
    for i in 1..=255u16 {
        let t = i as f32 / 255.0;
        let (r, g, b) = hsl_to_rgb(t * 360.0, 0.65, 0.55);
        out[0].set(i as u8, Rgba::new(r, g, b, 255));
        let v = ((1.0 - t) * 255.0).round() as u8;
        out[1].set(i as u8, Rgba::new(v, v, v, 255));
        let lerp = |a: f32, b: f32| (a + (b - a) * t).round() as u8;
        out[2].set(
            i as u8,
            Rgba::new(lerp(58.0, 244.0), lerp(38.0, 230.0), lerp(28.0, 200.0), 255),
        );
        out[3].set(
            i as u8,
            Rgba::new(lerp(18.0, 191.0), lerp(52.0, 227.0), lerp(86.0, 234.0), 255),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vox_rgba_round_trip_preserves_colors() {
        let mut p = Palette::default();
        p.set(1, Rgba::new(10, 20, 30, 255));
        p.set(255, Rgba::new(1, 2, 3, 255));
        let bytes = p.to_vox_rgba_chunk();
        let back = Palette::from_vox_rgba_chunk(&bytes).unwrap();
        assert_eq!(back.get(1), Rgba::new(10, 20, 30, 255));
        assert_eq!(back.get(255), Rgba::new(1, 2, 3, 255));
        assert_eq!(back.get(0), Rgba::TRANSPARENT);
    }
}
