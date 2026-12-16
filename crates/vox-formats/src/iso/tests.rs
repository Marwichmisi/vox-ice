
use super::*;
use vox_core::{Model, Rgba};

fn decode(png: &[u8]) -> image::RgbaImage {
    image::load_from_memory(png).unwrap().to_rgba8()
}

fn single() -> Document {
    let mut doc = Document::default();
    let mut m = Model::new([1, 1, 1]).unwrap();
    m.set(0, 0, 0, 2).unwrap();
    doc.models.push(m);
    // Alpha 0 on purpose: iso pixels must still be opaque (§1.3).
    doc.palette.set(2, Rgba::new(100, 100, 100, 0));
    doc
}

#[test]
fn canvas_formula_single_voxel_and_bbox() {
    // 1 voxel, shipped config: 17x17 per view (§6 of the report).
    let p1 = IsoParams {
        views: 1,
        outline: true,
        ..Default::default()
    };
    assert_eq!(p1.canvas(1, 1, 1), (17, 17));
    assert_eq!(IsoParams::default().canvas(1, 1, 1), (68, 17));
    // 3x3x3 bbox, 4 views: 132x33 (report §6 first row).
    assert_eq!(IsoParams::default().canvas(3, 3, 3), (132, 33));
}

#[test]
fn plain_faces_exact_colours_and_flip() {
    let doc = single();
    let params = IsoParams {
        views: 1,
        outline: false,
        ..Default::default()
    };
    let img = decode(&export_iso_png_ex(&doc, &params).unwrap());
    assert_eq!(img.dimensions(), (16, 17), "W without outline slack");
    // Dense voxel (1,1,1): bx=8, by=4 pre-flip; final y = 16-py.
    // Top bottom tip (8,12) -> (8,4), top factors x100.
    assert_eq!(img.get_pixel(8, 4).0, [117, 115, 125, 255]);
    // Left face pixel (7,4) -> (7,12).
    assert_eq!(img.get_pixel(7, 12).0, [37, 35, 55, 255]);
    // Right face pixel (8,4) pre-flip -> (8,12).
    assert_eq!(img.get_pixel(8, 12).0, [87, 85, 95, 255]);
    // Background stays transparent black.
    assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 0]);
    assert_eq!(img.get_pixel(15, 16).0, [0, 0, 0, 0]);
}

#[test]
fn outline_mode_paints_black_and_bevel() {
    let doc = single();
    let params = IsoParams {
        views: 1,
        ..Default::default()
    };
    let img = decode(&export_iso_png_ex(&doc, &params).unwrap());
    assert_eq!(img.dimensions(), (17, 17));
    // Bottom tip of the top face (8,12 pre-flip) is overwritten
    // black by the top-edge rule -> final (8,4).
    assert_eq!(img.get_pixel(8, 4).0, [0, 0, 0, 255]);
    // Centre bevel line below the black top-edge overwrite:
    // pre-flip (8,5) -> final (8,11); pack(n + bevel) with
    // n = 100/255 and bevel 0.13 gives 133 per channel.
    assert_eq!(img.get_pixel(8, 11).0, [133, 133, 133, 255]);
    // Pre-flip (8,4) itself becomes the k=0 black top edge.
    assert_eq!(img.get_pixel(8, 12).0, [0, 0, 0, 255]);
}

#[test]
fn views_strip_and_canvas_from_bbox() {
    let mut doc = Document::default();
    let mut m = Model::new([3, 2, 2]).unwrap();
    m.set(0, 0, 0, 2).unwrap();
    m.set(2, 1, 1, 2).unwrap();
    doc.models.push(m);
    doc.palette.set(2, Rgba::new(200, 50, 10, 255));
    let img = decode(&export_iso_png(&doc, 2, 4, 4).unwrap());
    // bbox 3x2x2: W_view=(3+2+2)*4+1=29, total 116; H=1+8+5*2+2*4=27.
    assert_eq!(img.dimensions(), (116, 27));
}

#[test]
fn empty_model_rejected() {
    let mut doc = Document::default();
    doc.models.push(Model::new([1, 1, 1]).unwrap());
    assert!(matches!(
        export_iso_png_ex(&doc, &IsoParams::default()),
        Err(VolumesError::EmptyModel)
    ));
}
