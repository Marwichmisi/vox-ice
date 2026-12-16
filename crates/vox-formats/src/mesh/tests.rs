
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
