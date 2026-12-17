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
    let (obj, _) = export_obj(
        &doc,
        "pair",
        &MeshOptions {
            merge_faces: false,
            ..Default::default()
        },
    );
    assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 10);
}

#[test]
fn merge_faces_collapses_coplanar_equal_color() {
    // 3x3x1 plate, single colour: merged surface = 6 rectangles
    // (top, bottom, 4 sides), 8 corner vertices.
    let mut doc = Document::default();
    let mut m = Model::new([3, 3, 1]).unwrap();
    for y in 0..3 {
        for x in 0..3 {
            m.set(x, y, 0, 3).unwrap();
        }
    }
    doc.models.push(m);
    doc.palette.set(3, Rgba::new(255, 0, 0, 255));
    let merged = MeshOptions {
        merge_faces: true,
        ..Default::default()
    };
    let (obj, _) = export_obj(&doc, "plate", &merged);
    assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 6);
    assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 8);
    // Distinct colours never merge across the colour boundary:
    // two side-by-side voxels -> 10 faces even when merging.
    let mut doc2 = tiny_doc();
    doc2.models[0] = Model::new([2, 1, 1]).unwrap();
    doc2.models[0].set(0, 0, 0, 3).unwrap();
    doc2.models[0].set(1, 0, 0, 4).unwrap();
    doc2.palette.set(4, Rgba::new(0, 255, 0, 255));
    let (obj2, _) = export_obj(&doc2, "pair2", &merged);
    assert_eq!(obj2.lines().filter(|l| l.starts_with("f ")).count(), 10);
    // PLY honours the same option.
    let ply = export_ply(&doc, &merged);
    assert!(ply.contains("element face 6"), "{ply}");
}

#[test]
fn selection_model_restricts_to_selected_voxels() {
    let mut m = Model::new([3, 1, 1]).unwrap();
    m.set(0, 0, 0, 3).unwrap();
    m.set(1, 0, 0, 3).unwrap();
    m.set(2, 0, 0, 3).unwrap();
    let sel: std::collections::HashSet<(u8, u8, u8)> = [(1, 0, 0), (2, 0, 0)].into_iter().collect();
    let sub = selection_model(&m, &sel);
    assert_eq!(sub.voxel_count(), 2);
    assert_eq!(sub.get(0, 0, 0).unwrap(), 0);
    assert_eq!(sub.get(1, 0, 0).unwrap(), 3);
}

#[test]
fn ply_header_and_counts() {
    let ply = export_ply(&tiny_doc(), &MeshOptions::default());
    assert!(ply.contains("format ascii 1.0"));
    assert!(ply.contains("element vertex 8"));
    assert!(ply.contains("element face 6"));
    assert!(ply.contains("255 0 0"));
}

#[test]
fn axis_map_parse_and_export_equivalence() {
    assert_eq!(AxisMap::parse("XZ-Y"), Some(AxisMap::xz_y()));
    assert_eq!(AxisMap::parse("xyz"), Some(AxisMap::xyz()));
    assert_eq!(
        AxisMap::parse("-ZXY"),
        Some(AxisMap {
            perm: [2, 0, 1],
            sign: [-1, 1, 1]
        })
    );
    assert_eq!(AxisMap::parse("XY"), None);
    assert_eq!(AxisMap::parse("XXY"), None);
    assert_eq!(AxisMap::parse("ABC"), None);
    assert_eq!(AxisMap::parse(""), None);
    assert!(!AxisMap::xz_y().is_improper());
    assert!(!AxisMap::xyz().is_improper());
    assert!(AxisMap::parse("X-YZ").unwrap().is_improper());
    // Explicit axis == legacy y_up switch, byte-identical OBJ
    // (merge off: merged emission order comes from a HashMap and
    // is intentionally not byte-stable between calls).
    let doc = tiny_doc();
    let (o1, _) = export_obj(
        &doc,
        "t",
        &MeshOptions {
            y_up: false,
            axis: Some(AxisMap::xyz()),
            merge_faces: false,
            ..Default::default()
        },
    );
    let (o2, _) = export_obj(
        &doc,
        "t",
        &MeshOptions {
            y_up: false,
            merge_faces: false,
            ..Default::default()
        },
    );
    assert_eq!(o1, o2);
    let (o3, _) = export_obj(
        &doc,
        "t",
        &MeshOptions {
            axis: Some(AxisMap::xz_y()),
            merge_faces: false,
            ..Default::default()
        },
    );
    let (o4, _) = export_obj(
        &doc,
        "t",
        &MeshOptions {
            merge_faces: false,
            ..Default::default()
        },
    );
    assert_eq!(o3, o4);
}

#[test]
fn scale_cw_and_local_space_options() {
    // Scale multiplies every exported coordinate.
    let doc = tiny_doc();
    let parse_v = |obj: &str| -> Vec<[f32; 3]> {
        obj.lines()
            .filter(|l| l.starts_with("v "))
            .map(|l| {
                let p: Vec<f32> = l[2..]
                    .split_whitespace()
                    .filter_map(|t| t.parse().ok())
                    .collect();
                [p[0], p[1], p[2]]
            })
            .collect()
    };
    let (o1, _) = export_obj(
        &doc,
        "t",
        &MeshOptions {
            merge_faces: false,
            ..Default::default()
        },
    );
    let (o2, _) = export_obj(
        &doc,
        "t",
        &MeshOptions {
            scale: 0.2,
            merge_faces: false,
            ..Default::default()
        },
    );
    let (v1, v2) = (parse_v(&o1), parse_v(&o2));
    assert_eq!(v1.len(), v2.len());
    for (a, b) in v1.iter().zip(&v2) {
        for k in 0..3 {
            assert!(
                (a[k] * 2.0 - b[k]).abs() < 1e-6,
                "scale doubles {a:?} vs {b:?}"
            );
        }
    }
    // CW winding reverses each quad's corners, so the first emitted
    // vertex (insertion-ordered) differs between cw and ccw exports.
    let (oc, _) = export_obj(
        &doc,
        "t",
        &MeshOptions {
            cw: true,
            merge_faces: false,
            ..Default::default()
        },
    );
    let f1: Vec<&str> = o1.lines().filter(|l| l.starts_with("f ")).collect();
    let fc: Vec<&str> = oc.lines().filter(|l| l.starts_with("f ")).collect();
    assert_eq!(f1.len(), fc.len());
    let first_v = |o: &str| o.lines().find(|l| l.starts_with("v ")).unwrap().to_string();
    assert_ne!(first_v(&o1), first_v(&oc), "cw reverses corner order");
    // Local space ignores the scene transform; world space honours it.
    let mut sdoc = tiny_doc();
    let mut g = vox_core::scene::SceneGraph {
        nodes: vec![],
        layers: vec![],
    };
    vox_core::world::add_object(&mut g, 0, 0, [10, 0, 0]);
    sdoc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
    let base = MeshOptions {
        axis: Some(AxisMap::xyz()),
        y_up: false,
        merge_faces: false,
        ..Default::default()
    };
    let (world, _) = export_obj(&sdoc, "t", &base);
    let (local, _) = export_obj(
        &sdoc,
        "t",
        &MeshOptions {
            local_space: true,
            ..base
        },
    );
    let wv = parse_v(&world);
    let lv = parse_v(&local);
    let wmax = wv.iter().map(|v| v[0]).fold(f32::MIN, f32::max);
    let lmax = lv.iter().map(|v| v[0]).fold(f32::MIN, f32::max);
    assert!(
        wmax > 1.0,
        "world export includes +10 offset (max x {wmax})"
    );
    assert!(lmax < 0.2, "local export ignores transform (max x {lmax})");
    // PLY shares the scene path: translated vertex present.
    let plyw = export_ply(&sdoc, &base);
    assert!(
        plyw.contains("1.1"),
        "ply world-space vertex at offset: {plyw}"
    );
}
