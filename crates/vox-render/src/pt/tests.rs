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

fn slab_doc() -> Document {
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
    doc
}

#[test]
fn sparse_volume_matches_dense() {
    let doc = slab_doc();
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let dense_opts = PtOpts {
        spp: 4,
        ..Default::default()
    };
    let mut sparse_opts = dense_opts.clone();
    sparse_opts.sparse_volume = true;
    let a = render_path(
        model,
        &doc.palette,
        &doc.materials,
        &cam,
        32,
        24,
        &dense_opts,
    );
    let b = render_path(
        model,
        &doc.palette,
        &doc.materials,
        &cam,
        32,
        24,
        &sparse_opts,
    );
    assert_eq!(a, b, "sparse traversal must not change the image");
}

#[test]
fn hdr_film_matches_render_path() {
    let doc = slab_doc();
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let opts = PtOpts {
        spp: 4,
        ..Default::default()
    };
    let hdr = render_path_hdr(model, &doc.palette, &doc.materials, &cam, 24, 18, &opts);
    let via_film = apply_film(&hdr, 24, 18, &opts);
    let direct = render_path(model, &doc.palette, &doc.materials, &cam, 24, 18, &opts);
    assert_eq!(via_film, direct);
}

#[test]
fn mis_weights_and_sun_pdf() {
    use super::trace::{power_heuristic, sun_disc_pdf};
    assert_eq!(power_heuristic(1.0, 1.0), 0.5);
    assert_eq!(power_heuristic(1.0, 0.0), 1.0);
    assert_eq!(power_heuristic(0.0, 1.0), 0.0);
    assert_eq!(power_heuristic(0.0, 0.0), 0.0);
    let pdf = sun_disc_pdf(&PtOpts::default());
    assert!((180.0..280.0).contains(&pdf), "sun disc pdf {pdf}");
}

#[test]
fn diffuse_budget_zero_darkens() {
    let doc = slab_doc();
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let mean_r = |opts: &PtOpts| -> f64 {
        let f = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, opts);
        f.rgba.chunks(4).map(|px| px[0] as f64).sum::<f64>() / (32.0 * 24.0)
    };
    let full = PtOpts {
        spp: 4,
        ..Default::default()
    };
    let starved = PtOpts {
        diffuse_bounces: 0,
        spp: 4,
        ..Default::default()
    };
    assert!(
        mean_r(&starved) < mean_r(&full),
        "zero diffuse budget must darken the slab"
    );
}

#[test]
fn uniform_sky_is_flat() {
    let mut doc = Document::default();
    doc.models.push(Model::new([4, 4, 4]).unwrap());
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let opts = PtOpts {
        spp: 1,
        sky_mode: SkyMode::Uniform,
        ground: false,
        ..Default::default()
    };
    let f = render_path(model, &doc.palette, &doc.materials, &cam, 8, 8, &opts);
    let first = f.rgba.chunks(4).next().unwrap();
    assert!(
        f.rgba.chunks(4).all(|px| px == first),
        "uniform sky must be flat"
    );
}

#[test]
fn translucent_shadow_attenuates_glass() {
    use super::trace::shadow_transmittance;
    let mut doc = Document::default();
    let mut m = Model::new([3, 3, 3]).unwrap();
    m.set(1, 1, 1, 5).unwrap();
    doc.models.push(m);
    doc.palette.set(5, Rgba::new(180, 220, 255, 255));
    doc.materials[4].props = vec![("_type".into(), "_glass".into())];
    let opts = PtOpts::default();
    let origin = [1.5f32, 1.5, 0.5];
    let dir = [0.0f32, 0.0, 1.0];
    let glass_tr = shadow_transmittance(
        &doc.models[0],
        &doc.palette,
        &doc.materials,
        origin,
        dir,
        &opts,
    );
    assert!(
        glass_tr.iter().all(|v| *v > 0.0) && glass_tr.iter().any(|v| *v < 1.0),
        "glass must attenuate partially: {glass_tr:?}"
    );
    // Opaque voxel in the same spot blocks fully.
    let mut doc2 = Document::default();
    let mut m2 = Model::new([3, 3, 3]).unwrap();
    m2.set(1, 1, 1, 3).unwrap();
    doc2.models.push(m2);
    doc2.palette.set(3, Rgba::new(200, 100, 50, 255));
    let opaque_tr = shadow_transmittance(
        &doc2.models[0],
        &doc2.palette,
        &doc2.materials,
        origin,
        dir,
        &opts,
    );
    assert_eq!(opaque_tr, [0.0; 3]);
    // Clear ray transmits fully.
    let mut doc3 = Document::default();
    doc3.models.push(Model::new([3, 3, 3]).unwrap());
    let clear_tr = shadow_transmittance(
        &doc3.models[0],
        &doc3.palette,
        &doc3.materials,
        origin,
        dir,
        &opts,
    );
    assert_eq!(clear_tr, [1.0; 3]);
}

#[test]
fn film_vignette_expo_aces_and_clamp() {
    // Uniform HDR 8x8.
    let hdr: Vec<[f32; 4]> = vec![[0.5, 0.5, 0.5, 1.0]; 64];
    let base = PtOpts::default();
    let plain = apply_film(&hdr, 8, 8, &base);
    let px = |f: &crate::Frame, x: usize, y: usize| f.rgba[(y * 8 + x) * 4];
    assert_eq!(px(&plain, 0, 0), px(&plain, 4, 4), "no vignette: uniform");
    let vig = PtOpts {
        vignette: 0.9,
        ..base.clone()
    };
    let fv = apply_film(&hdr, 8, 8, &vig);
    assert!(px(&fv, 0, 0) < px(&fv, 4, 4), "vignette darkens corners");
    let expo = PtOpts {
        expo: 2.0,
        ..base.clone()
    };
    let fe = apply_film(&hdr, 8, 8, &expo);
    assert!(px(&fe, 4, 4) > px(&plain, 4, 4), "exposure brightens");
    // ACES vs plain gamma differ on HDR > 1; clamp caps luminance.
    let hot: Vec<[f32; 4]> = vec![[4.0, 4.0, 4.0, 1.0]; 64];
    let gamma_f = apply_film(&hot, 8, 8, &base);
    let aces = PtOpts {
        aces: true,
        ..base.clone()
    };
    let fa = apply_film(&hot, 8, 8, &aces);
    assert_ne!(gamma_f.rgba, fa.rgba, "ACES tonemap must differ from gamma");
    assert!(px(&fa, 4, 4) < 255, "ACES rolls off highlights below clamp");
    let clamped = PtOpts {
        clamp: 0.25,
        expo: 4.0,
        ..base.clone()
    };
    let fc = apply_film(&hot, 8, 8, &clamped);
    assert!(
        px(&fc, 4, 4)
            <= px(
                &apply_film(
                    &hot,
                    8,
                    8,
                    &PtOpts {
                        expo: 4.0,
                        ..base.clone()
                    }
                ),
                4,
                4
            )
    );
}

#[test]
fn projections_differ_and_transparent_bg_clears_alpha() {
    let mut doc = Document::default();
    let mut m = Model::new([6, 6, 6]).unwrap();
    for z in 0..6u32 {
        for y in 0..6u32 {
            for x in 0..6u32 {
                if x == 0 || z == 0 {
                    m.set(x, y, z, 3).unwrap();
                }
            }
        }
    }
    doc.models.push(m);
    doc.palette.set(3, Rgba::new(180, 120, 70, 255));
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let render = |projection: ProjMode| {
        let opts = PtOpts {
            spp: 2,
            projection,
            ..Default::default()
        };
        render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &opts)
    };
    let persp = render(ProjMode::Perspective);
    let stereo = render(ProjMode::Stereographic);
    let pano = render(ProjMode::Panorama);
    assert_ne!(persp.rgba, stereo.rgba, "stereographic must differ");
    assert_ne!(persp.rgba, pano.rgba, "panorama must differ");
    // Transparent background: empty model misses everywhere -> alpha 0.
    let empty = Model::new([2, 2, 2]).unwrap();
    let opts = PtOpts {
        spp: 1,
        transparent_bg: true,
        ground: false,
        ..Default::default()
    };
    let hdr = render_path_hdr(&empty, &doc.palette, &doc.materials, &cam, 16, 12, &opts);
    assert!(
        hdr.iter().all(|p| p[3] == 0.0),
        "transparent misses keep alpha 0"
    );
    let opts = PtOpts {
        spp: 1,
        transparent_bg: false,
        ground: false,
        ..Default::default()
    };
    let hdr = render_path_hdr(&empty, &doc.palette, &doc.materials, &cam, 16, 12, &opts);
    assert!(hdr.iter().all(|p| p[3] == 1.0), "opaque sky keeps alpha 1");
}

#[test]
fn horizon_band_and_ground_grid_change_pixels() {
    let mut doc = Document::default();
    let mut m = Model::new([4, 4, 4]).unwrap();
    m.set(1, 1, 1, 3).unwrap();
    doc.models.push(m);
    doc.palette.set(3, Rgba::new(180, 120, 70, 255));
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 8.0, 50.0);
    let base = PtOpts {
        spp: 2,
        ..Default::default()
    };
    let a = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &base);
    let hz = PtOpts {
        horizon: 0.5,
        horizon_color: [1.0, 0.0, 0.0],
        ..base.clone()
    };
    let b = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &hz);
    assert_ne!(a.rgba, b.rgba, "horizon band must change the image");
    let nogrid = PtOpts {
        ground_grid: false,
        ..base.clone()
    };
    let c = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &nogrid);
    assert_ne!(
        a.rgba, c.rgba,
        "ground grid toggle must change ground pixels"
    );
}

#[test]
fn lobe_budgets_gate_their_bounces() {
    // Diffuse budget 0: diffuse surfaces receive no shading at all
    // (first diffuse hit stops the path), so the frame differs from
    // the default budget and is darker on the model.
    let mut doc = Document::default();
    let mut m = Model::new([8, 8, 8]).unwrap();
    for z in 0..4u32 {
        for y in 0..8u32 {
            for x in 0..8u32 {
                m.set(x, y, z, 3).unwrap();
            }
        }
    }
    doc.models.push(m);
    doc.palette.set(3, Rgba::new(200, 120, 60, 255));
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let render =
        |opts: &PtOpts| render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, opts);
    let base = PtOpts {
        spp: 4,
        ..Default::default()
    };
    let full = render(&base);
    let nodiff = render(&PtOpts {
        diffuse_bounces: 0,
        ..base.clone()
    });
    assert_ne!(full.rgba, nodiff.rgba, "diffuse budget must gate shading");
    let mean = |f: &crate::Frame| {
        f.rgba.iter().map(|&b| b as u32).sum::<u32>() as f64 / f.rgba.len() as f64
    };
    assert!(
        mean(&nodiff) < mean(&full),
        "zero diffuse budget must darken"
    );

    // Specular budget 0: metal/glass surfaces stop instead of
    // reflecting, changing the frame vs the default budget.
    let mut doc2 = Document::default();
    let mut m2 = Model::new([6, 6, 6]).unwrap();
    m2.set(3, 3, 3, 5).unwrap();
    m2.set(3, 3, 4, 9).unwrap();
    doc2.models.push(m2);
    doc2.palette.set(5, Rgba::new(200, 200, 210, 255));
    doc2.palette.set(9, Rgba::new(255, 180, 60, 255));
    doc2.materials[4].props = vec![
        ("_type".into(), "_metal".into()),
        ("_rough".into(), "0.1".into()),
    ];
    doc2.materials[8].props = vec![
        ("_type".into(), "_emit".into()),
        ("_emit".into(), "3.0".into()),
        ("_flux".into(), "1.0".into()),
    ];
    let model2 = &doc2.models[0];
    let cam2 = frame_camera(model2, 45.0, 35.0, 50.0);
    let full2 = render_path(model2, &doc2.palette, &doc2.materials, &cam2, 32, 24, &base);
    let nospec = render_path(
        model2,
        &doc2.palette,
        &doc2.materials,
        &cam2,
        32,
        24,
        &PtOpts {
            specular_bounces: 0,
            ..base.clone()
        },
    );
    assert_ne!(
        full2.rgba, nospec.rgba,
        "specular budget must gate reflections"
    );

    // Scatter budget 0: the media wall never scatters (path stops at
    // the medium entry), changing the frame behind it.
    let mut doc3 = Document::default();
    let mut m3 = Model::new([6, 6, 6]).unwrap();
    for y in 0..6u32 {
        for z in 0..6u32 {
            m3.set(3, y, z, 5).unwrap();
        }
    }
    m3.set(4, 3, 3, 9).unwrap();
    doc3.models.push(m3);
    doc3.palette.set(5, Rgba::new(180, 180, 180, 255));
    doc3.palette.set(9, Rgba::new(255, 180, 60, 255));
    doc3.materials[4].props = vec![
        ("_type".into(), "_media".into()),
        ("_density".into(), "2.0".into()),
        ("_g".into(), "0.4".into()),
    ];
    doc3.materials[8].props = vec![
        ("_type".into(), "_emit".into()),
        ("_emit".into(), "3.0".into()),
        ("_flux".into(), "1.0".into()),
    ];
    let model3 = &doc3.models[0];
    let cam3 = frame_camera(model3, 45.0, 35.0, 50.0);
    let full3 = render_path(model3, &doc3.palette, &doc3.materials, &cam3, 32, 24, &base);
    let noscat = render_path(
        model3,
        &doc3.palette,
        &doc3.materials,
        &cam3,
        32,
        24,
        &PtOpts {
            scatter_bounces: 0,
            ..base.clone()
        },
    );
    assert_ne!(
        full3.rgba, noscat.rgba,
        "scatter budget must gate media scattering"
    );
}

#[test]
fn sun_direct_lighting_applies_beyond_first_bounce() {
    // A diffuse floor lit only via a metal mirror bounce: with
    // direct sun evaluated at every diffuse vertex (MIS), the
    // floor receives sun through the mirror path; restricting NEE
    // to the first hit made such secondary diffuse vertices black
    // in direct sun. Scene: emissive-free floor + metal tile above
    // it facing the sun/camera diagonal; assert the frame is not
    // the black-budget frame and is deterministic.
    let mut doc = Document::default();
    let mut m = Model::new([8, 8, 8]).unwrap();
    for y in 0..8u32 {
        for x in 0..8u32 {
            m.set(x, y, 0, 3).unwrap();
        }
    }
    m.set(4, 4, 5, 5).unwrap();
    doc.models.push(m);
    doc.palette.set(3, Rgba::new(190, 160, 120, 255));
    doc.palette.set(5, Rgba::new(210, 210, 220, 255));
    doc.materials[4].props = vec![
        ("_type".into(), "_metal".into()),
        ("_rough".into(), "0.05".into()),
    ];
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let opts = PtOpts {
        spp: 8,
        bounces: 6,
        ..Default::default()
    };
    let a = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &opts);
    let b = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &opts);
    assert_eq!(a, b, "multi-bounce direct lighting stays deterministic");
    let bright = a.rgba.chunks(4).filter(|p| p[0] > 100).count();
    assert!(
        bright > 0,
        "floor must receive direct sun (incl. secondary vertices)"
    );
    // Sun off must darken the same frame (direct term is real).
    let nosun = render_path(
        model,
        &doc.palette,
        &doc.materials,
        &cam,
        32,
        24,
        &PtOpts {
            sun_enabled: false,
            ..opts
        },
    );
    assert_ne!(a.rgba, nosun.rgba);
}

#[test]
fn dof_and_bloom_change_the_frame() {
    let mut doc = Document::default();
    let mut m = Model::new([8, 8, 8]).unwrap();
    m.set(4, 4, 4, 9).unwrap();
    m.set(2, 2, 2, 3).unwrap();
    doc.models.push(m);
    doc.palette.set(9, Rgba::new(255, 200, 100, 255));
    doc.palette.set(3, Rgba::new(120, 160, 220, 255));
    doc.materials[8].props = vec![
        ("_type".into(), "_emit".into()),
        ("_emit".into(), "4.0".into()),
        ("_flux".into(), "1.0".into()),
    ];
    let model = &doc.models[0];
    let cam = frame_camera(model, 45.0, 35.0, 50.0);
    let base = PtOpts {
        spp: 8,
        ..Default::default()
    };
    let sharp = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &base);
    let dof = render_path(
        model,
        &doc.palette,
        &doc.materials,
        &cam,
        32,
        24,
        &PtOpts {
            dof_radius: 0.6,
            blades: 6,
            focus_distance: Some(18.0),
            ..base.clone()
        },
    );
    assert_ne!(sharp.rgba, dof.rgba, "thin-lens DoF must change the frame");
    let bloom = render_path(
        model,
        &doc.palette,
        &doc.materials,
        &cam,
        32,
        24,
        &PtOpts {
            bloom_threshold: 0.5,
            bloom_strength: 1.5,
            ..base.clone()
        },
    );
    assert_ne!(sharp.rgba, bloom.rgba, "bloom must change the frame");
}

#[test]
fn fresnel_exact_values_and_tir() {
    // Normal incidence, ior 1.5: ((1-1.5)/(1+1.5))^2 = 0.04.
    assert!(
        (fresnel(1.0, 1.5) - 0.04).abs() < 1e-6,
        "{}",
        fresnel(1.0, 1.5)
    );
    // Grazing incidence tends to 1.
    assert!(fresnel(0.01, 1.5) > 0.9);
    assert!(fresnel(0.0, 1.5) > 0.99);
    // Entry-side (air->glass, eta=2/3) never TIRs; exact Snell value
    // at cosi=0.5 is (rs+rp)/2 ≈ 0.08919.
    assert!(
        (fresnel(0.5, 1.5) - 0.08919).abs() < 1e-4,
        "{}",
        fresnel(0.5, 1.5)
    );
    // Monotone: reflectance falls as incidence turns normal.
    let mut prev = f32::INFINITY;
    for i in 0..=20 {
        let c = i as f32 / 20.0;
        let f = fresnel(c, 1.5);
        assert!(f <= prev + 1e-6, "non-monotone at cosi={c}: {f} > {prev}");
        prev = f;
    }
    // ior=1 (air) never reflects.
    assert!(fresnel(0.7, 1.0).abs() < 1e-6);
}
