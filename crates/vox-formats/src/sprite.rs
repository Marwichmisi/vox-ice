//! Image sprite import (PNG/JPEG): a flat model one voxel deep.
//!
//! The reference imports images as models/patterns (drag-drop) and JPEG
//! screenshots since 0.99.5. Vox Ice converts an image to a
//! `(width, 1, height)` model (top row = max z), appending new colors to
//! the palette (≤255) and nearest-matching once the palette is full.
//! Fully transparent pixels (alpha < 128) become empty voxels.

use image::{DynamicImage, ImageFormat};
use vox_core::{Model, Palette, Rgba};

#[derive(Debug, thiserror::Error)]
pub enum SpriteError {
    #[error("image decode failed: {0}")]
    Decode(String),
    #[error("sprite {0}x{1} exceeds the 256-per-axis canvas")]
    TooLarge(u32, u32),
    #[error(transparent)]
    Model(#[from] vox_core::model::ModelError),
}

pub(crate) fn nearest_or_append(palette: &mut Palette, used: &mut [bool; 256], c: Rgba) -> u8 {
    for (i, entry) in palette.entries().iter().enumerate().skip(1) {
        if *entry == c {
            used[i] = true;
            return i as u8;
        }
    }
    for (i, slot_used) in used.iter_mut().enumerate().skip(1) {
        if !*slot_used {
            palette.set(i as u8, c);
            *slot_used = true;
            return i as u8;
        }
    }
    // Palette full: nearest RGB match among used slots.
    let mut best = 1usize;
    let mut best_d = u32::MAX;
    for (i, slot_used) in used.iter().enumerate().skip(1) {
        if !slot_used {
            continue;
        }
        let p = palette.get(i as u8);
        let d = (p.r as i32 - c.r as i32).pow(2)
            + (p.g as i32 - c.g as i32).pow(2)
            + (p.b as i32 - c.b as i32).pow(2);
        if (d as u32) < best_d {
            best_d = d as u32;
            best = i;
        }
    }
    best as u8
}

/// Convert a decoded RGBA image into a flat model, mutating `palette`
/// by appending new colors as needed.
pub fn image_to_sprite_model(
    img: &image::RgbaImage,
    palette: &mut Palette,
) -> Result<Model, SpriteError> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || w > 256 || h > 256 {
        return Err(SpriteError::TooLarge(w, h));
    }
    let mut used = [false; 256];
    for (i, entry) in palette.entries().iter().enumerate().skip(1) {
        if *entry != Rgba::TRANSPARENT {
            used[i] = true;
        }
    }
    let mut model = Model::new([w, 1, h])?;
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            if p[3] < 128 {
                continue;
            }
            let c = Rgba::new(p[0], p[1], p[2], p[3]);
            let idx = nearest_or_append(palette, &mut used, c);
            model.set(x, 0, h - 1 - y, idx)?;
        }
    }
    Ok(model)
}

pub fn parse_sprite(
    bytes: &[u8],
    format: ImageFormat,
    palette: &mut Palette,
) -> Result<Model, SpriteError> {
    let img: DynamicImage = image::load_from_memory_with_format(bytes, format)
        .map_err(|e| SpriteError::Decode(e.to_string()))?;
    image_to_sprite_model(&img.to_rgba8(), palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprite_from_synthetic_image() {
        let mut img = image::RgbaImage::new(2, 2);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(1, 1, image::Rgba([0, 0, 255, 0])); // transparent
        let mut pal = Palette::default();
        let m = image_to_sprite_model(&img, &mut pal).unwrap();
        assert_eq!(m.voxel_count(), 1);
        assert_eq!(m.get(0, 0, 1).unwrap(), 1); // top row -> z=1
        assert_eq!(pal.get(1), Rgba::new(255, 0, 0, 255));
    }

    #[test]
    fn jpeg_sprite_imports_opaque() {
        use image::{DynamicImage, ImageFormat};
        let mut img = image::RgbaImage::new(3, 2);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(2, 1, image::Rgba([0, 0, 255, 255]));
        let mut buf: Vec<u8> = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut buf), ImageFormat::Jpeg)
            .unwrap();
        let mut pal = Palette::default();
        let m = parse_sprite(&buf, ImageFormat::Jpeg, &mut pal).unwrap();
        assert_eq!(m.size(), [3, 1, 2]);
        assert_eq!(m.voxel_count(), 6, "JPEG has no alpha: all pixels opaque");
    }
}
