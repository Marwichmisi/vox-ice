
use super::*;
use crate::Model;

#[test]
fn set_voxels_undo_redo_and_atomicity() {
    let mut doc = Document::default();
    doc.models.push(Model::new([4, 4, 4]).unwrap());
    let mut j = Journal::default();
    let cmd = Command::SetVoxels {
        model: 0,
        voxels: vec![
            VoxelEdit {
                x: 1,
                y: 1,
                z: 1,
                index: 7,
            },
            VoxelEdit {
                x: 2,
                y: 2,
                z: 2,
                index: 9,
            },
        ],
    };
    assert_eq!(apply(&mut doc, &mut j, &cmd).unwrap(), 2);
    assert_eq!(doc.voxel_total(), 2);
    assert!(j.undo(&mut doc));
    assert_eq!(doc.voxel_total(), 0);
    assert!(j.redo(&mut doc));
    assert_eq!(doc.voxel_total(), 2);

    // Out-of-bounds edit must change nothing (atomic refusal).
    let before = doc.fingerprint();
    let bad = Command::SetVoxels {
        model: 0,
        voxels: vec![VoxelEdit {
            x: 9,
            y: 0,
            z: 0,
            index: 1,
        }],
    };
    assert!(apply(&mut doc, &mut j, &bad).is_err());
    assert_eq!(doc.fingerprint(), before);
}

#[test]
fn replace_model_undo_redo_and_fillbox() {
    let mut doc = Document::default();
    doc.models.push(Model::new([2, 2, 2]).unwrap());
    let mut j = Journal::default();
    let fill = Command::FillBox {
        model: 0,
        min: [0, 0, 0],
        max: [1, 1, 1],
        index: 4,
    };
    assert_eq!(apply(&mut doc, &mut j, &fill).unwrap(), 8);
    let flipped = crate::transform::flip(&doc.models[0], 0).unwrap();
    let edits: Vec<VoxelEdit> = flipped
        .voxels()
        .map(|v| VoxelEdit {
            x: v.x,
            y: v.y,
            z: v.z,
            index: v.index,
        })
        .collect();
    let cmd = Command::ReplaceModel {
        model: 0,
        size: [2, 2, 2],
        voxels: edits,
    };
    // Flipping a full cube is a no-op content-wise: no journal entry.
    assert_eq!(apply(&mut doc, &mut j, &cmd).unwrap(), 0);
    let clear = Command::ReplaceModel {
        model: 0,
        size: [2, 2, 2],
        voxels: vec![],
    };
    assert_eq!(apply(&mut doc, &mut j, &clear).unwrap(), 1);
    assert_eq!(doc.voxel_total(), 0);
    assert!(j.undo(&mut doc));
    assert_eq!(doc.voxel_total(), 8);
}

#[test]
fn add_model_and_replace_scene_undo() {
    let mut doc = Document::default();
    let mut j = Journal::default();
    assert_eq!(
        apply(&mut doc, &mut j, &Command::AddModel { size: [4, 4, 4] }).unwrap(),
        1
    );
    assert_eq!(doc.models.len(), 1);
    let mut graph = crate::world::pack_animation(1, [0, 0, 0]);
    graph.nodes.clear();
    crate::world::add_object(&mut graph, 0, 0, [3, 0, 0]);
    assert_eq!(
        apply(
            &mut doc,
            &mut j,
            &Command::ReplaceScene {
                graph: graph.clone()
            }
        )
        .unwrap(),
        1
    );
    let parsed = crate::scene::parse_scene(&doc.raw_chunks).unwrap();
    assert_eq!(parsed.nodes.len(), 2);
    assert!(j.undo(&mut doc));
    assert!(doc
        .raw_chunks
        .iter()
        .all(|c| !crate::world::is_scene_chunk(&c.id)));
    assert!(j.redo(&mut doc));
    assert!(j.undo(&mut doc));
    assert!(j.undo(&mut doc));
    assert_eq!(doc.models.len(), 0);
}
