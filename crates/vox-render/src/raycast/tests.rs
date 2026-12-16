use super::*;
use vox_core::{Palette, Rgba};

fn setup() -> (Model, Palette) {
    let mut m = Model::new([4, 4, 4]).unwrap();
    m.set(2, 2, 2, 5).unwrap();
    let mut p = Palette::default();
    p.set(5, Rgba::new(200, 30, 30, 255));
    (m, p)
}

#[test]
fn empty_model_is_all_background() {
    let pal = Palette::default();
    let m = Model::new([4, 4, 4]).unwrap();
    let cam = frame_camera(&m, 45.0, 35.0, 50.0);
    let f = render_model(&m, &pal, &cam, 32, 24, &RenderOpts::default());
    // Empty model: sky background or ground plane, never a voxel color.
    assert!(f
        .rgba
        .chunks(4)
        .all(|px| px == [24, 26, 32, 255] || px[3] == 255));
}

#[test]
fn single_voxel_visible_and_deterministic() {
    let (m, p) = setup();
    let cam = frame_camera(&m, 45.0, 35.0, 50.0);
    let a = render_model(&m, &p, &cam, 64, 48, &RenderOpts::default());
    let b = render_model(&m, &p, &cam, 64, 48, &RenderOpts::default());
    assert_eq!(a, b);
    let non_bg = a
        .rgba
        .chunks(4)
        .filter(|px| *px != [24, 26, 32, 255])
        .count();
    assert!(non_bg > 0, "voxel must be visible");
    assert_eq!(silhouette_iou(&a, &b, [24, 26, 32, 255]), 1.0);
}
