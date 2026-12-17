//! First automated tests for the application layer: state sync,
//! journaled edits, console model ops, world boolean/clipboard
//! wiring and PT option plumbing. UI rendering itself is exercised
//! through the same code paths (no egui frame needed here).
#![allow(clippy::field_reassign_with_default)]

use super::*;
use vox_core::scene::SceneGraph;

fn edit(x: u8, y: u8, z: u8, index: u8) -> VoxelEdit {
    VoxelEdit { x, y, z, index }
}

#[test]
fn keymap_roundtrip_and_override() {
    for k in [
        egui::Key::T,
        egui::Key::F5,
        egui::Key::Num3,
        egui::Key::Space,
        egui::Key::PageUp,
    ] {
        assert_eq!(
            key_from_name(&key_name_of(k)),
            Some(k),
            "roundtrip for {k:?}"
        );
    }
    let mut app = VoxIceApp::default();
    assert_eq!(app.key_for("attach", egui::Key::T), egui::Key::T);
    app.hotkeys.insert("attach".into(), "F5".into());
    assert_eq!(app.key_for("attach", egui::Key::T), egui::Key::F5);
}

#[test]
fn default_document_and_picker_sync() {
    let mut app = VoxIceApp::default();
    assert_eq!(app.doc.models.len(), 1);
    assert_eq!(app.doc.models[0].size(), [32, 32, 32]);
    app.selected = 3;
    app.sync_from_selection();
    assert_eq!(app.picker_color, Color32::from_rgb(240, 203, 105));
    assert_eq!(app.notes_buf.len(), 32);
}

#[test]
fn pt_opts_sun_direction_and_flags() {
    let mut app = VoxIceApp::default();
    app.sun_pitch_deg = 90.0;
    app.pt_sparse = true;
    app.sky_mode = vox_render::SkyMode::Uniform;
    let opts = app.pt_opts_for(0);
    assert!(
        (opts.sun_dir[2] - 1.0).abs() < 1e-4,
        "zenith sun: {:?}",
        opts.sun_dir
    );
    let len = (opts.sun_dir.iter().map(|v| v * v).sum::<f32>()).sqrt();
    assert!((len - 1.0).abs() < 1e-4);
    assert!(opts.sparse_volume);
    assert_eq!(opts.sky_mode, vox_render::SkyMode::Uniform);
    assert_eq!(opts.spp, app.render_spp);
}

#[test]
fn edit_undo_redo_through_journal() {
    let mut app = VoxIceApp::default();
    app.apply_edit(0, vec![edit(1, 2, 3, 7)]);
    assert_eq!(app.doc.models[0].get(1, 2, 3).unwrap(), 7);
    assert!(app.journal.undo(&mut app.doc));
    assert_eq!(app.doc.models[0].get(1, 2, 3).unwrap(), 0);
    assert!(app.journal.redo(&mut app.doc));
    assert_eq!(app.doc.models[0].get(1, 2, 3).unwrap(), 7);
}

#[test]
fn mirrored_edit_writes_both_sides() {
    let mut app = VoxIceApp::default();
    app.mirror_x = true;
    app.apply_edit_mirrored(0, vec![edit(1, 2, 3, 7)]);
    assert_eq!(app.doc.models[0].get(1, 2, 3).unwrap(), 7);
    assert_eq!(app.doc.models[0].get(30, 2, 3).unwrap(), 7);
}

#[test]
fn console_fit_then_shrink_with_undo() {
    let mut app = VoxIceApp::default();
    app.apply_edit(0, vec![edit(5, 5, 5, 2)]);
    app.exec_console("fit");
    assert_eq!(app.doc.models[0].size(), [6, 6, 6]);
    assert_eq!(app.doc.models[0].get(5, 5, 5).unwrap(), 2);
    assert!(app.journal.undo(&mut app.doc));
    assert_eq!(app.doc.models[0].size(), [32, 32, 32]);

    let mut app = VoxIceApp::default();
    app.apply_edit(0, vec![edit(5, 5, 5, 2)]);
    app.exec_console("shrink");
    assert_eq!(app.doc.models[0].size(), [1, 1, 1]);
    assert_eq!(app.doc.models[0].get(0, 0, 0).unwrap(), 2);
}

#[test]
fn console_selection_commands() {
    let mut app = VoxIceApp::default();
    app.apply_edit(
        0,
        vec![edit(1, 1, 1, 2), edit(2, 1, 1, 2), edit(3, 1, 1, 3)],
    );
    app.exec_console("sel_all");
    assert_eq!(app.selection.len(), 3);
    app.exec_console("sel_none");
    assert_eq!(app.selection.len(), 0);
    app.exec_console("task");
    assert!(app.status.contains("task"), "status: {}", app.status);
}

/// Two-object scene: model 0 = voxel idx2 at origin, model 1 = voxel
/// idx3 at origin, transforms at [0,0,0] and [1,0,0].
fn two_object_app() -> (VoxIceApp, i32, i32) {
    let mut app = VoxIceApp::default();
    let mut a = Model::new([2, 1, 1]).unwrap();
    a.set(0, 0, 0, 2).unwrap();
    let mut b = Model::new([2, 1, 1]).unwrap();
    b.set(0, 0, 0, 3).unwrap();
    app.doc.models = vec![a, b];
    let mut g = SceneGraph {
        nodes: vec![],
        layers: vec![],
    };
    let t1 = vox_core::world::add_object(&mut g, 0, 0, [0, 0, 0]);
    let t2 = vox_core::world::add_object(&mut g, 1, 0, [1, 0, 0]);
    app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
    app.selected_node = Some(t1);
    app.multi_sel = vec![t2];
    (app, t1, t2)
}

#[test]
fn world_boolean_union_through_app() {
    let (mut app, t1, _t2) = two_object_app();
    app.world_boolean(vox_core::world::BoolOp::Union);
    assert_eq!(app.doc.models.len(), 3, "boolean appends a result model");
    let result = &app.doc.models[2];
    assert_eq!(result.get(0, 0, 0).unwrap(), 2);
    assert_eq!(result.get(1, 0, 0).unwrap(), 3);
    assert_ne!(app.selected_node, Some(t1), "result object selected");
    assert!(app.status.contains("boolean"), "status: {}", app.status);
}

#[test]
fn world_object_clipboard_deep_paste() {
    let (mut app, t1, _t2) = two_object_app();
    app.world_copy_object(true);
    assert!(app.obj_clipboard.is_some());
    let nodes_before = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .map(|g| g.nodes.len())
        .unwrap_or(0);
    app.world_paste_object();
    assert_eq!(app.doc.models.len(), 3, "deep paste clones the model");
    let nodes_after = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .map(|g| g.nodes.len())
        .unwrap_or(0);
    assert_eq!(nodes_after, nodes_before + 2);
    assert_ne!(app.selected_node, Some(t1));
}

#[test]
fn console_denoise_reports_plugin_state() {
    let mut app = VoxIceApp::default();
    app.exec_console("denoise");
    assert!(
        app.status.contains("denoise"),
        "status should mention denoise: {}",
        app.status
    );
}

#[test]
fn axis_expand_extrudes_flagged_axes_only() {
    use super::edit_ops::axis_expand_edits;
    let out = axis_expand_edits(vec![edit(1, 2, 3, 7)], [4, 3, 2], [true, false, false]);
    assert_eq!(out.len(), 4);
    assert!(out.iter().all(|e| e.y == 2 && e.z == 3 && e.index == 7));
    let none = axis_expand_edits(vec![edit(1, 2, 3, 7)], [4, 3, 2], [false, false, false]);
    assert_eq!(none.len(), 1);
    // Overlapping lines dedupe.
    let dup = axis_expand_edits(
        vec![edit(1, 2, 3, 7), edit(2, 2, 3, 7)],
        [4, 3, 2],
        [true, false, false],
    );
    assert_eq!(dup.len(), 4);
}

#[test]
fn axis_suppresses_mirror_on_same_axis() {
    let mut app = VoxIceApp::default();
    app.mirror_x = true;
    app.axis_x = true;
    app.apply_edit_mirrored(0, vec![edit(1, 2, 3, 7)]);
    assert_eq!(app.doc.models[0].get(1, 2, 3).unwrap(), 7);
    assert_eq!(
        app.doc.models[0].get(30, 2, 3).unwrap(),
        0,
        "mirror & ~axis"
    );
}

#[test]
fn autosave_path_follows_project_folder() {
    let mut app = VoxIceApp::default();
    assert_eq!(app.autosave_path(), PathBuf::from("autosave.vox"));
    app.current_path = Some(PathBuf::from("/tmp/proj/scene.vox"));
    assert_eq!(app.autosave_path(), PathBuf::from("/tmp/proj/autosave.vox"));
}

/// Rotated A (rotZ +90 at [10,0,0], voxels idx2 along local +x)
/// vs identity B (idx3) overlapping A's second voxel in world.
fn rotated_two_object_app() -> (VoxIceApp, i32, i32) {
    let mut app = VoxIceApp::default();
    let mut a = Model::new([2, 1, 1]).unwrap();
    a.set(0, 0, 0, 2).unwrap();
    a.set(1, 0, 0, 2).unwrap();
    let mut b = Model::new([1, 1, 1]).unwrap();
    b.set(0, 0, 0, 3).unwrap();
    app.doc.models = vec![a, b];
    let mut g = SceneGraph {
        nodes: vec![],
        layers: vec![],
    };
    let t1 = vox_core::world::add_object(&mut g, 0, 0, [10, 0, 0]);
    let t2 = vox_core::world::add_object(&mut g, 1, 0, [10, 1, 0]);
    let rot_z90 = vox_core::world::quarter_turn(2, 1);
    assert!(vox_core::world::set_transform_frame0(
        &mut g,
        t1,
        rot_z90,
        [10, 0, 0]
    ));
    app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
    app.selected_node = Some(t1);
    app.multi_sel = vec![t2];
    (app, t1, t2)
}

#[test]
fn world_boolean_rotated_ops() {
    use vox_core::world::BoolOp;
    // Union: A wins the overlap (world (10,1,0) -> local (1,0,0)).
    let (mut app, _t1, _t2) = rotated_two_object_app();
    app.world_boolean(BoolOp::Union);
    let r = &app.doc.models[2];
    assert_eq!(r.voxel_count(), 2);
    assert_eq!(r.get(0, 0, 0).unwrap(), 2);
    assert_eq!(r.get(1, 0, 0).unwrap(), 2);
    // Result object keeps A's rotation/translation.
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    let nt = app.selected_node.unwrap();
    match g.node(nt) {
        Some(vox_core::scene::Node::Transform { frames, .. }) => {
            assert_eq!(frames[0].rotation, vox_core::world::quarter_turn(2, 1));
            assert_eq!(frames[0].translation, [10, 0, 0]);
        }
        _ => panic!("boolean result must be a transform"),
    }
    // Intersect: only the overlap cell survives (A colour).
    let (mut app, _, _) = rotated_two_object_app();
    app.world_boolean(BoolOp::Intersect);
    let r = &app.doc.models[2];
    assert_eq!(r.voxel_count(), 1);
    assert_eq!(r.get(0, 0, 0).unwrap(), 2);
    // Subtract: A minus overlap leaves the first voxel.
    let (mut app, _, _) = rotated_two_object_app();
    app.world_boolean(BoolOp::Subtract);
    let r = &app.doc.models[2];
    assert_eq!(r.voxel_count(), 1);
    assert_eq!(r.get(0, 0, 0).unwrap(), 2);
}

#[test]
fn console_world_commands_copy_paste_and_astep() {
    let (mut app, t1, _t2) = two_object_app();
    app.exec_console("ocopy");
    assert!(app.obj_clipboard.is_some(), "status: {}", app.status);
    app.exec_console("opaste");
    assert_eq!(app.doc.models.len(), 3, "deep paste clones model");
    assert_ne!(app.selected_node, Some(t1));

    // astep over a packed animation.
    let mut app2 = VoxIceApp::default();
    app2.exec_console("opack");
    app2.exec_console("aadd");
    let n = vox_core::scene::parse_scene(&app2.doc.raw_chunks)
        .map(|g| vox_core::world::animation_models(&g).len())
        .unwrap_or(0);
    assert!(n >= 2, "opack+aadd frames: {n}");
    let f0 = app2.anim_frame;
    app2.exec_console("astep time -1");
    assert_ne!(app2.anim_frame, f0, "astep moves the playhead");
    app2.exec_console("cmd undo");
    app2.exec_console("cmd redo");
}

#[test]
fn screen_pixel_sampling_scales_and_clamps() {
    use super::project::sample_screen_pixel;
    let img = egui::ColorImage::new(
        [2, 2],
        vec![
            egui::Color32::from_rgb(10, 20, 30),
            egui::Color32::from_rgb(40, 50, 60),
            egui::Color32::from_rgb(70, 80, 90),
            egui::Color32::from_rgb(100, 110, 120),
        ],
    );
    assert_eq!(
        sample_screen_pixel(&img, egui::pos2(0.2, 0.2), 1.0),
        Some(egui::Color32::from_rgb(10, 20, 30))
    );
    assert_eq!(
        sample_screen_pixel(&img, egui::pos2(1.9, 0.2), 1.0),
        Some(egui::Color32::from_rgb(40, 50, 60))
    );
    // Retina scale: logical (0.6, 0.6) at ppp 2 -> physical (1, 1).
    assert_eq!(
        sample_screen_pixel(&img, egui::pos2(0.6, 0.6), 2.0),
        Some(egui::Color32::from_rgb(100, 110, 120))
    );
    // Clamped to the corner pixel.
    assert_eq!(
        sample_screen_pixel(&img, egui::pos2(99.0, 99.0), 1.0),
        Some(egui::Color32::from_rgb(100, 110, 120))
    );
}

#[test]
fn material_commit_copy_paste_reset() {
    let mut app = VoxIceApp::default();
    app.selected = 2;
    app.mat_type = "_metal".into();
    app.rough_v = 0.42;
    app.metal_v = 0.9;
    app.commit_material();
    let m = &app.doc.materials[1];
    assert_eq!(m.get("_type"), Some("_metal"));
    assert_eq!(
        m.get("_rough").and_then(|s| s.parse::<f32>().ok()),
        Some(0.42)
    );
    app.material_copy();
    app.selected = 3;
    app.material_paste();
    assert_eq!(app.doc.materials[2].get("_rough"), Some("0.42"));
    app.material_reset();
    assert_eq!(
        app.doc.materials[2].get("_rough"),
        Some("0.1"),
        "reset restores Material::new defaults"
    );
}

#[test]
fn voxel_clipboard_copy_paste_cut() {
    let mut app = VoxIceApp::default();
    app.apply_edit(0, vec![edit(1, 1, 1, 5), edit(2, 2, 2, 6)]);
    app.selection = [(1u8, 1u8, 1u8), (2, 2, 2)].into_iter().collect();
    app.selection_model = 0;
    app.copy_selection();
    app.apply_edit(0, vec![edit(1, 1, 1, 0), edit(2, 2, 2, 0)]);
    assert_eq!(app.doc.models[0].voxel_count(), 0);
    app.paste_clipboard();
    assert_eq!(app.doc.models[0].voxel_count(), 2);
    app.cut_selection();
    assert_eq!(app.doc.models[0].voxel_count(), 0);
    assert!(!app.clipboard.is_empty());
}

#[test]
fn console_full_and_zero() {
    let mut app = VoxIceApp::default();
    app.exec_console("size 2 2 2");
    assert_eq!(app.doc.models[0].size(), [2, 2, 2]);
    app.selected = 4;
    app.exec_console("full");
    assert_eq!(app.doc.models[0].voxel_count(), 8);
    app.exec_console("zero");
    assert_eq!(app.doc.models[0].voxel_count(), 0);
}

#[test]
fn palette_note_set_and_undo() {
    let mut app = VoxIceApp::default();
    let cmd = Command::SetNote {
        index: 3,
        text: "hello".into(),
    };
    assert!(vox_core::apply(&mut app.doc, &mut app.journal, &cmd).is_ok());
    assert_eq!(app.doc.notes.get(3).map(|s| s.as_str()), Some("hello"));
    assert!(app.journal.undo(&mut app.doc));
    assert_ne!(app.doc.notes.get(3).map(|s| s.as_str()), Some("hello"));
}

#[test]
fn list_vox_files_filters_extensions() {
    let dir = std::env::temp_dir().join(format!("vox-ice-list-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for n in ["a.vox", "b.ice", "c.txt", "d.png"] {
        std::fs::write(dir.join(n), b"x").unwrap();
    }
    let mut got = VoxIceApp::list_vox_files(&dir.to_string_lossy());
    got.sort();
    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["a.vox".to_string(), "b.ice".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_and_duplicate_project_lifecycle() {
    let dir = std::env::temp_dir().join(format!("vox-ice-proj-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = VoxIceApp::default();
    app.apply_edit(0, vec![edit(0, 0, 0, 3)]);
    let path = dir.join("scene.vox");
    app.save_to_path(&path);
    assert!(path.exists());
    app.apply_edit(0, vec![edit(1, 1, 1, 4)]);
    app.duplicate_project();
    let copy = dir.join("scene-copy.vox");
    assert!(copy.exists(), "duplicate writes -copy file");
    assert_eq!(app.current_path, Some(copy.clone()));
    assert_eq!(app.doc.models[0].get(1, 1, 1).unwrap(), 4);
    app.new_project();
    assert_eq!(app.doc.models.len(), 1);
    assert_eq!(app.doc.models[0].voxel_count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tr_key_translates_and_falls_back() {
    let mut dict = std::collections::HashMap::new();
    dict.insert("Brush".to_string(), "Pinsel".to_string());
    assert_eq!(tr_key(&dict, "Brush"), "Pinsel");
    assert_eq!(tr_key(&dict, "Untranslated"), "Untranslated");
    // The shipped dictionary parses cleanly (empty values are
    // skipped by load_dict, exercising the identity fallback).
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/dict.txt");
    let shipped = prefs::load_dict(path);
    assert!(shipped.values().all(|v| !v.is_empty()));
}

#[test]
fn gradient_over_range_interpolates_endpoints() {
    let mut app = VoxIceApp::default();
    app.doc.palette.set(2, Rgba::new(0, 0, 0, 255));
    app.doc.palette.set(4, Rgba::new(100, 200, 40, 255));
    app.palette_range = Some((2, 4));
    app.gradient_over_range();
    assert_eq!(app.doc.palette.get(2), Rgba::new(0, 0, 0, 255));
    assert_eq!(app.doc.palette.get(3), Rgba::new(50, 100, 20, 255));
    assert_eq!(app.doc.palette.get(4), Rgba::new(100, 200, 40, 255));
}

#[test]
fn console_pal_mask_and_sort() {
    let mut app = VoxIceApp::default();
    app.apply_edit(0, vec![edit(0, 0, 0, 3)]);
    app.doc.palette.set(5, Rgba::new(9, 9, 9, 255));
    app.exec_console("pal mask");
    assert_eq!(app.doc.palette.get(5).r, 0, "unused entry masked");
    assert_eq!(app.doc.palette.get(3).r, 240, "used entry kept (r of idx3)");
    app.exec_console("pal sort");
    assert!(
        app.doc
            .palette
            .entries()
            .iter()
            .any(|c| *c == Rgba::new(240, 203, 105, 255)),
        "sort keeps used colors present somewhere"
    );
}

#[test]
fn olevel_enter_leave_and_ground() {
    // pack_animation(1): root T0 -> G1 -> leaf T2 -> shape S3.
    let mut app = VoxIceApp::default();
    app.doc.models = vec![Model::new([2, 2, 2]).unwrap()];
    let mut g = vox_core::world::pack_animation(1, [0, 0, 7]);
    app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
    let _ = &mut g;
    app.selected_node = Some(2);
    app.olevel_enter();
    assert_eq!(app.entered_group, Some(1));
    app.olevel_leave();
    assert_eq!(app.entered_group, None);
    // Ground: lift then ground-snap back to z=0 (model z-size 2).
    app.apply_scene_op("lift", |gr| {
        vox_core::world::move_transform(gr, 2, [0, 0, 5])
    });
    app.world_ground_selected();
    let g2 = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    match g2.node(2) {
        Some(vox_core::scene::Node::Transform { frames, .. }) => {
            assert_eq!(frames[0].translation[2], 0, "grounded at z=0");
        }
        _ => panic!("leaf must be transform"),
    }
}

#[test]
fn world_ref_paste_shares_model_and_cut_removes() {
    let (mut app, t1, _t2) = two_object_app();
    app.world_copy_object(false);
    let clip = app.obj_clipboard.as_ref().unwrap();
    assert!(!clip.deep);
    let models_before = app.doc.models.len();
    app.world_paste_object();
    assert_eq!(
        app.doc.models.len(),
        models_before,
        "reference paste shares the model"
    );
    // Cut (reference semantics): clipboard holds a ref copy, node gone.
    app.selected_node = Some(t1);
    let nodes_before = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .map(|g| g.nodes.len())
        .unwrap_or(0);
    app.world_cut_object();
    assert!(app.obj_clipboard.as_ref().map(|c| !c.deep).unwrap_or(false));
    let nodes_after = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .map(|g| g.nodes.len())
        .unwrap_or(0);
    assert_eq!(nodes_after, nodes_before - 2, "transform+shape removed");
}
