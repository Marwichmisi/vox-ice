//! Volumetric & image exports defined by the reference `io_*` config
//! blocks (audit §02): point clouds (`io_point`), separated cubes
//! (`io_cube`, margin), 2D sprites (`io_2d`), isometric sprites
//! (`io_iso`) and slice images (`o slice`).
//!
//! Exact pixel-for-pixel semantics of the reference rasterizers are not
//! observable without running it, so these exporters implement the
//! documented parameters with the simplest faithful interpretation and
//! say so here: 2D sprite = front projection (nearest voxel along +y),
//! iso = 2:1 cube tiles with the config's top/left/right light factors,
//! slice = `(width, height × depth)` stacking per the changelog.
//! Formats whose byte layout is *not* observable (ACT/XRAW/QB/SLAB and
//! marching-cubes tables) are deliberately not guessed here.

use image::{DynamicImage, ImageFormat};
use vox_core::{Document, Rgba};

use crate::mesh::{map_point, MeshOptions, FACES};

#[derive(Debug, thiserror::Error)]
pub enum VolumesError {
    #[error("png encode failed: {0}")]
    Encode(String),
    #[error("document has no models")]
    NoModels,
}

/// One projected iso view: (px,py,index,depth-key) per voxel + canvas size.
type IsoView = (Vec<([i32; 2], u8, i32)>, i32, i32);

fn shade(c: Rgba, f: f32) -> [u8; 4] {
    let s = |v: u8| ((v as f32 * f).round().clamp(0.0, 255.0)) as u8;
    [s(c.r), s(c.g), s(c.b), c.a]
}

fn encode_png(img: image::RgbaImage) -> Result<Vec<u8>, VolumesError> {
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
        let m = map_point(delta, opts.y_up);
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

/// `io_2d`: front-projection sprite (viewer at −y; nearest voxel wins),
/// each voxel a `size`×`size` block (config default 16). `shadow`
/// darkens by depth; `outline` darkens silhouette borders by 40%.
pub fn export_sprite_2d_png(
    doc: &Document,
    size_px: u32,
    shadow: bool,
    outline: bool,
) -> Result<Vec<u8>, VolumesError> {
    let model = doc.models.first().ok_or(VolumesError::NoModels)?;
    let [sx, _sy, sz] = model.size();
    let size_px = size_px.clamp(1, 64);
    let (w, h) = (sx * size_px, sz * size_px);
    // Front projection grid: (x,z) -> (index, y-depth)
    let mut grid: Vec<Vec<Option<(u8, u32)>>> = vec![vec![None; sx as usize]; sz as usize];
    for v in model.voxels() {
        let cell = &mut grid[v.z as usize][v.x as usize];
        let nearer = match *cell {
            None => true,
            Some((_, existing_y)) => (v.y as u32) < existing_y,
        };
        if nearer {
            *cell = Some((v.index, v.y as u32));
        }
    }
    let empty = |x: i32, z: i32| -> bool {
        x < 0 || z < 0 || x as u32 >= sx || z as u32 >= sz || grid[z as usize][x as usize].is_none()
    };
    let mut img = image::RgbaImage::new(w, h);
    for z in 0..sz {
        for x in 0..sx {
            let Some((idx, depth)) = grid[z as usize][x as usize] else {
                continue;
            };
            let base = doc.palette.get(idx);
            let shade_f = if shadow {
                (1.0 - 0.02 * depth as f32).max(0.55)
            } else {
                1.0
            };
            let border = outline
                && (empty(x as i32 - 1, z as i32)
                    || empty(x as i32 + 1, z as i32)
                    || empty(x as i32, z as i32 - 1)
                    || empty(x as i32, z as i32 + 1));
            for py in 0..size_px {
                for px in 0..size_px {
                    let on_border =
                        border && (px == 0 || py == 0 || px == size_px - 1 || py == size_px - 1);
                    let f = if on_border { shade_f * 0.6 } else { shade_f };
                    img.put_pixel(
                        x * size_px + px,
                        (sz - 1 - z) * size_px + py,
                        image::Rgba(shade(base, f)),
                    );
                }
            }
        }
    }
    encode_png(img)
}

/// `io_iso`: isometric sprite sheet. `size` = tile half-width scale
/// (config 1..=8), `height_px` = vertical extrusion per voxel (config
/// default `size*2`), `views` = 1..=4 rotations about z in one strip.
/// Light factors follow the reference defaults (top 1.17, left 0.37,
/// right 0.87 — clamped to ≤1 after multiplication).
pub fn export_iso_png(
    doc: &Document,
    size: u32,
    height_px: u32,
    views: u32,
) -> Result<Vec<u8>, VolumesError> {
    let model = doc.models.first().ok_or(VolumesError::NoModels)?;
    let views = views.clamp(1, 4);
    let size = size.clamp(1, 8);
    let half_w = size as i32; // diamond half width
    let top_h = (size / 2).max(1) as i32; // diamond half height (~2:1)
    let ext = height_px.max(1) as i32;
    let [sx, sy, sz] = model.size();

    // Project one view: returns (points per voxel, canvas w/h, offset).
    let project = |rot: u32| -> IsoView {
        let mut pts: Vec<([i32; 2], u8, i32)> = Vec::new();
        let (mut minx, mut maxx, mut miny, mut maxy) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for v in model.voxels() {
            // Rotation about z by rot*90° in voxel space:
            let (rx, ry) = match rot % 4 {
                0 => (v.x as i32, v.y as i32),
                1 => (v.y as i32, (sx as i32 - 1 - v.x as i32).max(0)),
                2 => (
                    (sx as i32 - 1 - v.x as i32).max(0),
                    (sy as i32 - 1 - v.y as i32).max(0),
                ),
                _ => ((sy as i32 - 1 - v.y as i32).max(0), v.x as i32),
            };
            let px = (rx - ry) * half_w;
            let py = (rx + ry) * top_h - v.z as i32 * ext;
            minx = minx.min(px);
            maxx = maxx.max(px);
            miny = miny.min(py);
            maxy = maxy.max(py);
            pts.push(([px, py], v.index, rx + ry + v.z as i32));
        }
        // Normalize into canvas space (diamond extents included).
        for p in pts.iter_mut() {
            p.0[0] = p.0[0] - minx + half_w;
            p.0[1] = p.0[1] - miny + top_h;
        }
        (pts, maxx - minx + 2 * half_w, maxy - miny + top_h + ext)
    };

    let mut renders: Vec<IsoView> = (0..views).map(project).collect();
    let view_w = renders.iter().map(|r| r.1).max().unwrap_or(0);
    let view_h = renders.iter().map(|r| r.2).max().unwrap_or(0);
    let mut img = image::RgbaImage::new((view_w * views as i32) as u32, view_h as u32);
    let draw_poly = |img: &mut image::RgbaImage, pts: &[(i32, i32)], color: [u8; 4], ox: i32| {
        let minx = pts.iter().map(|p| p.0).min().unwrap_or(0);
        let maxx = pts.iter().map(|p| p.0).max().unwrap_or(0);
        let miny = pts.iter().map(|p| p.1).min().unwrap_or(0);
        let maxy = pts.iter().map(|p| p.1).max().unwrap_or(0);
        for y in miny..=maxy {
            for x in minx..=maxx {
                if point_in_diamond_poly(pts, x, y) {
                    let (px, py) = (x + ox, y);
                    if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height()
                    {
                        img.put_pixel(px as u32, py as u32, image::Rgba(color));
                    }
                }
            }
        }
    };
    for (vi, (pts, _w, _h)) in renders.iter_mut().enumerate() {
        pts.sort_by_key(|p| p.2);
        let ox = vi as i32 * view_w;
        for &([px, py], idx, _) in pts.iter() {
            let base = doc.palette.get(idx);
            // Cube at (px,py) top-centre of the diamond's top vertex at py:
            let top = [
                (px, py),
                (px + half_w, py + top_h),
                (px, py + 2 * top_h),
                (px - half_w, py + top_h),
            ];
            let left = [
                (px - half_w, py + top_h),
                (px, py + 2 * top_h),
                (px, py + 2 * top_h + ext),
                (px - half_w, py + top_h + ext),
            ];
            let right = [
                (px, py + 2 * top_h),
                (px + half_w, py + top_h),
                (px + half_w, py + top_h + ext),
                (px, py + 2 * top_h + ext),
            ];
            draw_poly(&mut img, &left, shade(base, 0.37), ox);
            draw_poly(&mut img, &right, shade(base, 0.87), ox);
            draw_poly(&mut img, &top, shade(base, 1.0), ox);
        }
    }
    let _ = sz;
    encode_png(img)
}

fn point_in_diamond_poly(pts: &[(i32, i32)], x: i32, y: i32) -> bool {
    // Even-odd ray cast (works for the convex quads used here).
    let mut inside = false;
    let n = pts.len();
    for i in 0..n {
        let (x1, y1) = pts[i];
        let (x2, y2) = pts[(i + 1) % n];
        if (y1 > y) != (y2 > y) {
            let xinters = x1 as f32 + (y - y1) as f32 * (x2 - x1) as f32 / (y2 - y1) as f32;
            if (x as f32) < xinters {
                inside = !inside;
            }
        }
    }
    inside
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
    fn images_encode() {
        assert!(export_slice_png(&tiny()).unwrap().starts_with(b"\x89PNG"));
        assert!(export_sprite_2d_png(&tiny(), 4, true, true)
            .unwrap()
            .starts_with(b"\x89PNG"));
        assert!(export_iso_png(&tiny(), 2, 4, 1)
            .unwrap()
            .starts_with(b"\x89PNG"));
        assert!(export_iso_png(&tiny(), 2, 4, 4).unwrap().len() > 100);
    }
}
