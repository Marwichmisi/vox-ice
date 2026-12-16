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
//! parity and flag here. Multi-colour polygon subdivision follows
//! `docs/reverse/08-rea-iso2d.md` §3.2 exactly (see `mc_subdiv`):
//! monochromatic fans, centroid/centre fans with midpoint splits for
//! bichromatic edges, and the n=4 alternating-quad split.
//!
//! Winding: [`McMesh`] always stores faces in table ("soup") order
//! for the internal rasterizer. The PLY writer applies the
//! reference's file-level rule (§3.4): with effective-CW = 0 (default
//! `cw = 0`, proper axis mapping) each face is written reversed
//! `(i+2, i+1, i)`; `opts.cw` selects the soup order instead.

use vox_core::{Model, Palette};

use crate::mc_subdiv::{subdivide, PolyVertex};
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

pub fn marching_cubes(model: &Model, palette: &Palette, _opts: &MeshOptions) -> McMesh {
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
                    if count >= 3 {
                        // Polygon vertices in table order: edge midpoints
                        // (no interpolation), wrapping-sum colour index.
                        let poly: Vec<PolyVertex> = edges
                            .iter()
                            .map(|&e| {
                                let (a, b) = EDGES[e as usize];
                                let (pa, pb) = (CORNERS[a], CORNERS[b]);
                                PolyVertex {
                                    pos: [
                                        (pa[0] + pb[0]) as f32 / 2.0,
                                        (pa[1] + pb[1]) as f32 / 2.0,
                                        (pa[2] + pb[2]) as f32 / 2.0,
                                    ],
                                    col: corner_byte[a].wrapping_add(corner_byte[b]),
                                }
                            })
                            .collect();
                        // Triangle soup: fresh vertices per triangle,
                        // faces sequential, soup (table) order.
                        for tri in subdivide(&poly) {
                            let base = mesh.verts.len();
                            for (p, cidx) in tri {
                                let world = [
                                    cx as f32 + p[0] - 1.0 + lo[0] as f32,
                                    cy as f32 + p[1] - 1.0 + lo[1] as f32,
                                    cz as f32 + p[2] - 1.0 + lo[2] as f32,
                                ];
                                let col = palette.get(cidx);
                                mesh.verts.push((world, [col.r, col.g, col.b]));
                            }
                            mesh.faces.push([base, base + 1, base + 2]);
                        }
                    }
                    cursor += 1 + count;
                }
            }
        }
    }
    mesh
}

/// Format like C `"%g"` (6 significant digits, trailing zeros
/// stripped): the reference writes vertices with `"%g %g %g ..."`.
fn fmt_g(x: f32) -> String {
    if x == 0.0 {
        return if x.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    if !x.is_finite() {
        return x.to_string();
    }
    // 6 significant digits via scientific form; exponent decides the
    // %g presentation (fixed for -4 <= exp < 6, else exponential).
    let sci = format!("{x:.5e}");
    let (mant, exp_s) = sci.split_once('e').expect("scientific form");
    let exp: i32 = exp_s.parse().expect("exponent");
    let trim = |s: String| {
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s.is_empty() || s == "-" {
            "0".to_string()
        } else {
            s.to_string()
        }
    };
    if (-4..6).contains(&exp) {
        let fixed = format!("{:.*}", (5 - exp).max(0) as usize, x);
        trim(fixed)
    } else {
        let sign = if exp < 0 { "-" } else { "+" };
        format!("{}e{}{:02}", trim(mant.to_string()), sign, exp.abs())
    }
}

/// Export one model as ASCII PLY marching cubes. `opts.y_up` follows the
/// same convention as the OBJ exporter; the reference `io_mc` default is
/// Z-up (`XYZ`), so CLI callers pass `y_up: false` for MC. Face winding
/// in the file follows the reference rule (§3.4): effective-CW 0
/// (`opts.cw == false`, both axis mappings here are proper rotations)
/// writes each face reversed; `opts.cw == true` writes soup order.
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
            fmt_g(mp[0] * opts.scale),
            fmt_g(mp[1] * opts.scale),
            fmt_g(mp[2] * opts.scale),
            col[0],
            col[1],
            col[2]
        ));
    }
    for f in &mesh.faces {
        if opts.cw {
            ply.push_str(&format!("3 {} {} {}\n", f[0], f[1], f[2]));
        } else {
            ply.push_str(&format!("3 {} {} {}\n", f[2], f[1], f[0]));
        }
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
    fn fmt_g_matches_c_g() {
        assert_eq!(fmt_g(0.0), "0");
        assert_eq!(fmt_g(0.3), "0.3");
        assert_eq!(fmt_g(1.5), "1.5");
        assert_eq!(fmt_g(-2.5), "-2.5");
        assert_eq!(fmt_g(100.0), "100");
        assert_eq!(fmt_g(123456.0), "123456");
        assert_eq!(fmt_g(1234567.0), "1.23457e+06");
        assert_eq!(fmt_g(0.0001), "0.0001");
        assert_eq!(fmt_g(0.00001), "1e-05");
    }

    #[test]
    fn ply_faces_reversed_when_cw_false() {
        // §3.4: effective-CW 0 -> faces written (i+2, i+1, i).
        let mut m = Model::new([1, 1, 1]).unwrap();
        m.set(0, 0, 0, 5).unwrap();
        let mut p = Palette::default();
        p.set(5, Rgba::new(10, 20, 30, 255));
        let base = MeshOptions {
            y_up: false,
            ..Default::default()
        };
        let ply = export_mc_ply(&m, &p, &base);
        let first_face = ply.lines().find(|l| l.starts_with("3 ")).unwrap();
        assert_eq!(first_face, "3 2 1 0");
        let cw = MeshOptions { cw: true, ..base };
        let ply_cw = export_mc_ply(&m, &p, &cw);
        let first_cw = ply_cw.lines().find(|l| l.starts_with("3 ")).unwrap();
        assert_eq!(first_cw, "3 0 1 2");
    }

    #[test]
    fn multicolour_cells_use_wrapping_sum_colours() {
        // Two adjacent voxels with different indices: interface cells
        // produce multi-colour polygons. Crossing edges always join an
        // occupied corner to an empty (0) corner, so the emitted
        // wrapping-sum indices are the inside indices 10 and 20; the
        // bichromatic interface polygons must be subdivided, yielding
        // more triangles than the monochrome version of the same shape.
        let mut m = Model::new([2, 1, 1]).unwrap();
        m.set(0, 0, 0, 10).unwrap();
        m.set(1, 0, 0, 20).unwrap();
        let mut p = Palette::default();
        p.set(10, Rgba::new(255, 0, 0, 255));
        p.set(20, Rgba::new(0, 255, 0, 255));
        let mesh = marching_cubes(&m, &p, &MeshOptions::default());
        let colours: std::collections::HashSet<[u8; 3]> = mesh.verts.iter().map(|v| v.1).collect();
        assert!(colours.contains(&[255, 0, 0]), "edge sum 10+0");
        assert!(colours.contains(&[0, 255, 0]), "edge sum 20+0");
        let mut mono = Model::new([2, 1, 1]).unwrap();
        mono.set(0, 0, 0, 10).unwrap();
        mono.set(1, 0, 0, 10).unwrap();
        let mono_mesh = marching_cubes(&mono, &p, &MeshOptions::default());
        assert!(
            mesh.faces.len() > mono_mesh.faces.len(),
            "multi-colour subdivision: {} vs mono {} faces",
            mesh.faces.len(),
            mono_mesh.faces.len()
        );
        assert_eq!(mesh.verts.len(), mesh.faces.len() * 3, "soup invariant");
        for (i, f) in mesh.faces.iter().enumerate() {
            assert_eq!(*f, [3 * i, 3 * i + 1, 3 * i + 2], "sequential soup triples");
        }
    }

    #[test]
    fn empty_model_is_empty_ply() {
        let m = Model::new([2, 2, 2]).unwrap();
        let ply = export_mc_ply(&m, &Palette::default(), &MeshOptions::default());
        assert!(ply.contains("element vertex 0"));
        assert!(ply.contains("element face 0"));
    }
}
