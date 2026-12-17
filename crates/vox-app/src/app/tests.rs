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

/// `two_object_app` with both leaves under one group (reference
/// copy/paste anchor requirement: shipped scenes always group).
fn grouped_two_object_app() -> (VoxIceApp, i32, i32) {
    let (mut app, t1, t2) = two_object_app();
    let mut g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    let grp = vox_core::world::group_nodes(&mut g, &[t1, t2], "g");
    assert!(grp >= 0);
    app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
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
    let (mut app, t1, _t2) = grouped_two_object_app();
    app.world_copy_object(true);
    assert!(!app.obj_clipboards.is_empty());
    let nodes_before = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .map(|g| g.nodes.len())
        .unwrap_or(0);
    app.world_paste_object();
    assert_eq!(
        app.obj_clipboards.len(),
        2,
        "selected + multi-selected copied"
    );
    assert_eq!(app.doc.models.len(), 4, "deep paste clones both models");
    let nodes_after = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .map(|g| g.nodes.len())
        .unwrap_or(0);
    assert_eq!(nodes_after, nodes_before + 4);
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
    let (mut app, t1, _t2) = grouped_two_object_app();
    app.exec_console("ocopy");
    assert!(!app.obj_clipboards.is_empty(), "status: {}", app.status);
    app.exec_console("opaste");
    assert_eq!(
        app.doc.models.len(),
        4,
        "deep paste clones both copied models"
    );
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
fn palette_sort_remaps_voxel_indices() {
    let mut app = VoxIceApp::default();
    app.doc.palette.set(2, Rgba::new(0, 0, 255, 255));
    app.doc.palette.set(3, Rgba::new(255, 0, 0, 255));
    app.apply_edit(0, vec![edit(0, 0, 0, 2), edit(1, 0, 0, 3)]);
    app.sort_palette_by_hue();
    let i0 = app.doc.models[0].get(0, 0, 0).unwrap();
    let i1 = app.doc.models[0].get(1, 0, 0).unwrap();
    assert_eq!(
        app.doc.palette.get(i0),
        Rgba::new(0, 0, 255, 255),
        "blue stays blue"
    );
    assert_eq!(
        app.doc.palette.get(i1),
        Rgba::new(255, 0, 0, 255),
        "red stays red"
    );
    let before: Vec<Rgba> = app.doc.palette.entries().to_vec();
    app.randomize_palette();
    assert_ne!(
        app.doc.palette.entries(),
        before.as_slice(),
        "randomize changes entries"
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
    let (mut app, t1, _t2) = grouped_two_object_app();
    app.world_copy_object(false);
    let clip = app.obj_clipboards.first().unwrap();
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
    app.multi_sel.clear();
    let nodes_before = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .map(|g| g.nodes.len())
        .unwrap_or(0);
    app.world_cut_object();
    assert!(
        app.obj_clipboards.iter().all(|c| !c.deep),
        "cut copies references"
    );
    let nodes_after = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .map(|g| g.nodes.len())
        .unwrap_or(0);
    assert_eq!(nodes_after, nodes_before - 2, "the cut pair is removed");
}

#[test]
fn copy_paste_transform_roundtrip() {
    let (mut app, t1, _t2) = two_object_app();
    app.apply_scene_op("rot", |g| vox_core::world::rotate_transform(g, t1, 2, 1));
    app.world_copy_transform();
    assert!(app.copied_transform.is_some());
    // Reset rotation+translation, then paste restores both.
    app.apply_scene_op("reset", |g| {
        vox_core::world::set_transform_frame0(g, t1, [[1, 0, 0], [0, 1, 0], [0, 0, 1]], [9, 9, 9])
    });
    app.world_paste_transform();
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    match g.node(t1) {
        Some(vox_core::scene::Node::Transform { frames, .. }) => {
            assert_eq!(frames[0].rotation, vox_core::world::quarter_turn(2, 1));
            assert_eq!(frames[0].translation, [0, 0, 0]);
        }
        _ => panic!("leaf must be transform"),
    }
}

#[test]
fn expand_collapse_all_groups() {
    let mut app = VoxIceApp::default();
    app.doc.models = vec![Model::new([2, 2, 2]).unwrap()];
    let g = vox_core::world::pack_animation(1, [0, 0, 0]);
    app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
    app.collapse_all_groups();
    assert!(app.collapsed_groups.contains(&1), "group 1 collapsed");
    app.expand_all_groups();
    assert!(app.collapsed_groups.is_empty());
}

#[test]
fn hsv_roundtrip_and_clamping() {
    use super::edit_ops::{hsv_to_rgb, rgb_to_hsv};
    // Pure red / green / blue / gray round-trip within +-1.
    for (r, g, b) in [
        (255u8, 0u8, 0u8),
        (0, 255, 0),
        (0, 0, 255),
        (128, 128, 128),
        (10, 200, 90),
    ] {
        let (h, s, v) = rgb_to_hsv(r, g, b);
        assert!((0.0..=360.0).contains(&h), "hue in range");
        assert!((0.0..=100.0).contains(&s) && (0.0..=100.0).contains(&v));
        let (r2, g2, b2) = hsv_to_rgb(h, s, v);
        assert!((r as i32 - r2 as i32).abs() <= 1, "r {r} vs {r2}");
        assert!((g as i32 - g2 as i32).abs() <= 1, "g {g} vs {g2}");
        assert!((b as i32 - b2 as i32).abs() <= 1, "b {b} vs {b2}");
    }
    assert_eq!(hsv_to_rgb(360.0, 100.0, 100.0), (255, 0, 0), "hue wraps");
    assert_eq!(hsv_to_rgb(0.0, 0.0, 50.0), (128, 128, 128));
}

#[test]
fn dict_covers_every_ui_key() {
    // G-04: every tr_key("...") literal in vox-app sources must have
    // an entry in config/dict.txt (values may be empty translations).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dict_path = root.join("../../config/dict.txt");
    let dict_text = std::fs::read_to_string(&dict_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", dict_path.display()));
    let mut dict_keys = std::collections::HashSet::new();
    for line in dict_text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix('"') {
            if let Some(end) = rest.find('"') {
                dict_keys.insert(rest[..end].to_string());
            }
        }
    }
    assert!(!dict_keys.is_empty(), "dict.txt parsed no keys");
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("rs")
                && p.file_name().and_then(|n| n.to_str()) != Some("tests.rs")
            {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(&root.join("src"), &mut files);
    let mut used = std::collections::HashSet::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        // Normalize whitespace so multi-line tr_key(\n &dict,\n "K") matches.
        let flat: String = text
            .chars()
            .map(|c| if c.is_whitespace() { ' ' } else { c })
            .collect();
        let mut rest = flat.as_str();
        while let Some(i) = rest.find("tr_key(&self.dict,") {
            rest = &rest[i + "tr_key(&self.dict,".len()..];
            let rest = rest.trim_start();
            if let Some(q) = rest.strip_prefix('"') {
                if let Some(end) = q.find('"') {
                    used.insert(q[..end].to_string());
                }
            }
        }
    }
    assert!(!used.is_empty(), "no tr_key call sites found");
    let missing: Vec<&String> = used.difference(&dict_keys).collect();
    assert!(missing.is_empty(), "dict.txt missing keys: {missing:?}");
}

#[test]
fn console_g01_family_layers_align_flip_opos() {
    let (mut app, t1, _t2) = two_object_app();
    // Layers: ensure + rename/colour/hide/sort through console.
    app.exec_console("lay_name 0 Base");
    app.exec_console("lay_col 0 10 20 30");
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    assert!(
        g.layers
            .iter()
            .any(|l| l.name() == Some("Base") && l.color() == Some([10, 20, 30])),
        "lay_name/lay_col: {g:?}"
    );
    app.exec_console("lay_vis 0 0");
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    assert!(
        g.layers.iter().any(|l| l.is_hidden()),
        "lay_vis 0 hides layer 0"
    );
    app.exec_console("lay_vis 0 1");
    app.exec_console("lay_sort");
    // Object ops on the selected transform.
    app.exec_console("set opos_x 5");
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    match g.node(t1) {
        Some(vox_core::scene::Node::Transform { frames, .. }) => {
            assert_eq!(frames[0].translation[0], 5, "set opos_x");
        }
        _ => panic!("leaf must be transform"),
    }
    app.exec_console("oalign x min");
    app.exec_console("oflip y");
    app.exec_console("osel_layer 0");
    assert!(
        !app.multi_sel.is_empty(),
        "osel_layer selects layer objects"
    );
    // Boolean aliases delegate to the same world boolean path.
    let models_before = app.doc.models.len();
    app.exec_console("ounion");
    assert_eq!(
        app.doc.models.len(),
        models_before + 1,
        "ounion appends result"
    );
}

#[test]
fn console_g01_family_prim_selcol_pal_cam_task() {
    let mut app = VoxIceApp::default();
    app.doc.models = vec![Model::new([9, 9, 9]).unwrap()];
    app.selected = 4;
    app.exec_console("prim elli 2");
    assert!(
        app.doc.models[0].voxel_count() > 0,
        "prim elli stamps voxels"
    );
    let n = app.doc.models[0].voxel_count();
    app.exec_console("sel_col 4");
    assert_eq!(app.selection.len(), n, "sel_col selects stamped voxels");
    app.exec_console("pal_sel 7");
    assert_eq!(app.selected, 7);
    app.exec_console("pal_set 7 FF0000");
    assert_eq!(app.doc.palette.get(7), Rgba::new(255, 0, 0, 255));
    app.exec_console("pal_add 7 -55 0 0");
    assert_eq!(app.doc.palette.get(7), Rgba::new(200, 0, 0, 255));
    app.exec_console("pal_mul 7 0.5");
    assert_eq!(app.doc.palette.get(7), Rgba::new(100, 0, 0, 255));
    // Camera slots through the console.
    app.camera.azimuth_deg = 12.0;
    app.exec_console("cam save 3");
    app.camera.azimuth_deg = 99.0;
    app.exec_console("cam load 3");
    assert_eq!(app.camera.azimuth_deg, 12.0);
    // Task play flips the PT state without rendering synchronously.
    app.exec_console("task play");
    assert!(app.pt_playing && app.render_pt);
    app.exec_console("task stop");
    assert!(!app.pt_playing);
    // Pattern reference / place aliases.
    app.exec_console("s_patt 0");
    assert_eq!(app.pattern_model, 0);
}

#[test]
fn edge_darken_only_touches_strong_gradients() {
    // Uniform frame: untouched. Hard black/white edge: edge pixels darken.
    let mut uni = vox_render::Frame {
        width: 5,
        height: 5,
        rgba: [128, 128, 128, 255].repeat(25),
    };
    let orig = uni.clone();
    super::render_frame::edge_darken(&mut uni);
    assert_eq!(uni, orig, "uniform frame must be unchanged");
    let mut f = vox_render::Frame {
        width: 6,
        height: 5,
        rgba: vec![0u8; 6 * 5 * 4],
    };
    for y in 0..5 {
        for x in 3..6 {
            let o = (y * 6 + x) * 4;
            f.rgba[o..o + 4].copy_from_slice(&[255, 255, 255, 255]);
        }
        let o = (y * 6 + 2) * 4;
        f.rgba[o] = 255;
        f.rgba[o + 1] = 255;
        f.rgba[o + 2] = 255;
        f.rgba[o + 3] = 255;
    }
    super::render_frame::edge_darken(&mut f);
    let edge_px = f.rgba[(2 * 6 + 2) * 4];
    assert!(edge_px < 255, "strong edge pixel darkened (got {edge_px})");
    let flat_px = f.rgba[(2 * 6) * 4];
    assert_eq!(flat_px, 0, "flat black region unchanged");
}

#[test]
fn world_boolean_rotated_replace() {
    use vox_core::world::BoolOp;
    let (mut app, _t1, _t2) = rotated_two_object_app();
    app.world_boolean(BoolOp::Replace);
    let r = &app.doc.models[2];
    assert_eq!(r.voxel_count(), 2, "replace keeps A outside B, B inside");
    assert_eq!(r.get(0, 0, 0).unwrap(), 2, "A-only cell keeps A colour");
    assert_eq!(r.get(1, 0, 0).unwrap(), 3, "overlap cell takes B colour");
}

#[test]
fn pattern_create_match_and_load_ice() {
    // Create from selection.
    let mut app = VoxIceApp::default();
    app.doc.models = vec![Model::new([4, 4, 4]).unwrap()];
    app.apply_edit(0, vec![edit(1, 1, 1, 5), edit(2, 1, 1, 5)]);
    app.selection = [(1, 1, 1), (2, 1, 1)].into_iter().collect();
    app.selection_model = 0;
    let before = app.doc.models.len();
    app.create_pattern_from_selection();
    assert_eq!(app.doc.models.len(), before + 1, "pattern model appended");
    assert_eq!(app.pattern_model, before, "pattern points at new model");
    assert_eq!(app.doc.models[app.pattern_model].voxel_count(), 2);
    // Match palette: source red at idx5 -> doc red at idx1.
    let mut src = vox_core::Palette::default();
    src.set(5, Rgba::new(255, 0, 0, 255));
    app.pattern_palette = Some(src);
    app.doc.palette.set(1, Rgba::new(254, 1, 1, 255));
    app.match_pattern_palette();
    assert_eq!(
        app.doc.models[app.pattern_model].get(0, 0, 0).unwrap(),
        1,
        "matched to nearest doc colour"
    );
    // Load pattern from a temp .ice file.
    let dir = std::env::temp_dir().join(format!("voxice-pattern-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pat.ice");
    let ice = vox_ice::IceDocument {
        document: app.doc.clone(),
        extra_sections: vec![],
        warnings: vec![],
    };
    std::fs::write(&path, vox_ice::write_ice(&ice)).unwrap();
    let n_models = app.doc.models.len();
    app.load_pattern_file_from(&path);
    assert_eq!(app.doc.models.len(), n_models + 1, "ice pattern appended");
    assert_eq!(
        app.pattern_model, n_models,
        "pattern_model updated to loaded model"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gizmo_selection_rotates_all_axes() {
    for kind in ["rot_x", "rot_y", "rot_z"] {
        let mut app = VoxIceApp::default();
        app.doc.models = vec![Model::new([4, 4, 4]).unwrap()];
        app.apply_edit(0, vec![edit(1, 1, 1, 5), edit(2, 1, 1, 6)]);
        app.selection_model = 0;
        app.selection = [(1, 1, 1), (2, 1, 1)].into_iter().collect();
        app.gizmo_selection(kind);
        assert_eq!(app.doc.models[0].voxel_count(), 2, "{kind} preserves count");
        let idxs: Vec<u8> = app.doc.models[0].voxels().map(|v| v.index).collect();
        assert!(
            idxs.contains(&5) && idxs.contains(&6),
            "{kind} preserves colours"
        );
    }
    // rot_z swaps the two cells in the 2x1 bbox.
    let mut app = VoxIceApp::default();
    app.doc.models = vec![Model::new([4, 4, 4]).unwrap()];
    app.apply_edit(0, vec![edit(1, 1, 1, 5), edit(2, 1, 1, 6)]);
    app.selection_model = 0;
    app.selection = [(1, 1, 1), (2, 1, 1)].into_iter().collect();
    app.gizmo_selection("rot_z");
    // 2x1 bbox rotates to 1x2 anchored at lo: (1,1)->(1,1), (2,1)->(1,2).
    assert_eq!(app.doc.models[0].get(1, 1, 1).unwrap(), 5);
    assert_eq!(app.doc.models[0].get(1, 2, 1).unwrap(), 6);
}

#[test]
fn task_photo_and_console_obj_write_files() {
    let dir = std::env::temp_dir().join(format!("voxice-export-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = VoxIceApp::default();
    app.doc.models = vec![Model::new([4, 4, 4]).unwrap()];
    app.apply_edit(0, vec![edit(1, 1, 1, 3)]);
    app.prefs.export_dir = dir.to_string_lossy().into_owned();
    app.render_size = 64;
    app.exec_console("task photo");
    assert!(
        dir.join("photo.png").is_file(),
        "task photo writes photo.png"
    );
    app.exec_console("o obj");
    assert!(dir.join("model.obj").is_file(), "o obj writes model.obj");
    assert!(dir.join("model.mtl").is_file(), "o obj writes model.mtl");
    app.exec_console("o mc");
    assert!(dir.join("model.ply").is_file(), "o mc writes model.ply");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn task_spin_and_anim_write_frame_files() {
    let dir = std::env::temp_dir().join(format!("voxice-spin-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = VoxIceApp::default();
    app.doc.models = vec![
        Model::new([2, 2, 2]).unwrap(),
        Model::new([2, 2, 2]).unwrap(),
    ];
    app.apply_edit(0, vec![edit(0, 0, 0, 3)]);
    app.apply_edit(1, vec![edit(1, 1, 1, 4)]);
    app.prefs.export_dir = dir.to_string_lossy().into_owned();
    app.turntable_frames = 3;
    app.exec_console("task spin");
    for i in 0..3 {
        assert!(
            dir.join(format!("turntable_{i:02}.png")).is_file(),
            "spin frame {i}"
        );
    }
    // Pack the two models as animation frames, then render them.
    app.exec_console("opack");
    app.exec_console("task anim");
    assert!(dir.join("anim_00.png").is_file(), "anim frame 0 written");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn autosave_candidates_and_newest_recovery() {
    use super::project::newest_autosave;
    use std::time::{Duration, UNIX_EPOCH};
    let cands = VoxIceApp::autosave_candidates("wsdir", "expdir");
    assert_eq!(cands.len(), 3);
    assert!(cands[0].ends_with("autosave.vox"));
    // Nonexistent candidates are skipped entirely.
    assert!(newest_autosave(&cands, |_| UNIX_EPOCH).is_none());
    // Real temp files: newest by injected mtime wins; ties keep first.
    let dir = std::env::temp_dir().join(format!("voxice-autosave-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ws")).unwrap();
    std::fs::create_dir_all(dir.join("exp")).unwrap();
    let a = dir.join("autosave.vox");
    let b = dir.join("ws").join("autosave.vox");
    let c = dir.join("exp").join("autosave.vox");
    for p in [&a, &b, &c] {
        std::fs::write(p, b"x").unwrap();
    }
    let paths = vec![a.clone(), b.clone(), c.clone()];
    let mtime = |p: &std::path::PathBuf| {
        UNIX_EPOCH
            + Duration::from_secs(if p == &b {
                30
            } else if p == &c {
                20
            } else {
                10
            })
    };
    assert_eq!(newest_autosave(&paths, mtime), Some(&b));
    let tie = newest_autosave(&paths, |_| UNIX_EPOCH);
    assert_eq!(tie, Some(&a), "ties keep the first candidate (cwd)");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn drop_classification_table() {
    use super::ui::{classify_drop, DropAction};
    // Model mode: project files open, model files become patterns.
    assert_eq!(classify_drop("vox", false), DropAction::OpenProject);
    assert_eq!(classify_drop("ICE", false), DropAction::OpenProject);
    assert_eq!(
        classify_drop("obj", false),
        DropAction::LoadPattern { place: false }
    );
    assert_eq!(
        classify_drop("slab", false),
        DropAction::LoadPattern { place: false }
    );
    assert_eq!(
        classify_drop("qb", false),
        DropAction::LoadPattern { place: false }
    );
    // World mode: everything supported loads as pattern + places.
    assert_eq!(
        classify_drop("vox", true),
        DropAction::LoadPattern { place: true }
    );
    assert_eq!(
        classify_drop("xraw", true),
        DropAction::LoadPattern { place: true }
    );
    // Unsupported extensions ignored in both modes.
    assert_eq!(classify_drop("blend", false), DropAction::Ignore);
    assert_eq!(classify_drop("", true), DropAction::Ignore);
}

fn synth_pick(midx: usize, index: u8, cell: [i32; 3], normal: [f32; 3]) -> Pick {
    Pick {
        midx,
        hit: vox_render::Hit {
            index,
            cell,
            normal,
            t: 0.0,
        },
        transform_id: None,
    }
}

#[test]
fn alt_pipette_sets_selected_without_editing() {
    let mut app = VoxIceApp::default();
    app.doc.models = vec![Model::new([4, 4, 4]).unwrap()];
    app.apply_edit(0, vec![edit(1, 2, 3, 5)]);
    app.selected = 1;
    let rev = app.doc.revision;
    let pick = synth_pick(0, 5, [1, 2, 3], [1.0, 0.0, 0.0]);
    app.apply_pick(pick, true, false, false);
    assert_eq!(app.selected, 5);
    assert!(
        app.status.contains("picked color 5"),
        "status: {}",
        app.status
    );
    assert_eq!(app.doc.revision, rev, "pipette must not edit the document");
    assert_eq!(app.doc.models[0].voxel_count(), 1);
    // Alt wins over world mode (checked first in apply_pick).
    app.world_mode = true;
    app.selected = 2;
    app.apply_pick(
        synth_pick(0, 5, [1, 2, 3], [1.0, 0.0, 0.0]),
        true,
        false,
        false,
    );
    assert_eq!(app.selected, 5, "Alt pipette fires in world mode too");
    assert!(app.selected_node.is_none());
}

#[test]
fn shift_swaps_attach_erase_but_not_paint() {
    for (tool, shift, expect_cell, expect_next) in [
        (Tool::Attach, true, 0u8, 0u8),  // Attach+Shift = Erase at cell
        (Tool::Erase, true, 9u8, 7u8),   // Erase+Shift = Attach beyond cell
        (Tool::Paint, true, 7u8, 0u8),   // Paint+Shift = Paint (identity)
        (Tool::Attach, false, 9u8, 7u8), // Attach plain
    ] {
        let mut app = VoxIceApp::default();
        app.doc.models = vec![Model::new([4, 4, 4]).unwrap()];
        app.apply_edit(0, vec![edit(1, 2, 3, 9)]);
        app.selection_model = 0;
        app.brush_mode = BrushMode::Vox;
        app.brush_size = 1;
        app.tool = tool;
        app.selected = 7;
        app.apply_pick(
            synth_pick(0, 9, [1, 2, 3], [1.0, 0.0, 0.0]),
            false,
            shift,
            false,
        );
        assert_eq!(
            app.doc.models[0].get(1, 2, 3).unwrap(),
            expect_cell,
            "{tool:?} shift={shift} cell"
        );
        assert_eq!(
            app.doc.models[0].get(2, 2, 3).unwrap(),
            expect_next,
            "{tool:?} shift={shift} cell+normal"
        );
        assert_eq!(app.tool, tool, "Shift override must not persist");
    }
}

#[test]
fn attach_beyond_model_edge_is_refused() {
    let mut app = VoxIceApp::default();
    app.doc.models = vec![Model::new([4, 4, 4]).unwrap()];
    app.apply_edit(0, vec![edit(3, 2, 3, 9)]);
    app.selection_model = 0;
    app.brush_mode = BrushMode::Vox;
    app.brush_size = 1;
    app.tool = Tool::Attach;
    app.selected = 7;
    let before = app.doc.models[0].clone();
    app.apply_pick(
        synth_pick(0, 9, [3, 2, 3], [1.0, 0.0, 0.0]),
        false,
        false,
        false,
    );
    assert_eq!(app.status, "attach refused: outside model");
    assert_eq!(app.doc.models[0], before);
}

#[test]
fn world_duplicate_brush_offsets_by_model_width() {
    let (mut app, t1, _t2) = two_object_app();
    let nt = app
        .world_duplicate_picked(t1, 0)
        .expect("duplicate applies");
    assert_ne!(nt, t1);
    assert_eq!(
        app.doc.models.len(),
        2,
        "duplicate shares the model (reference)"
    );
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    match g.node(nt) {
        Some(vox_core::scene::Node::Transform {
            frames, child_id, ..
        }) => {
            assert_eq!(frames[0].translation, [2, 0, 0], "offset = model X extent");
            match g.node(*child_id) {
                Some(vox_core::scene::Node::Shape { models, .. }) => {
                    assert_eq!(models.first().map(|m| m.0), Some(0));
                }
                _ => panic!("duplicate child must be a shape"),
            }
        }
        _ => panic!("duplicate must be a transform"),
    }
    assert_eq!(app.selected_node, Some(nt));
}

#[test]
fn world_pattern_placement_offset_and_quarter_turns() {
    for rot in [0u8, 1, 2, 3, 4] {
        let mut app = VoxIceApp::default();
        app.doc.models = vec![
            Model::new([2, 2, 2]).unwrap(),
            Model::new([1, 1, 1]).unwrap(),
        ];
        app.pattern_model = 1;
        app.pattern_offset = [10, 20, 3];
        app.pattern_rot = rot;
        app.selected_layer = 0;
        let nt = app.world_place_pattern([5, 5, 0]).expect("place applies");
        let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
        match g.node(nt) {
            Some(vox_core::scene::Node::Transform {
                frames,
                child_id,
                layer_id,
                ..
            }) => {
                assert_eq!(frames[0].translation, [15, 25, 3], "rot={rot}");
                let turns = rot % 4;
                let mut want = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
                for _ in 0..turns {
                    want = vox_core::world::matmul(&vox_core::world::quarter_turn(2, 1), &want);
                }
                assert_eq!(frames[0].rotation, want, "rot={rot}");
                assert_eq!(*layer_id, 0);
                match g.node(*child_id) {
                    Some(vox_core::scene::Node::Shape { models, .. }) => {
                        assert_eq!(models.first().map(|m| m.0), Some(1));
                    }
                    _ => panic!("pattern child must be a shape"),
                }
            }
            _ => panic!("placed pattern must be a transform"),
        }
        assert_eq!(app.selected_node, Some(nt));
        assert_eq!(
            app.doc.models.len(),
            2,
            "placement shares the pattern model"
        );
    }
}

#[test]
fn world_wrap_selected_tiles_3x3_around_source() {
    let (mut app, t1, _t2) = two_object_app();
    app.wrap_space = [0, 0, 0];
    let nodes_before = vox_core::scene::parse_scene(&app.doc.raw_chunks)
        .unwrap()
        .nodes
        .len();
    app.world_wrap_selected();
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    assert_eq!(g.nodes.len(), nodes_before + 16, "8 clones x 2 nodes");
    assert_eq!(app.doc.models.len(), 2, "wrap clones share models");
    let mut translations: Vec<[i32; 3]> = g
        .nodes
        .iter()
        .filter_map(|n| match n {
            vox_core::scene::Node::Transform { frames, .. } => {
                frames.first().map(|f| f.translation)
            }
            _ => None,
        })
        .collect();
    translations.sort();
    for want in [
        [-2, -1, 0],
        [-2, 0, 0],
        [-2, 1, 0],
        [0, -1, 0],
        [0, 1, 0],
        [2, -1, 0],
        [2, 0, 0],
        [2, 1, 0],
    ] {
        assert!(
            translations.contains(&want),
            "missing wrap offset {want:?} in {translations:?}"
        );
    }
    assert_eq!(
        app.selected_node,
        Some(t1),
        "wrap keeps the source selected"
    );
    // No selection: status explains, scene untouched.
    let (mut app2, _, _) = two_object_app();
    app2.selected_node = None;
    let n0 = vox_core::scene::parse_scene(&app2.doc.raw_chunks)
        .unwrap()
        .nodes
        .len();
    app2.world_wrap_selected();
    assert!(app2.status.contains("wrap"), "status: {}", app2.status);
    assert_eq!(
        vox_core::scene::parse_scene(&app2.doc.raw_chunks)
            .unwrap()
            .nodes
            .len(),
        n0
    );
}

#[test]
fn accumulate_pass_is_running_mean() {
    use super::render_frame::accumulate_pass;
    let mut accum: Vec<[f32; 3]> = Vec::new();
    accumulate_pass(&mut accum, &[[1.0, 0.0, 0.0, 1.0], [0.0, 2.0, 0.0, 1.0]], 0);
    assert_eq!(
        accum,
        vec![[1.0, 0.0, 0.0], [0.0, 2.0, 0.0]],
        "first pass = sample"
    );
    accumulate_pass(&mut accum, &[[3.0, 0.0, 0.0, 1.0], [0.0, 4.0, 0.0, 1.0]], 1);
    assert_eq!(
        accum,
        vec![[2.0, 0.0, 0.0], [0.0, 3.0, 0.0]],
        "mean of two passes"
    );
    accumulate_pass(&mut accum, &[[3.0, 0.0, 3.0, 1.0], [3.0, 3.0, 0.0, 1.0]], 2);
    assert!((accum[0][0] - 7.0 / 3.0).abs() < 1e-6 && (accum[0][2] - 1.0).abs() < 1e-6);
    assert!((accum[1][0] - 1.0).abs() < 1e-6 && (accum[1][1] - 3.0).abs() < 1e-6);
}

#[test]
fn pt_opts_reflect_dof_focus_bloom_controls() {
    let mut app = VoxIceApp::default();
    app.pt_dof_radius = 0.5;
    app.pt_blades = 6;
    app.pt_focus = Some(42.0);
    app.pt_bloom_threshold = 1.5;
    app.pt_bloom_strength = 0.9;
    app.pt_atm_ray_d = 0.7;
    app.pt_atm_mie_d = 0.2;
    app.pt_atm_o3_d = 0.1;
    app.pt_atm_mie_g = 0.5;
    let opts = app.pt_opts_for(0);
    assert_eq!(opts.dof_radius, 0.5);
    assert_eq!(opts.blades, 6);
    assert_eq!(opts.focus_distance, Some(42.0));
    assert_eq!(opts.bloom_threshold, 1.5);
    assert_eq!(opts.bloom_strength, 0.9);
    assert_eq!(opts.atm_ray_d, 0.7);
    assert_eq!(opts.atm_mie_d, 0.2);
    assert_eq!(opts.atm_o3_d, 0.1);
    assert_eq!(opts.atm_mie_g, 0.5);
}

#[test]
fn obj_pattern_load_stores_source_palette_for_match() {
    let dir = std::env::temp_dir().join(format!("voxice-objpat-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Unit cube OBJ (1x1x1 at origin in file space).
    let obj = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\n\
               f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";
    let path = dir.join("cube.obj");
    std::fs::write(&path, obj).unwrap();
    let mut app = VoxIceApp::default();
    app.load_pattern_file_from(&path);
    assert!(
        app.pattern_palette.is_some(),
        "OBJ pattern stores a source palette (status: {})",
        app.status
    );
    app.match_pattern_palette();
    assert!(
        app.status.contains("matched"),
        "match must not refuse OBJ patterns: {}",
        app.status
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn world_boolean_composes_ancestor_rotation() {
    use vox_core::scene::{Frame, Node};
    use vox_core::world::BoolOp;
    // A (2 cells along local X) and B (1 cell) nested under an outer
    // Transform rotated +90deg about Z at [10,0,0]. B's leaf offset
    // [1,0,0] lands its voxel exactly on A's second cell in world
    // space, so Intersect must keep exactly that one cell — only if
    // ancestor rotation composes in bound() (W-06).
    let mut app = VoxIceApp::default();
    let mut a = Model::new([2, 1, 1]).unwrap();
    a.set(0, 0, 0, 2).unwrap();
    a.set(1, 0, 0, 2).unwrap();
    let mut b = Model::new([1, 1, 1]).unwrap();
    b.set(0, 0, 0, 3).unwrap();
    app.doc.models = vec![a, b];
    let outer_frame = Frame::new([10, 0, 0]);
    let mut g = SceneGraph {
        nodes: vec![
            Node::Shape {
                id: 10,
                attrs: vec![],
                models: vec![(0, vec![])],
            },
            Node::Transform {
                id: 11,
                attrs: vec![],
                child_id: 10,
                layer_id: 0,
                frames: vec![Frame::new([0, 0, 0])],
            },
            Node::Shape {
                id: 12,
                attrs: vec![],
                models: vec![(1, vec![])],
            },
            Node::Transform {
                id: 13,
                attrs: vec![],
                child_id: 12,
                layer_id: 0,
                frames: vec![Frame::new([1, 0, 0])],
            },
            Node::Group {
                id: 14,
                attrs: vec![],
                children: vec![11, 13],
            },
            Node::Transform {
                id: 15,
                attrs: vec![],
                child_id: 14,
                layer_id: -1,
                frames: vec![outer_frame],
            },
        ],
        layers: vec![],
    };
    // Set the outer rotation through the codec-aware setter so the
    // `_r` attribute/code round-trips through chunk encoding.
    assert!(vox_core::world::set_transform_frame0(
        &mut g,
        15,
        vox_core::world::quarter_turn(2, 1),
        [10, 0, 0]
    ));
    // Sanity: composed world frames overlap exactly as designed.
    let (ra, ta) = super::world_ops::world_frame_of(&g, 11);
    let (rb, tb) = super::world_ops::world_frame_of(&g, 13);
    let cell = |rot: &[[i32; 3]; 3], t: [i32; 3], p: [i32; 3]| {
        [
            rot[0][0] * p[0] + rot[0][1] * p[1] + rot[0][2] * p[2] + t[0],
            rot[1][0] * p[0] + rot[1][1] * p[1] + rot[1][2] * p[2] + t[1],
            rot[2][0] * p[0] + rot[2][1] * p[1] + rot[2][2] * p[2] + t[2],
        ]
    };
    assert_eq!(
        cell(&ra, ta, [1, 0, 0]),
        cell(&rb, tb, [0, 0, 0]),
        "A cell 2 and B cell coincide in world space"
    );
    app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
    app.selected_node = Some(11);
    app.multi_sel = vec![13];
    app.world_boolean(BoolOp::Intersect);
    let r = &app.doc.models[2];
    assert_eq!(
        r.voxel_count(),
        1,
        "ancestor-composed overlap keeps one cell"
    );
    assert_eq!(r.get(0, 0, 0).unwrap(), 2, "A wins intersect colour");
    // Result world frame equals A's world frame (outer rotation kept
    // through whichever parent add_object chose).
    let g2 = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    let nt = app.selected_node.unwrap();
    let (rrot, rtrans) = super::world_ops::world_frame_of(&g2, nt);
    assert_eq!(rrot, ra, "result world rotation = A world rotation");
    assert_eq!(
        rtrans,
        cell(&ra, ta, [1, 0, 0]),
        "result world origin = A frame applied to the result cell"
    );
}

#[test]
fn replace_current_frame_overwrites_in_place() {
    let (mut app, _t1, _t2) = two_object_app();
    // Pack both models as animation frames 0 and 1.
    app.exec_console("opack");
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    let anims = vox_core::world::animation_models(&g);
    assert_eq!(anims.len(), 2, "pack creates two frames: {anims:?}");
    let (f1, src_mid) = anims[1];
    app.anim_frame = 1;
    app.selection_model = 0; // model 0 carries index 2 at (0,0,0)
    let n_models = app.doc.models.len();
    assert!(app.replace_current_frame());
    assert_eq!(
        app.doc.models.len(),
        n_models,
        "replace must not add models"
    );
    assert_eq!(app.doc.models[src_mid as usize].get(0, 0, 0).unwrap(), 2);
    let g2 = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    let anims2 = vox_core::world::animation_models(&g2);
    assert_eq!(anims2, anims, "frame entries unchanged by replace (f={f1})");
    // Undo restores the overwritten content.
    assert!(app.journal.undo(&mut app.doc));
    assert_eq!(app.doc.models[src_mid as usize].get(0, 0, 0).unwrap(), 3);
}

#[test]
fn world_paste_twice_is_verbatim_no_offset() {
    // REA report 12 §2 [H]: PasteNodes inserts clipboard nodes at
    // their stored translations — no stacking offset arithmetic.
    // (Grouped fixture: reference copy requires a group ancestor,
    // report 15 §4.)
    let (mut app, t1, _t2) = grouped_two_object_app();
    app.world_copy_object(true);
    app.world_paste_object();
    app.world_paste_object();
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    let src_t = match g.node(t1) {
        Some(vox_core::scene::Node::Transform { frames, .. }) => frames[0].translation,
        _ => panic!("source must exist"),
    };
    let pasted: Vec<[i32; 3]> = g
        .nodes
        .iter()
        .filter_map(|n| match n {
            vox_core::scene::Node::Transform { frames, id, .. } if *id != t1 => {
                // Only the two pastes of t1 share its source translation
                // (t2 sits at [1,0,0] in the fixture).
                let t = frames[0].translation;
                (t == src_t).then_some(t)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        pasted.len(),
        2,
        "two pastes at the verbatim source transform: {pasted:?}"
    );
}

#[test]
fn world_boolean_multi_operand_fold_removes_operands() {
    use vox_core::world::BoolOp;
    // A=2 cells (0,0),(1,0); B=1 cell at (1,0); C=1 cell at (1,0)+ext.
    let build = || {
        let mut app = VoxIceApp::default();
        let mut ma = Model::new([3, 1, 1]).unwrap();
        ma.set(0, 0, 0, 2).unwrap();
        ma.set(1, 0, 0, 2).unwrap();
        let mut mb = Model::new([1, 1, 1]).unwrap();
        mb.set(0, 0, 0, 3).unwrap();
        let mut mc = Model::new([1, 1, 1]).unwrap();
        mc.set(0, 0, 0, 4).unwrap();
        app.doc.models = vec![ma, mb, mc];
        let mut g = SceneGraph {
            nodes: vec![],
            layers: vec![],
        };
        let ta = vox_core::world::add_object(&mut g, 0, 0, [0, 0, 0]);
        let tb = vox_core::world::add_object(&mut g, 1, 0, [1, 0, 0]);
        let tc = vox_core::world::add_object(&mut g, 2, 0, [2, 0, 0]);
        app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
        app.selected_node = Some(ta);
        app.multi_sel = vec![tb, tc];
        (app, ta, tb, tc)
    };
    // Union over A,B,C: cells x=0 (A=2), x=1 (A wins=2), x=2 (C=4).
    let (mut app, ta, tb, tc) = build();
    app.world_boolean(BoolOp::Union);
    let r = &app.doc.models[3];
    assert_eq!(r.voxel_count(), 3);
    assert_eq!(r.get(0, 0, 0).unwrap(), 2);
    assert_eq!(r.get(1, 0, 0).unwrap(), 2, "first writer wins the overlap");
    assert_eq!(r.get(2, 0, 0).unwrap(), 4);
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    for gone in [ta, tb, tc] {
        assert!(g.node(gone).is_none(), "operand {gone} removed from scene");
    }
    assert!(
        g.node(app.selected_node.unwrap()).is_some(),
        "result remains"
    );
    // Intersect over A,B,C: only cells covered by ALL operands —
    // none (C misses A/B cells) -> empty result model.
    let (mut app, _, _, _) = build();
    app.world_boolean(BoolOp::Intersect);
    assert_eq!(app.doc.models[3].voxel_count(), 0);
}

#[test]
fn autosave_write_mirror_and_clear_roundtrip() {
    use super::project::{clear_autosaves, write_autosave};
    let dir = std::env::temp_dir().join(format!("voxice-autosave-wc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    let target = dir.join("proj").join("autosave.vox");
    assert!(write_autosave(b"voxbytes", &target));
    assert_eq!(std::fs::read(&target).unwrap(), b"voxbytes");
    // Mirror landed in the cwd copy (cleaned up by the clear below).
    let cwd_copy = std::path::PathBuf::from("autosave.vox");
    let mirrored = cwd_copy.exists();
    clear_autosaves(&[target.clone(), cwd_copy.clone()]);
    assert!(!target.exists());
    if mirrored {
        assert!(!cwd_copy.exists(), "clear removes the cwd mirror too");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn world_copy_captures_last_anchor_group_siblings() {
    // REA reports 12 §2.2 + 15 §4: ocopy payload = selected children
    // of the group ancestor of the LAST snapshot element (tb here,
    // placed last in multi_sel), in group order.
    use vox_core::scene::Node;
    let mut app = VoxIceApp::default();
    app.doc.models = vec![
        Model::new([1, 1, 1]).unwrap(),
        Model::new([1, 1, 1]).unwrap(),
        Model::new([1, 1, 1]).unwrap(),
    ];
    let mut g = SceneGraph {
        nodes: vec![],
        layers: vec![],
    };
    let ta = vox_core::world::add_object(&mut g, 0, 0, [0, 0, 0]);
    let tb = vox_core::world::add_object(&mut g, 1, 0, [5, 0, 0]);
    let tc = vox_core::world::add_object(&mut g, 2, 0, [9, 0, 0]);
    // Group A and B together; C stays at root.
    let grp = vox_core::world::group_nodes(&mut g, &[ta, tb], "g");
    assert!(grp >= 0);
    app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
    app.selected_node = Some(ta);
    app.multi_sel = vec![tc, tb]; // anchor = last element (tb, grouped)
    app.world_copy_object(true);
    assert_eq!(
        app.obj_clipboards.len(),
        2,
        "only anchor-group siblings captured: {}",
        app.status
    );
    let _ = grp;
    // No group ancestor: reference copy FAILS (report 15 §4) and
    // leaves any previous clipboard untouched.
    let (mut app2, t1, t2) = two_object_app();
    app2.selected_node = Some(t1);
    app2.multi_sel = vec![t2];
    app2.world_copy_object(true);
    assert!(
        app2.obj_clipboards.is_empty(),
        "root copy must fail: {}",
        app2.status
    );
    assert!(app2.status.contains("group"), "status: {}", app2.status);
    let _ = Node::Shape {
        id: 0,
        attrs: vec![],
        models: vec![],
    };
}

#[test]
fn turntable_job_honours_cancellation() {
    use super::turntable_job::{run_turntable_job, TurntableJob};
    use std::sync::atomic::AtomicBool;
    let dir = std::env::temp_dir().join(format!("voxice-ttjob-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut m = Model::new([2, 2, 2]).unwrap();
    m.set(0, 0, 0, 1).unwrap();
    let job = TurntableJob {
        model: m,
        palette: vox_core::Palette::default(),
        materials: vox_core::material::default_materials(),
        frames: 3,
        angle_deg: 30.0,
        azimuth0_deg: 0.0,
        elevation_deg: 20.0,
        blur: false,
        pt_opts: None,
        size: 64,
        ambient: 0.3,
        lego_inset: 0.0,
        export_dir: dir.to_string_lossy().into_owned(),
    };
    let cancelled = AtomicBool::new(true);
    assert_eq!(
        run_turntable_job(&job, &cancelled),
        0,
        "pre-cancelled job writes nothing"
    );
    assert!(!dir.join("turntable_00.png").exists());
    let live = AtomicBool::new(false);
    assert_eq!(run_turntable_job(&job, &live), 3);
    for i in 0..3 {
        assert!(
            dir.join(format!("turntable_{i:02}.png")).is_file(),
            "frame {i}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn composite_scene_model_merges_world_positions() {
    use super::project::composite_scene_model;
    let (mut app, _t1, _t2) = two_object_app();
    // t1 at [0,0,0] (model0 voxel (0,0,0)=2), t2 at [1,0,0] (model1 (0,0,0)=3).
    let comp = composite_scene_model(&app.doc).expect("scene composites");
    assert_eq!(comp.size(), [2, 1, 1]);
    assert_eq!(comp.get(0, 0, 0).unwrap(), 2);
    assert_eq!(comp.get(1, 0, 0).unwrap(), 3);
    // Rotated leaf: rotate t1 +90 about Z at [10,0,0], snap must
    // place its voxels along +Y in composite space.
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    let t1 = app.selected_node.unwrap();
    app.apply_scene_op("rot", |gr| {
        vox_core::world::set_transform_frame0(
            gr,
            t1,
            vox_core::world::quarter_turn(2, 1),
            [10, 0, 0],
        )
    });
    let _ = g;
    let comp = composite_scene_model(&app.doc).expect("rotated scene composites");
    // t1 voxel (0,0,0) -> world (10,0,0); t2 voxel -> (1,0,0) unrotated.
    // Union bbox x:1..10, y:0..0 -> size [10,1,1], idx2 at x=9, idx3 at x=0.
    assert_eq!(comp.size(), [10, 1, 1], "size {:?}", comp.size());
    assert_eq!(comp.get(9, 0, 0).unwrap(), 2);
    assert_eq!(comp.get(0, 0, 0).unwrap(), 3);
    // No scene graph -> None (caller falls back to first model).
    app.doc.raw_chunks.clear();
    assert!(composite_scene_model(&app.doc).is_none());
}

#[test]
fn ground_point_hits_plane_and_rejects_horizon() {
    let gp = VoxIceApp::ground_point;
    // Straight down from (1.4, 2.6, 10): rounds to cell (1,3).
    assert_eq!(gp([1.4, 2.6, 10.0], [0.0, 0.0, -1.0]), Some([1, 3, 0]));
    // Slanted: t=10/1=10 at dir z=-1 (unnormalized ok): x=0+0.5*10=5.
    assert_eq!(gp([0.0, 0.0, 10.0], [0.5, 0.0, -1.0]), Some([5, 0, 0]));
    // Horizon-parallel and upward rays never reach the plane.
    assert_eq!(gp([0.0, 0.0, 10.0], [1.0, 0.0, 0.0]), None);
    assert_eq!(gp([0.0, 0.0, 10.0], [0.0, 0.0, 1.0]), None);
    // Below plane looking down: t negative -> None.
    assert_eq!(gp([0.0, 0.0, -3.0], [0.0, 0.0, -1.0]), None);
}

#[test]
fn anim_job_honours_cancellation() {
    use super::turntable_job::{run_anim_job, AnimJob};
    use std::sync::atomic::AtomicBool;
    let dir = std::env::temp_dir().join(format!("voxice-animjob-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut m = Model::new([2, 2, 2]).unwrap();
    m.set(0, 0, 0, 1).unwrap();
    let job = AnimJob {
        frames: vec![(0, m.clone()), (1, m)],
        palette: vox_core::Palette::default(),
        materials: vox_core::material::default_materials(),
        shape: RenderShape::Cube,
        pt_opts: None,
        pt_edge: false,
        size: 64,
        ambient: 0.3,
        cell_size: 1.0,
        lego_inset: 0.0,
        export_dir: dir.to_string_lossy().into_owned(),
    };
    let cancelled = AtomicBool::new(true);
    assert_eq!(run_anim_job(&job, &cancelled), 0);
    assert!(!dir.join("anim_00.png").exists());
    let live = AtomicBool::new(false);
    assert_eq!(run_anim_job(&job, &live), 2);
    assert!(dir.join("anim_00.png").is_file() && dir.join("anim_01.png").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn world_paste_rebases_into_destination_group() {
    // REA report 15 §2.4/§3: stored = ctxCopy ∘ local at copy,
    // pasted = inverse(ctxBefore) ∘ stored at paste, prepended to
    // the destination group (anchor = last before-selected node).
    let mut app = VoxIceApp::default();
    app.doc.models = vec![
        Model::new([1, 1, 1]).unwrap(),
        Model::new([1, 1, 1]).unwrap(),
        Model::new([1, 1, 1]).unwrap(),
    ];
    let mut g = SceneGraph {
        nodes: vec![],
        layers: vec![],
    };
    let t1 = vox_core::world::add_object(&mut g, 0, 0, [10, 0, 0]);
    let t2 = vox_core::world::add_object(&mut g, 1, 0, [11, 0, 0]);
    let t3 = vox_core::world::add_object(&mut g, 2, 0, [100, 0, 0]);
    let g1 = vox_core::world::group_nodes(&mut g, &[t1, t2], "g1");
    let g2 = vox_core::world::group_nodes(&mut g, &[t3], "g2");
    assert!(g1 >= 0 && g2 >= 0);
    app.doc.raw_chunks = vox_core::world::with_scene_chunks(vec![], &g);
    // Copy t1+t2 (ctx fold = [21,0,0]): stored = ctx∘local = [31,0,0] / [32,0,0].
    app.selected_node = Some(t1);
    app.multi_sel = vec![t2];
    app.world_copy_object(true);
    assert_eq!(app.obj_clipboards.len(), 2, "{}", app.status);
    // Paste with t3 (other group) selected: ctxBefore=[100,0,0].
    app.selected_node = Some(t3);
    app.multi_sel.clear();
    app.world_paste_object();
    assert_eq!(app.obj_clipboards.len(), 2);
    let g = vox_core::scene::parse_scene(&app.doc.raw_chunks).unwrap();
    let first = app.selected_node.expect("pasted selected");
    let trans_of = |id: i32| match g.node(id) {
        Some(vox_core::scene::Node::Transform { frames, .. }) => frames[0].translation,
        _ => panic!("transform {id}"),
    };
    assert_eq!(trans_of(first), [-69, 0, 0], "inv([100]) ∘ stored([31])");
    let second = app.multi_sel[0];
    assert_eq!(trans_of(second), [-68, 0, 0], "inv([100]) ∘ stored([32])");
    // Destination group children: pasted prepended before t3.
    match g.node(g2) {
        Some(vox_core::scene::Node::Group { children, .. }) => {
            assert_eq!(children[0], first);
            assert_eq!(children[1], second);
            assert_eq!(children[2], t3);
        }
        _ => panic!("g2 must be a group"),
    }
    // Source group unchanged (its children are t1, t2, and the
    // nested g2 subgroup per group_nodes sample convention).
    match g.node(g1) {
        Some(vox_core::scene::Node::Group { children, .. }) => {
            assert_eq!(children, &vec![t1, t2, g2], "source group untouched");
        }
        _ => panic!("g1 must be a group"),
    }
}
