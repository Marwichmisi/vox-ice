//! Marching-cubes PLY export (`io_mc`).
//!
//! Algorithm established by REA/Ghidra analysis (audit
//! `docs/reverse/07-rea-formats.md`): classic 256-case triangulation
//! (table extracted to `mc_tables.rs`), corner inside iff dense byte
//! != 0 on a volume padded by one empty layer around the occupied
//! bounding box, vertices at edge midpoints (no interpolation), and
//! triangle-soup PLY output (sequential vertex triples).
//!
//! Vertex colors replicate the reference behaviour exactly: the stored
//! color index for an edge vertex is the *sum* (wrapping u8) of the two
//! corner indices — a probable upstream bug we reproduce for output
//! parity and flag here. Multi-color polygon subdivision in the
//! reference (centroid splits for 4/5/6-gons) is approximated by fan
//! triangulation; single-color cells match exactly.

use vox_core::{Model, Palette};

use crate::mc_tables::MC_TABLE;
use crate::mesh::MeshOptions;

/// Cube corner offsets, bits 0..7 of the case index.
const CORNERS: [[i32; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];

/// The 12 cube edges as corner-index pairs.
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (4, 6),
    (1, 3),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

fn map_point(p: [f32; 3], y_up: bool) -> [f32; 3] {
    let [x, y, z] = p;
    if y_up {
        [x, z, -y]
    } else {
        [x, y, z]
    }
}

/// Marching-cubes triangle mesh in voxel space (positions unscaled,
/// z-up; `opts` axis/scale applied only by the PLY formatter).
pub struct McMesh {
    pub verts: Vec<([f32; 3], [u8; 3])>,
    pub faces: Vec<[usize; 3]>,
}

pub fn marching_cubes(model: &Model, palette: &Palette, opts: &MeshOptions) -> McMesh {
    let voxels: Vec<_> = model.voxels().collect();
    let mut mesh = McMesh {
        verts: Vec::new(),
        faces: Vec::new(),
    };
    if voxels.is_empty() {
        return mesh;
    }
    let mut lo = [u32::MAX; 3];
    let mut hi = [0u32; 3];
    for v in &voxels {
        lo[0] = lo[0].min(v.x as u32);
        lo[1] = lo[1].min(v.y as u32);
        lo[2] = lo[2].min(v.z as u32);
        hi[0] = hi[0].max(v.x as u32);
        hi[1] = hi[1].max(v.y as u32);
        hi[2] = hi[2].max(v.z as u32);
    }
    // Padded dense grid: bbox + 2 per axis (one empty layer around).
    let dims = [hi[0] - lo[0] + 3, hi[1] - lo[1] + 3, hi[2] - lo[2] + 3];
    let (dx, dy, dz) = (dims[0] as usize, dims[1] as usize, dims[2] as usize);
    let mut dense = vec![0u8; dx * dy * dz];
    for v in &voxels {
        let (x, y, z) = (
            (v.x as u32 - lo[0] + 1) as usize,
            (v.y as u32 - lo[1] + 1) as usize,
            (v.z as u32 - lo[2] + 1) as usize,
        );
        dense[x + dx * (y + dy * z)] = v.index;
    }
    let at = |x: usize, y: usize, z: usize| dense[x + dx * (y + dy * z)];

    for cz in 0..dz - 1 {
        for cy in 0..dy - 1 {
            for cx in 0..dx - 1 {
                let mut corner_byte = [0u8; 8];
                let mut case_idx = 0usize;
                for (ci, c) in CORNERS.iter().enumerate() {
                    let b = at(cx + c[0] as usize, cy + c[1] as usize, cz + c[2] as usize);
                    corner_byte[ci] = b;
                    if b != 0 {
                        case_idx |= 1 << ci;
                    }
                }
                if case_idx == 0 || case_idx == 255 {
                    continue;
                }
                let row = &MC_TABLE[case_idx];
                let mut cursor = 0usize;
                while cursor < 32 && row[cursor] != 0 {
                    let count = row[cursor] as usize;
                    let edges = &row[cursor + 1..cursor + 1 + count];
                    let emit = |e: u8, mesh: &mut McMesh| -> usize {
                        let (a, b) = EDGES[e as usize];
                        let pa = CORNERS[a];
                        let pb = CORNERS[b];
                        let mid = [
                            cx as f32 + (pa[0] + pb[0]) as f32 / 2.0,
                            cy as f32 + (pa[1] + pb[1]) as f32 / 2.0,
                            cz as f32 + (pa[2] + pb[2]) as f32 / 2.0,
                        ];
                        let world = [
                            mid[0] - 1.0 + lo[0] as f32,
                            mid[1] - 1.0 + lo[1] as f32,
                            mid[2] - 1.0 + lo[2] as f32,
                        ];
                        // Reference colour rule: wrapping sum of corner indices.
                        let sum = corner_byte[a].wrapping_add(corner_byte[b]);
                        let col = palette.get(sum);
                        mesh.verts.push((world, [col.r, col.g, col.b]));
                        mesh.verts.len() - 1
                    };
                    if count >= 3 {
                        // Triangle soup (reference form): fresh verts per tri.
                        let mut prev_edge = edges[1];
                        for &e in &edges[2..] {
                            let a = emit(edges[0], &mut mesh);
                            let b = emit(prev_edge, &mut mesh);
                            let c = emit(e, &mut mesh);
                            if opts.cw {
                                mesh.faces.push([c, b, a]);
                            } else {
                                mesh.faces.push([a, b, c]);
                            }
                            prev_edge = e;
                        }
                    }
                    cursor += 1 + count;
                }
            }
        }
    }
    mesh
}

/// Export one model as ASCII PLY marching cubes. `opts.y_up` follows the
/// same convention as the OBJ exporter; the reference `io_mc` default is
/// Z-up (`XYZ`), so CLI callers pass `y_up: false` for MC.
pub fn export_mc_ply(model: &Model, palette: &Palette, opts: &MeshOptions) -> String {
    let mesh = marching_cubes(model, palette, opts);
    let mut ply =
        String::from("ply\nformat ascii 1.0\ncomment : Vox Ice exporter (Marching Cubes)\n");
    ply.push_str(&format!("element vertex {}\n", mesh.verts.len()));
    ply.push_str("property float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\n");
    ply.push_str(&format!("element face {}\n", mesh.faces.len()));
    ply.push_str("property list uchar int vertex_index\nend_header\n");
    for (p, col) in &mesh.verts {
        let mp = map_point(*p, opts.y_up);
        ply.push_str(&format!(
            "{} {} {} {} {} {}\n",
            mp[0] * opts.scale,
            mp[1] * opts.scale,
            mp[2] * opts.scale,
            col[0],
            col[1],
            col[2]
        ));
    }
    for f in &mesh.faces {
        ply.push_str(&format!("3 {} {} {}\n", f[0], f[1], f[2]));
    }
    ply
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::Rgba;

    #[test]
    fn single_voxel_produces_closed_triangle_soup() {
        let mut m = Model::new([1, 1, 1]).unwrap();
        m.set(0, 0, 0, 5).unwrap();
        let mut p = Palette::default();
        p.set(5, Rgba::new(10, 20, 30, 255));
        let opts = MeshOptions {
            y_up: false,
            ..Default::default()
        };
        let ply = export_mc_ply(&m, &p, &opts);
        let nv = ply
            .lines()
            .find(|l| l.starts_with("element vertex"))
            .unwrap();
        let nf = ply.lines().find(|l| l.starts_with("element face")).unwrap();
        let nv: usize = nv.rsplit(' ').next().unwrap().parse().unwrap();
        let nf: usize = nf.rsplit(' ').next().unwrap().parse().unwrap();
        assert!(
            nv >= 24 && nf * 3 == nv,
            "soup invariant: {nv} verts {nf} faces"
        );
        assert!(ply.contains("property list uchar int vertex_index"));
    }

    #[test]
    fn empty_model_is_empty_ply() {
        let m = Model::new([2, 2, 2]).unwrap();
        let ply = export_mc_ply(&m, &Palette::default(), &MeshOptions::default());
        assert!(ply.contains("element vertex 0"));
        assert!(ply.contains("element face 0"));
    }
}
