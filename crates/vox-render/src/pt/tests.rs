
use super::*;
use crate::raycast::frame_camera;
use vox_core::{Document, Rgba};

#[test]
fn deterministic_and_nonempty() {
    let mut doc = Document::default();
    let mut m = Model::new([8, 8, 8]).unwrap();
    for z in 0..4 {
        for y in 0..8 {
            for x in 0..8 {
                m.set(x, y, z, 3).unwrap();
            }
        }
    }
    doc.models.push(m);
    doc.palette.set(3, Rgba::new(200, 120, 60, 255));
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let opts = PtOpts {
        spp: 4,
        ..Default::default()
    };
    let a = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &opts);
    let b = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &opts);
    assert_eq!(a, b, "path tracer must be deterministic for a fixed seed");
    let non_sky = a.rgba.chunks(4).filter(|px| px[3] == 255).count();
    assert_eq!(non_sky, 32 * 24);
}

#[test]
fn emissive_voxel_is_bright() {
    let mut doc = Document::default();
    let mut m = Model::new([4, 4, 4]).unwrap();
    m.set(2, 2, 2, 9).unwrap();
    doc.models.push(m);
    doc.palette.set(9, Rgba::new(255, 200, 100, 255));
    doc.materials[8].props = vec![
        ("_type".into(), "_emit".into()),
        ("_emit".into(), "2.0".into()),
        ("_flux".into(), "2.0".into()),
    ];
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let opts = PtOpts {
        spp: 8,
        ..Default::default()
    };
    let f = render_path(model, &doc.palette, &doc.materials, &cam, 48, 36, &opts);
    let max_r = f.rgba.chunks(4).map(|px| px[0]).max().unwrap();
    assert!(
        max_r >= 200,
        "emissive voxel should be bright, max r={max_r}"
    );
}

#[test]
fn glass_transmits_and_ibl_samples() {
    // Equirect sampling sanity (u wraps atan2(y,x)).
    let ibl = IblMap {
        width: 2,
        height: 1,
        pixels: vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
    };
    assert_eq!(ibl.sample([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
    assert_eq!(ibl.sample([-1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    // Glass voxel in front of an emissive voxel: centre pixels must
    // receive transmitted light (brighter than pure sky gradient).
    let mut doc = Document::default();
    let mut m = Model::new([8, 8, 8]).unwrap();
    m.set(4, 4, 3, 5).unwrap();
    m.set(4, 4, 5, 9).unwrap();
    doc.models.push(m);
    doc.palette.set(5, Rgba::new(180, 220, 255, 255));
    doc.palette.set(9, Rgba::new(255, 180, 60, 255));
    doc.materials[4].props = vec![
        ("_type".into(), "_glass".into()),
        ("_ri".into(), "1.5".into()),
    ];
    doc.materials[8].props = vec![
        ("_type".into(), "_emit".into()),
        ("_emit".into(), "3.0".into()),
        ("_flux".into(), "1.0".into()),
    ];
    let model = &doc.models[0];
    let cam = Camera {
        eye: [4.5, 4.5, -6.0],
        target: [4.5, 4.5, 4.0],
        fov_degrees: 50.0,
        orthographic_scale: None,
    };
    let opts = PtOpts {
        spp: 16,
        bounces: 6,
        ..Default::default()
    };
    let f = render_path(model, &doc.palette, &doc.materials, &cam, 32, 32, &opts);
    let centre = f.rgba.chunks(4).nth(16 * 32 + 16).unwrap();
    // Transmitted warm emit light should dominate the centre pixel.
    assert!(centre[0] > 120, "glass transmission too dark: {centre:?}");
}

#[test]
fn scatter_media_dims_emit_behind_it() {
    // A `_media` wall (sigma high) between camera and an emissive
    // voxel must attenuate/scatter the centre pixel relative to
    // the same scene without the wall, deterministically.
    let scene = |with_media: bool| {
        let mut doc = Document::default();
        let mut m = Model::new([8, 8, 8]).unwrap();
        for z in 0..8 {
            for y in 0..8 {
                for x in 0..8 {
                    m.set(x, y, z, 3).unwrap();
                }
            }
        }
        // Front wall at z=0 (camera side), emissive slab behind.
        if with_media {
            for y in 0..8 {
                for x in 0..8 {
                    m.set(x, y, 0, 5).unwrap();
                    m.set(x, y, 1, 5).unwrap();
                }
            }
            doc.materials[4].props = vec![
                ("_type".into(), "_media".into()),
                ("_sigma".into(), "2.5".into()),
                ("_g".into(), "0.2".into()),
            ];
        }
        for y in 0..8 {
            for x in 0..8 {
                m.set(x, y, 4, 9).unwrap();
            }
        }
        doc.models.push(m);
        doc.palette.set(3, Rgba::new(200, 120, 60, 255));
        doc.palette.set(5, Rgba::new(220, 220, 220, 255));
        doc.palette.set(9, Rgba::new(255, 180, 60, 255));
        doc.materials[8].props = vec![
            ("_type".into(), "_emit".into()),
            ("_emit".into(), "3.0".into()),
            ("_flux".into(), "1.0".into()),
        ];
        let cam = Camera {
            eye: [4.5, 4.5, -6.0],
            target: [4.5, 4.5, 4.0],
            fov_degrees: 50.0,
            orthographic_scale: None,
        };
        let opts = PtOpts {
            spp: 16,
            bounces: 8,
            ..Default::default()
        };
        render_path(
            &doc.models[0],
            &doc.palette,
            &doc.materials,
            &cam,
            32,
            32,
            &opts,
        )
    };
    let plain = scene(false);
    let veiled = scene(true);
    assert_eq!(plain, scene(false), "scatter scene must be deterministic");
    let centre = |f: &Frame| f.rgba.chunks(4).nth(16 * 32 + 16).unwrap()[0] as u32;
    assert!(
        centre(&veiled) < centre(&plain),
        "media wall should dim the emit behind it: {} vs {}",
        centre(&veiled),
        centre(&plain)
    );
}
