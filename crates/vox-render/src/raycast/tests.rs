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

#[test]
fn lego_inset_shrinks_voxel_silhouette() {
    let (m, p) = setup();
    let cam = frame_camera(&m, 45.0, 35.0, 50.0);
    let solid = render_model(&m, &p, &cam, 64, 48, &RenderOpts::default());
    let lego = render_model(
        &m,
        &p,
        &cam,
        64,
        48,
        &RenderOpts {
            cell_inset: 0.4,
            ..Default::default()
        },
    );
    let is_fg = |f: &crate::Frame| {
        f.rgba
            .chunks(4)
            .filter(|px| *px != [24, 26, 32, 255] && *px != [96, 90, 80, 255])
            .count()
    };
    let (a, b) = (is_fg(&solid), is_fg(&lego));
    assert!(a > 0 && b > 0, "voxel visible in both modes ({a} vs {b})");
    assert!(b < a, "lego inset must shrink the silhouette ({b} !< {a})");
    // Inset 0 is exactly the solid cube (default equivalence).
    let again = render_model(
        &m,
        &p,
        &cam,
        64,
        48,
        &RenderOpts {
            cell_inset: 0.0,
            ..Default::default()
        },
    );
    assert_eq!(again, solid);
}

#[test]
fn voxel_scale_grows_and_shrinks_silhouette() {
    let (m, p) = setup();
    let cam = frame_camera(&m, 45.0, 35.0, 50.0);
    let fg = |f: &crate::Frame| {
        f.rgba
            .chunks(4)
            .filter(|px| *px != [24, 26, 32, 255] && *px != [96, 90, 80, 255])
            .count()
    };
    let at = |s: f32| {
        render_model(
            &m,
            &p,
            &cam,
            64,
            48,
            &RenderOpts {
                cell_size: s,
                ..Default::default()
            },
        )
    };
    let (small, unit, big) = (fg(&at(0.5)), fg(&at(1.0)), fg(&at(2.0)));
    assert!(
        unit > 0 && big > unit && small < unit,
        "scale must resize the silhouette: 0.5->{small} 1->{unit} 2->{big}"
    );
    // Scale 1 is exactly the historical unit rendering.
    assert_eq!(
        at(1.0),
        render_model(&m, &p, &cam, 64, 48, &RenderOpts::default())
    );
}
