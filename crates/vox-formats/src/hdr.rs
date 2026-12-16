//! Radiance HDR (`.hdr`) decoding for image-based lighting.
//!
//! Uses the `image` crate's `HdrDecoder` (RGBE/RLE Radiance format —
//! the same layout as the three `.hdr` files shipped with the
//! reference: `#?RADIANCE`, `FORMAT=32-bit_rle_rgbe`, 512×256).
//! API verified via Context7 (`/websites/rs_image`, HdrDecoder).

use image::{codecs::hdr::HdrDecoder, ImageDecoder};

#[derive(Debug, thiserror::Error)]
pub enum HdrError {
    #[error("hdr decode failed: {0}")]
    Decode(String),
}

pub struct HdrImage {
    pub width: u32,
    pub height: u32,
    /// Row-major RGB f32 pixels (top row first).
    pub pixels: Vec<[f32; 3]>,
}

pub fn parse_hdr(bytes: &[u8]) -> Result<HdrImage, HdrError> {
    let decoder = HdrDecoder::new(std::io::Cursor::new(bytes))
        .map_err(|e| HdrError::Decode(e.to_string()))?;
    let (width, height) = decoder.dimensions();
    let total = decoder.total_bytes() as usize;
    let mut buf = vec![0u8; total];
    decoder
        .read_image(&mut buf)
        .map_err(|e| HdrError::Decode(e.to_string()))?;
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for chunk in buf.as_chunks::<12>().0 {
        pixels.push([
            f32::from_le_bytes(chunk[0..4].try_into().unwrap()),
            f32::from_le_bytes(chunk[4..8].try_into().unwrap()),
            f32::from_le_bytes(chunk[8..12].try_into().unwrap()),
        ]);
    }
    Ok(HdrImage {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_hdrs_decode() {
        let base = "/media/marwane/70C22D9422EFD8893/REA/vox/MagicaVoxel-0.99.7.1-win64/ibl";
        for name in [
            "HDR_041_Path_Env.hdr",
            "HDR_111_Parking_Lot_2_Env.hdr",
            "HDR_112_River_Road_2_Env.hdr",
        ] {
            let Ok(bytes) = std::fs::read(format!("{base}/{name}")) else {
                continue;
            };
            let img = parse_hdr(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!((img.width, img.height), (512, 256));
            assert!(img.pixels.iter().all(|p| p.iter().all(|v| v.is_finite())));
        }
    }

    #[test]
    fn synthetic_flat_rgbe_decodes_exact_values() {
        // Flat (non-RLE) Radiance scanlines for width < 8:
        // value = mantissa * 2^(e-136); (128,64,32,129) -> (1.0, 0.5, 0.25).
        let mut bytes: Vec<u8> = Vec::new();
        bytes.extend_from_slice(b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 4\n");
        for _ in 0..2 {
            for _ in 0..4 {
                bytes.extend_from_slice(&[128, 64, 32, 129]);
            }
        }
        let img = parse_hdr(&bytes).expect("flat RGBE must decode");
        assert_eq!((img.width, img.height), (4, 2));
        assert_eq!(img.pixels.len(), 8);
        for px in &img.pixels {
            assert!((px[0] - 1.0).abs() < 1e-6, "r {px:?}");
            assert!((px[1] - 0.5).abs() < 1e-6, "g {px:?}");
            assert!((px[2] - 0.25).abs() < 1e-6, "b {px:?}");
        }
    }
}
