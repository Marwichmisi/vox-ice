//! Palette PNG IO (256×1 RGBA, the format shipped in `palette/pal*.png`).
//!
//! Pixel `i` (0-based, left to right) is file-`RGBA` record `i`, i.e.
//! internal palette index `i + 1` for `i` in 0..=254; pixel 255 is the
//! transparent sentinel (observed: last pixel of `pal2.png`). Export is
//! the exact inverse, so palette → PNG → palette is lossless.

use image::{DynamicImage, ImageFormat};
use vox_core::{Palette, Rgba};

#[derive(Debug, thiserror::Error)]
pub enum PalettePngError {
    #[error("image decode failed: {0}")]
    Decode(String),
    #[error("palette PNG must be 256x1, got {0}x{1}")]
    BadDimensions(u32, u32),
    #[error("image encode failed: {0}")]
    Encode(String),
}

pub fn parse_palette_png(bytes: &[u8]) -> Result<Palette, PalettePngError> {
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map_err(|e| PalettePngError::Decode(e.to_string()))?;
    parse_palette_image(&img)
}

pub fn parse_palette_image(img: &DynamicImage) -> Result<Palette, PalettePngError> {
    let (w, h) = (img.width(), img.height());
    if (w, h) != (256, 1) {
        return Err(PalettePngError::BadDimensions(w, h));
    }
    let rgba = img.to_rgba8();
    let mut entries = [Rgba::TRANSPARENT; 256];
    for i in 0..255usize {
        let p = rgba.get_pixel(i as u32, 0);
        entries[i + 1] = Rgba::new(p[0], p[1], p[2], p[3]);
    }
    // Pixel 255 is the sentinel; internal palette 0 stays transparent.
    Ok(Palette::from_entries(entries))
}

pub fn palette_to_png(palette: &Palette) -> Result<Vec<u8>, PalettePngError> {
    let mut img = image::RgbaImage::new(256, 1);
    for i in 0..255usize {
        let c = palette.get((i + 1) as u8);
        img.put_pixel(i as u32, 0, image::Rgba([c.r, c.g, c.b, c.a]));
    }
    img.put_pixel(255, 0, image::Rgba([0, 0, 0, 0]));
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png)
        .map_err(|e| PalettePngError::Encode(e.to_string()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_round_trip_on_synthetic() {
        // Truly synthetic: encode our own palette, decode, compare.
        // (The shipped pal0.png is covered by the env-gated
        // shipped_bundle_palettes_parse_when_present test.)
        let mut pal = Palette::default();
        pal.set(1, Rgba::new(255, 255, 255, 255));
        pal.set(200, Rgba::new(12, 34, 56, 255));
        let out = palette_to_png(&pal).unwrap();
        let back = parse_palette_png(&out).unwrap();
        assert_eq!(back, pal);
    }

    #[test]
    fn rejects_wrong_dimensions() {
        let img = DynamicImage::ImageRgba8(image::RgbaImage::new(4, 4));
        assert!(parse_palette_image(&img).is_err());
    }

    #[test]
    fn shipped_bundle_palettes_parse_when_present() {
        // Local proof against the reference bundle's pal0-3.png
        // (VOX_FIXTURES_DIR/../palette); skipped when unavailable.
        let Ok(dir) = std::env::var("VOX_FIXTURES_DIR") else {
            return;
        };
        let pal_dir = std::path::Path::new(&dir)
            .parent()
            .map(|p| p.join("palette"));
        let Some(pal_dir) = pal_dir else { return };
        let mut checked = 0usize;
        for i in 0..4 {
            let path = pal_dir.join(format!("pal{i}.png"));
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let pal =
                parse_palette_png(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            // Shipped palettes are fully populated 256-entry ramps.
            assert!(pal.entries().iter().take(16).any(|c| c.a == 255));
            checked += 1;
        }
        assert!(checked > 0, "no pal*.png in {}", pal_dir.display());
    }
}
