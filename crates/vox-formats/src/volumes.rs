//! Volumetric & image exports defined by the reference `io_*` config
//! blocks (audit §02): point clouds (`io_point`), separated cubes
//! (`io_cube`, margin), 2D sprites (`io_2d`), isometric sprites
//! (`io_iso`) and slice images (`o slice`).
//!
//! The 2D and ISO rasterizers are pixel-exact transcriptions of the
//! reference algorithms established by REA/Ghidra analysis
//! (`docs/reverse/08-rea-iso2d.md` §1–§2) and live in [`crate::iso`]
//! and [`crate::sprite2d`]; they are re-exported here for call-site
//! compatibility. PNG *file bytes* may differ (encoder internals are
//! unverifiable, §7.1 of the report); pixel data is exact.

use image::{DynamicImage, ImageFormat};
use vox_core::Document;

use crate::mesh::{map_point as mesh_map_point, MeshOptions, FACES};

pub use crate::iso::{export_iso_png, export_iso_png_ex, IsoParams};
pub use crate::sprite2d::export_sprite_2d_png;

#[derive(Debug, thiserror::Error)]
pub enum VolumesError {
    #[error("png encode failed: {0}")]
    Encode(String),
    #[error("document has no models")]
    NoModels,
    #[error("model has no voxels")]
    EmptyModel,
}

pub(crate) fn encode_png(img: image::RgbaImage) -> Result<Vec<u8>, VolumesError> {
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png)
        .map_err(|e| VolumesError::Encode(e.to_string()))?;
    Ok(out)
}

fn map_f(p: [f32; 3], y_up: bool) -> [f32; 3] {
    let [x, y, z] = p;
    if y_up {
        [x, z, -y]
    } else {
        [x, y, z]
    }
}

/// `io_point`: one PLY vertex per occupied voxel at its centre
/// (+ `sample_offset`), palette color attached.
pub fn export_points_ply(doc: &Document, opts: &MeshOptions, sample_offset: [f32; 3]) -> String {
    let mut verts: Vec<String> = Vec::new();
    for model in &doc.models {
        for v in model.voxels() {
            let p = map_f(
                [
                    v.x as f32 + 0.5 + sample_offset[0],
                    v.y as f32 + 0.5 + sample_offset[1],
                    v.z as f32 + 0.5 + sample_offset[2],
                ],
                opts.y_up,
            );
            let c = doc.palette.get(v.index);
            verts.push(format!(
                "{:.6} {:.6} {:.6} {} {} {}",
                p[0] * opts.scale,
                p[1] * opts.scale,
                p[2] * opts.scale,
                c.r,
                c.g,
                c.b
            ));
        }
    }
    let mut ply = String::from("ply\nformat ascii 1.0\ncomment : Vox Ice point cloud export\n");
    ply.push_str(&format!("element vertex {}\n", verts.len()));
    ply.push_str("property float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\n");
    ply.push_str("element face 0\nproperty list uchar int vertex_index\nend_header\n");
    for line in verts {
        ply.push_str(&line);
        ply.push('\n');
    }
    ply
}

/// `io_cube`: OBJ with one shrunk cube per voxel (gap = `margin` × voxel
/// size, config default 0.1), palette material and UVs like `mesh::export_obj`.
pub fn export_cubes_obj(
    doc: &Document,
    name: &str,
    margin: f32,
    opts: &MeshOptions,
) -> (String, String) {
    let margin = margin.clamp(0.0, 0.9);
    let half_gap = margin / 2.0;
    let mut obj = String::from("# Vox Ice cubes export (io_cube)\n");
    obj.push_str(&format!("mtllib {name}.mtl\n"));
    let mut mtl =
        String::from("# Vox Ice palette material\nnewmtl palette\nKd 1.000 1.000 1.000\n");
    mtl.push_str(&format!("map_Kd {name}.png\n"));
    for idx in 1..=255u16 {
        obj.push_str(&format!("vt {:.6} 0.500000\n", (idx as f32 - 0.5) / 256.0));
    }
    for &(delta, _) in &FACES {
        let m = mesh_map_point(delta, opts.y_up);
        obj.push_str(&format!("vn {} {} {}\n", m[0], m[1], m[2]));
    }
    let mut vert_id = 0usize;
    // Per-voxel cube emission (faces share this voxel's corners).
    let mut out_faces = String::new();
    for model in &doc.models {
        for v in model.voxels() {
            let lo = [
                v.x as f32 + half_gap,
                v.y as f32 + half_gap,
                v.z as f32 + half_gap,
            ];
            let hi = [
                v.x as f32 + 1.0 - half_gap,
                v.y as f32 + 1.0 - half_gap,
                v.z as f32 + 1.0 - half_gap,
            ];
            let mut id_of: std::collections::HashMap<[u32; 3], usize> =
                std::collections::HashMap::new();
            for &(delta, corners) in &FACES {
                let normal_id = FACES.iter().position(|(d, _)| *d == delta).unwrap() + 1;
                let mut line_ids = [0usize; 4];
                for (i, c) in corners.iter().enumerate() {
                    let key = [c[0] as u32, c[1] as u32, c[2] as u32];
                    let id = *id_of.entry(key).or_insert_with(|| {
                        vert_id += 1;
                        let p = [
                            if c[0] == 0 { lo[0] } else { hi[0] },
                            if c[1] == 0 { lo[1] } else { hi[1] },
                            if c[2] == 0 { lo[2] } else { hi[2] },
                        ];
                        let mp = map_f(p, opts.y_up);
                        obj.push_str(&format!(
                            "v {:.6} {:.6} {:.6}\n",
                            mp[0] * opts.scale,
                            mp[1] * opts.scale,
                            mp[2] * opts.scale
                        ));
                        vert_id
                    });
                    line_ids[i] = id;
                }
                let mut ids4 = line_ids;
                if opts.cw {
                    ids4.reverse();
                }
                out_faces.push_str(&format!(
                    "f {}/{}/{normal_id} {}/{}/{normal_id} {}/{}/{normal_id} {}/{}/{normal_id}\n",
                    ids4[0], v.index, ids4[1], v.index, ids4[2], v.index, ids4[3], v.index
                ));
            }
        }
    }
    obj.push_str("usemtl palette\n");
    obj.push_str(&out_faces);
    (obj, mtl)
}

/// `o slice`: PNG of size `(width, height × depth)` — one horizontal band
/// per y-slice, z flipped so +z is up within each band.
pub fn export_slice_png(doc: &Document) -> Result<Vec<u8>, VolumesError> {
    let model = doc.models.first().ok_or(VolumesError::NoModels)?;
    let [sx, sy, sz] = model.size();
    let mut img = image::RgbaImage::new(sx, sy * sz);
    for v in model.voxels() {
        let c = doc.palette.get(v.index);
        let x = v.x as u32;
        let y_px = (sz - 1 - v.z as u32) + v.y as u32 * sz;
        img.put_pixel(x, y_px, image::Rgba([c.r, c.g, c.b, c.a]));
    }
    encode_png(img)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::Model;

    fn tiny() -> Document {
        let mut doc = Document::default();
        let mut m = Model::new([2, 1, 2]).unwrap();
        m.set(0, 0, 0, 2).unwrap();
        m.set(1, 0, 1, 3).unwrap();
        doc.models.push(m);
        doc.palette.set(2, vox_core::Rgba::new(200, 0, 0, 255));
        doc.palette.set(3, vox_core::Rgba::new(0, 0, 200, 255));
        doc
    }

    #[test]
    fn points_and_cubes_counts() {
        let ply = export_points_ply(&tiny(), &MeshOptions::default(), [0.0; 3]);
        assert!(ply.contains("element vertex 2"));
        let (obj, _) = export_cubes_obj(&tiny(), "t", 0.1, &MeshOptions::default());
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 12);
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 16);
    }

    #[test]
    fn slice_encodes() {
        assert!(export_slice_png(&tiny()).unwrap().starts_with(b"\x89PNG"));
    }
}
