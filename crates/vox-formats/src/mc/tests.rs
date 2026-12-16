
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
