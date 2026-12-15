//! Mesh exports: Wavefront OBJ (+MTL + palette PNG) and ASCII PLY.
//!
//! Format anchors (observed literals in the reference binary, audit §02):
//! OBJ uses one material named `palette`, a `map_Kd` palette PNG (256×1),
//! `v/vn/vt/f` triples; PLY is ASCII 1.0 with `property uchar red/green/blue`
//! and `property list uchar int vertex_index` faces. Coordinate conversions
//! are explicit options (`io_obj`/`io_ply` in the reference config):
//! `XYZ` = Z-up passthrough, `XZ-Y` = Y-up `(x, z, -y)` (a proper rotation).
//!
//! Voxel faces between two occupied voxels are culled. Marching-cubes
//! smoothing (`mc`) is a separate, later exporter — this module exports
//! exact voxel cubes, it does not pretend to be an isosurface.

use std::collections::HashMap;

use vox_core::{Document, Model};

/// Shared export options (mirror the reference `io_obj`/`io_ply` blocks).
#[derive(Clone, Copy, Debug)]
pub struct MeshOptions {
    pub scale: f32,
    /// true = `XZ-Y` (Y-up), false = `XYZ` (Z-up).
    pub y_up: bool,
    /// true = clockwise winding (reference `cw = 1`).
    pub cw: bool,
}

impl Default for MeshOptions {
    fn default() -> Self {
        Self {
            scale: 0.1,
            y_up: true,
            cw: false,
        }
    }
}

pub(crate) fn map_point(p: [i32; 3], y_up: bool) -> [i32; 3] {
    let [x, y, z] = p;
    if y_up {
        [x, z, -y]
    } else {
        [x, y, z]
    }
}

fn fmt_coord(p: [i32; 3], y_up: bool, scale: f32) -> (f32, f32, f32) {
    let m = map_point(p, y_up);
    (
        m[0] as f32 * scale,
        m[1] as f32 * scale,
        m[2] as f32 * scale,
    )
}

/// The six faces of a unit cube at integer corner offsets, CCW from outside.
/// Each face: (neighbour delta, 4 corner offsets in winding order).
pub(crate) const FACES: [([i32; 3], [[i32; 3]; 4]); 6] = [
    ([0, 0, 1], [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]),
    ([0, 0, -1], [[0, 1, 0], [1, 1, 0], [1, 0, 0], [0, 0, 0]]),
    ([1, 0, 0], [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]]),
    ([-1, 0, 0], [[0, 1, 0], [0, 0, 0], [0, 0, 1], [0, 1, 1]]),
    ([0, 1, 0], [[1, 1, 0], [0, 1, 0], [0, 1, 1], [1, 1, 1]]),
    ([0, -1, 0], [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]]),
];

fn neighbor(model: &Model, x: i32, y: i32, z: i32) -> u8 {
    let [sx, sy, sz] = model.size();
    if x < 0 || y < 0 || z < 0 || x as u32 >= sx || y as u32 >= sy || z as u32 >= sz {
        return 0;
    }
    model.get(x as u32, y as u32, z as u32).unwrap_or(0)
}

/// One emitted quad: four corner points (pre-transform integer lattice),
/// the palette index of the owning voxel, and the outward normal delta.
struct Quad {
    corners: [[i32; 3]; 4],
    index: u8,
    normal: [i32; 3],
}

fn collect_quads(model: &Model) -> Vec<Quad> {
    let mut quads = Vec::new();
    for v in model.voxels() {
        let (x, y, z) = (v.x as i32, v.y as i32, v.z as i32);
        for &(delta, corners) in &FACES {
            if neighbor(model, x + delta[0], y + delta[1], z + delta[2]) != 0 {
                continue;
            }
            let mut pts = [[0i32; 3]; 4];
            for (i, c) in corners.iter().enumerate() {
                pts[i] = [x + c[0], y + c[1], z + c[2]];
            }
            quads.push(Quad {
                corners: pts,
                index: v.index,
                normal: delta,
            });
        }
    }
    quads
}

fn maybe_flip(pts: &mut [[i32; 3]; 4], flip: bool) {
    if flip {
        pts.reverse();
    }
}

/// Export the whole document (all models at their own origin) as OBJ.
/// Returns (obj_text, mtl_text); the palette PNG comes from
/// [`crate::palette_png::palette_to_png`].
pub fn export_obj(doc: &Document, name: &str, opts: &MeshOptions) -> (String, String) {
    let mut obj = String::from("# Vox Ice OBJ export (MagicaVoxel-compatible conventions)\n");
    obj.push_str(&format!("mtllib {name}.mtl\n"));
    let mut mtl = String::from("# Vox Ice palette material\nnewmtl palette\nKa 1.000 1.000 1.000\nKd 1.000 1.000 1.000\nKs 0.000 0.000 0.000\n");
    mtl.push_str(&format!("map_Kd {name}.png\n"));

    // Palette UVs: one texcoord per palette index 1..=255 on the 256x1 line.
    for idx in 1..=255u16 {
        let u = (idx as f32 - 0.5) / 256.0;
        obj.push_str(&format!("vt {u:.6} 0.500000\n"));
    }
    // Six normals (transformed), in FACES order.
    for &(delta, _) in &FACES {
        let m = map_point(delta, opts.y_up);
        obj.push_str(&format!("vn {} {} {}\n", m[0], m[1], m[2]));
    }

    let mut verts: HashMap<[i32; 3], usize> = HashMap::new();
    let mut faces_text = String::new();
    for model in &doc.models {
        for mut q in collect_quads(model) {
            maybe_flip(&mut q.corners, opts.cw);
            let normal_id = FACES.iter().position(|(d, _)| *d == q.normal).unwrap() + 1;
            let mut ids = [0usize; 4];
            for (i, corner) in q.corners.iter().enumerate() {
                let key = map_point(*corner, opts.y_up);
                ids[i] = match verts.get(&key) {
                    Some(&id) => id,
                    None => {
                        let id = verts.len() + 1;
                        verts.insert(key, id);
                        id
                    }
                };
            }
            let vt = q.index as usize;
            faces_text.push_str(&format!(
                "f {}/{vt}/{normal_id} {}/{vt}/{normal_id} {}/{vt}/{normal_id} {}/{vt}/{normal_id}\n",
                ids[0], ids[1], ids[2], ids[3]
            ));
        }
    }
    // Vertices were assigned ids during the walk; emit them in id order.
    let mut ordered: Vec<([i32; 3], usize)> = verts.into_iter().collect();
    ordered.sort_by_key(|&(_, id)| id);
    for (p, _) in &ordered {
        let (x, y, z) = fmt_coord(*p, false, opts.scale); // already mapped key
        obj.push_str(&format!("v {x:.6} {y:.6} {z:.6}\n"));
    }
    obj.push_str("usemtl palette\n");
    obj.push_str(&faces_text);
    (obj, mtl)
}

/// Export as ASCII PLY with per-vertex colors taken from the palette.
/// Vertices are keyed by (point, color) because PLY colors live on vertices.
pub fn export_ply(doc: &Document, opts: &MeshOptions) -> String {
    let mut verts: HashMap<([i32; 3], u8), usize> = HashMap::new();
    let mut faces: Vec<([usize; 4], u8)> = Vec::new();
    let mut vert_lines: Vec<String> = Vec::new();
    for model in &doc.models {
        for mut q in collect_quads(model) {
            maybe_flip(&mut q.corners, opts.cw);
            let mut ids = [0usize; 4];
            for (i, corner) in q.corners.iter().enumerate() {
                let key = (map_point(*corner, opts.y_up), q.index);
                let id = *verts.entry(key).or_insert_with(|| {
                    let c = doc.palette.get(q.index);
                    let (x, y, z) = fmt_coord(key.0, false, opts.scale);
                    vert_lines.push(format!("{x:.6} {y:.6} {z:.6} {} {} {}", c.r, c.g, c.b));
                    vert_lines.len() - 1
                });
                ids[i] = id;
            }
            faces.push((ids, q.index));
        }
    }
    let mut ply = String::from("ply\nformat ascii 1.0\ncomment : Vox Ice exporter\n");
    ply.push_str(&format!("element vertex {}\n", vert_lines.len()));
    ply.push_str("property float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\n");
    ply.push_str(&format!("element face {}\n", faces.len()));
    ply.push_str("property list uchar int vertex_index\nend_header\n");
    for line in &vert_lines {
        ply.push_str(line);
        ply.push('\n');
    }
    for (ids, _) in &faces {
        ply.push_str(&format!("4 {} {} {} {}\n", ids[0], ids[1], ids[2], ids[3]));
    }
    ply
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::Rgba;

    fn tiny_doc() -> Document {
        let mut doc = Document::default();
        let mut m = Model::new([1, 1, 1]).unwrap();
        m.set(0, 0, 0, 3).unwrap();
        doc.models.push(m);
        doc.palette.set(3, Rgba::new(255, 0, 0, 255));
        doc
    }

    #[test]
    fn single_cube_obj_has_six_faces_and_eight_verts() {
        let (obj, mtl) = export_obj(&tiny_doc(), "tiny", &MeshOptions::default());
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 8);
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 6);
        assert!(obj.contains("usemtl palette"));
        assert!(mtl.contains("map_Kd tiny.png"));
    }

    #[test]
    fn adjacent_voxels_cull_shared_face() {
        let mut doc = tiny_doc();
        doc.models[0] = Model::new([2, 1, 1]).unwrap();
        doc.models[0].set(0, 0, 0, 3).unwrap();
        doc.models[0].set(1, 0, 0, 3).unwrap();
        let (obj, _) = export_obj(&doc, "pair", &MeshOptions::default());
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 10);
    }

    #[test]
    fn ply_header_and_counts() {
        let ply = export_ply(&tiny_doc(), &MeshOptions::default());
        assert!(ply.contains("format ascii 1.0"));
        assert!(ply.contains("element vertex 8"));
        assert!(ply.contains("element face 6"));
        assert!(ply.contains("255 0 0"));
    }
}
