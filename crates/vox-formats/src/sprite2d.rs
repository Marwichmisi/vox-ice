//! `io_2d`: front-projection sprite PNG, pixel-exact per
//! REA/Ghidra analysis (`0x140094df0` wrapper, core `0x14006a9b0`;
//! `docs/reverse/08-rea-iso2d.md` §2).
//!
//! Projection collapses `y` (`depth = 256 - y`, strict `<`, list
//! order wins ties) onto full model dims `SX*size x SZ*size`;
//! pixels copy their block origin. The shadow pass bilinearly
//! interpolates corner ranks `1 + sum(neighbours <= D0)` and shifts
//! each channel by `-55 + interp*0.25*55`. The outline pass paints
//! opaque black on the image border, next to an empty cell, or on
//! a depth cliff (centre cell not frontmost). The buffer is flipped
//! vertically at export (final top row is `z = SZ-1`).

use vox_core::Document;

use crate::volumes::{encode_png, VolumesError};

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Export the first model as a 2D sprite PNG. `size_px` follows the
/// reference loader clamp: `<= 0 -> 1`, else at most 32.
pub fn export_sprite_2d_png(
    doc: &Document,
    size_px: u32,
    shadow: bool,
    outline: bool,
) -> Result<Vec<u8>, VolumesError> {
    let model = doc.models.first().ok_or(VolumesError::NoModels)?;
    let [sx, _sy, sz] = model.size();
    let size = if size_px == 0 { 1 } else { size_px.min(32) } as i32;
    let (sx_i, sz_i) = (sx as i32, sz as i32);
    let (w, h) = (sx_i * size, sz_i * size);

    // Depth/index grids over (x,z); viewer at -y wins, strictly.
    let mut depth = vec![0i32; (sx_i * sz_i) as usize];
    let mut index = vec![0u8; (sx_i * sz_i) as usize];
    let mut any = false;
    for v in model.voxels() {
        any = true;
        let cell = (v.z as i32 * sx_i + v.x as i32) as usize;
        let key = 256 - v.y as i32;
        if depth[cell] < key {
            depth[cell] = key;
            index[cell] = v.index;
        }
    }
    if !any {
        return Err(VolumesError::EmptyModel);
    }
    let depth_at = |x: i32, z: i32| -> i32 {
        let cx = x.clamp(0, sx_i - 1);
        let cz = z.clamp(0, sz_i - 1);
        depth[(cz * sx_i + cx) as usize]
    };

    // Pre-flip buffer: block-origin pixels expanded to full blocks.
    let mut buf = vec![[0u8; 4]; (w * h).max(0) as usize];
    for z in 0..sz_i {
        for x in 0..sx_i {
            let cell = (z * sx_i + x) as usize;
            if depth[cell] == 0 {
                continue;
            }
            let c = doc.palette.get(index[cell]);
            let origin = [c.r, c.g, c.b, c.a];
            for py in z * size..(z + 1) * size {
                for px in x * size..(x + 1) * size {
                    buf[(py * w + px) as usize] = origin;
                }
            }
        }
    }

    // Shadow pass (§2.2): bilinear corner ranks, edge-clamped.
    if shadow {
        for py in 0..h {
            for px in 0..w {
                let (vx, vz) = (px / size, py / size);
                let d0 = depth_at(vx, vz);
                if d0 == 0 {
                    continue;
                }
                let fx = (px % size) as f32 / size as f32;
                let fy = (py % size) as f32 / size as f32;
                let b = |dx: i32, dz: i32| -> f32 {
                    if depth_at(vx + dx, vz + dz) <= d0 {
                        1.0
                    } else {
                        0.0
                    }
                };
                let c00 = 1.0 + b(-1, 0) + b(0, -1) + b(-1, -1);
                let c10 = 1.0 + b(1, 0) + b(0, -1) + b(1, -1);
                let c01 = 1.0 + b(-1, 0) + b(0, 1) + b(-1, 1);
                let c11 = 1.0 + b(1, 0) + b(0, 1) + b(1, 1);
                let interp = lerp(lerp(c00, c10, fx), lerp(c01, c11, fx), fy);
                let shade = interp * 0.25 * 55.0;
                let i = (py * w + px) as usize;
                for c in &mut buf[i][..3] {
                    *c = ((*c as f32 - 55.0) + shade).floor().clamp(0.0, 255.0) as u8;
                }
                buf[i][3] = 255;
            }
        }
    }

    // Outline pass (§2.3): per pixel, whole blocks at a cliff/border.
    if outline {
        for py in 0..h {
            for px in 0..w {
                let (vx, vz) = (px / size, py / size);
                let d0 = depth_at(vx, vz);
                if d0 == 0 {
                    continue;
                }
                let border = px == 0 || py == 0 || px == w - 1 || py == h - 1;
                let mut black = border;
                if !black {
                    for dz in -1..=1 {
                        for dx in -1..=1 {
                            if dx == 0 && dz == 0 {
                                continue;
                            }
                            let nd = depth_at(vx + dx, vz + dz);
                            if nd == 0 || d0 < nd {
                                black = true;
                            }
                        }
                    }
                }
                if black {
                    buf[(py * w + px) as usize] = [0, 0, 0, 255];
                }
            }
        }
    }

    // Final vertical flip (exporter row swap, §2.1).
    let mut img = image::RgbaImage::new(w.max(0) as u32, h.max(0) as u32);
    for y in 0..h.max(0) as u32 {
        for x in 0..w.max(0) as u32 {
            let pre = buf[(((h - 1 - y as i32) * w) + x as i32) as usize];
            img.put_pixel(x, y, image::Rgba(pre));
        }
    }
    encode_png(img)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{Model, Rgba};

    fn decode(png: &[u8]) -> image::RgbaImage {
        image::load_from_memory(png).unwrap().to_rgba8()
    }

    #[test]
    fn front_voxel_wins_and_blocks_expand() {
        let mut doc = Document::default();
        let mut m = Model::new([1, 3, 1]).unwrap();
        m.set(0, 2, 0, 2).unwrap(); // back, red
        m.set(0, 0, 0, 3).unwrap(); // front (small y), blue
        doc.models.push(m);
        doc.palette.set(2, Rgba::new(200, 0, 0, 255));
        doc.palette.set(3, Rgba::new(0, 0, 200, 255));
        let img = decode(&export_sprite_2d_png(&doc, 4, false, false).unwrap());
        assert_eq!(img.dimensions(), (4, 4));
        assert!(img.pixels().all(|p| p.0 == [0, 0, 200, 255]));
    }

    #[test]
    fn flip_puts_top_z_first() {
        let mut doc = Document::default();
        let mut m = Model::new([1, 1, 2]).unwrap();
        m.set(0, 0, 0, 2).unwrap();
        m.set(0, 0, 1, 3).unwrap();
        doc.models.push(m);
        doc.palette.set(2, Rgba::new(200, 0, 0, 255));
        doc.palette.set(3, Rgba::new(0, 0, 200, 255));
        let img = decode(&export_sprite_2d_png(&doc, 2, false, false).unwrap());
        // Final top row = z=1 (blue), bottom = z=0 (red).
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 200, 255]);
        assert_eq!(img.get_pixel(0, 3).0, [200, 0, 0, 255]);
    }

    #[test]
    fn shadow_darkens_by_missing_rank() {
        // Centre cell (1,1) at y=5 (D=251); left neighbour front
        // y=0 (D=256) removes one rank at the block-origin pixel:
        // C00=3, shade=41.25, channel' = floor(c-55+41.25) = c-14.
        let mut doc = Document::default();
        let mut m = Model::new([3, 6, 3]).unwrap();
        m.set(1, 5, 1, 2).unwrap();
        m.set(0, 0, 1, 3).unwrap();
        doc.models.push(m);
        doc.palette.set(2, Rgba::new(100, 150, 200, 255));
        doc.palette.set(3, Rgba::new(90, 80, 70, 255));
        let img = decode(&export_sprite_2d_png(&doc, 4, true, false).unwrap());
        // Pre-flip block origin of centre cell: (4,4); H=12 -> final (4,7).
        assert_eq!(img.get_pixel(4, 7).0, [86, 136, 186, 255]);
        // Front cell is frontmost everywhere: flat, unchanged.
        // Pre-flip origin (0,4) -> final (0,7).
        assert_eq!(img.get_pixel(0, 7).0, [90, 80, 70, 255]);
        // Empty cell stays transparent.
        assert_eq!(img.get_pixel(11, 0).0, [0, 0, 0, 0]);
    }

    #[test]
    fn outline_blacks_cliff_block_but_not_flat_interior() {
        // Full 3x3 wall at y=5 except centre-left front at y=0.
        let mut doc = Document::default();
        let mut m = Model::new([3, 6, 3]).unwrap();
        for x in 0..3u32 {
            for z in 0..3u32 {
                m.set(x, 5, z, 2).unwrap();
            }
        }
        m.set(0, 0, 1, 3).unwrap();
        doc.models.push(m);
        doc.palette.set(2, Rgba::new(100, 100, 100, 255));
        doc.palette.set(3, Rgba::new(10, 20, 30, 255));
        let img = decode(&export_sprite_2d_png(&doc, 2, false, true).unwrap());
        // Centre cell (1,1): D0=251 < left neighbour 256 -> whole
        // block black. Pre-flip block px 2..4, py 2..4; H=6.
        assert_eq!(img.get_pixel(2, 2).0, [0, 0, 0, 255]); // pre (2,3)
        assert_eq!(img.get_pixel(3, 3).0, [0, 0, 0, 255]); // pre (3,2)
                                                           // Front cell (0,1): interior pixel px=1 (not image border),
                                                           // py pre = 3 -> final 2: original colour kept. Its block
                                                           // edge column px=0 is image border -> black.
        assert_eq!(img.get_pixel(1, 2).0, [10, 20, 30, 255]);
        assert_eq!(img.get_pixel(0, 2).0, [0, 0, 0, 255]);
    }

    #[test]
    fn size_clamped_to_32_and_empty_rejected() {
        let mut doc = Document::default();
        let mut m = Model::new([2, 1, 1]).unwrap();
        m.set(0, 0, 0, 2).unwrap();
        doc.models.push(m);
        doc.palette.set(2, Rgba::new(1, 2, 3, 255));
        let img = decode(&export_sprite_2d_png(&doc, 64, false, false).unwrap());
        assert_eq!(img.dimensions(), (64, 32), "SX*32 with loader clamp");
        let mut empty = Document::default();
        empty.models.push(Model::new([1, 1, 1]).unwrap());
        assert!(matches!(
            export_sprite_2d_png(&empty, 16, true, false),
            Err(VolumesError::EmptyModel)
        ));
    }
}
