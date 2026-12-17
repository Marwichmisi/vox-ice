use super::*;

fn vol(palette: &Palette) -> Model {
    let _ = palette;
    Model::new([8, 8, 8]).unwrap()
}

#[test]
fn metadata_parsed() {
    let src = "// xs_begin\n// arg : { var = 'm_radius' name = 'Radius' value = '5' range = '0 64' }\n// xs_end\nfloat map(vec3 v){ return 0.0; }";
    let m = parse_metadata(src);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].var, "m_radius");
    assert_eq!(m[0].default, 5.0);
    assert_eq!(m[0].range, (0.0, 64.0));
}

#[test]
fn xs_rand_step_matches_reference_sequence() {
    // REA 09 §5: seed {17,59,103,157}; first two stepped vec4s
    // (Python-verified against the binary recurrence).
    let mut state = XS_RAND_SEED;
    let first = xs_rand_step(&mut state);
    let expect1 = [0.0509888f32, 0.0188818, 0.0103120, 0.0041509];
    for (got, want) in first.iter().zip(expect1) {
        assert!((got - want).abs() < 1e-6, "first: {got} vs {want}");
    }
    assert_eq!(state, [0x8804, 0x151e7, 0x26ab8, 0x686cd]);
    let second = xs_rand_step(&mut state);
    let expect2 = [0.0520093f32, 0.0192162, 0.5510682, 0.5189935];
    for (got, want) in second.iter().zip(expect2) {
        assert!((got - want).abs() < 1e-6, "second: {got} vs {want}");
    }
}

#[test]
fn sphere_shader_fills_inside_only() {
    let src = "float map(vec3 v){ v = (v - i_volume_size * 0.5) / (i_volume_size * 0.5); return i_color_index * step(length(v), 1.0); }";
    let pal = Palette::default();
    let out = apply_xs(&vol(&pal), &pal, src, &XsParams::default()).unwrap();
    assert!(out.voxel_count() > 100 && out.voxel_count() < 512);
    assert_eq!(out.get(4, 4, 4).unwrap(), 1);
    assert_eq!(out.get(0, 0, 0).unwrap(), 0);
}

#[test]
fn budgets_and_unknowns_fail_cleanly() {
    let pal = Palette::default();
    let loop_src =
        "float map(vec3 v){ float a = 0.0; for(int i=0; i<999999; i++){ a += 1.0; } return a; }";
    let p = XsParams {
        step_budget_per_voxel: 1_000,
        ..Default::default()
    };
    assert!(matches!(
        apply_xs(&vol(&pal), &pal, loop_src, &p),
        Err(XsError::Eval(EvalError::BudgetExceeded))
    ));
    let bad = "float map(vec3 v){ return nope; }";
    assert!(apply_xs(&vol(&pal), &pal, bad, &XsParams::default()).is_err());
}

#[test]
fn shipped_shaders_run() {
    // Sources are read from the reference folder when present:
    // $VOX_FIXTURES_DIR/shader, else the audit workspace path.
    // Skipped only in clean checkouts without any reference folder.
    let env_base = std::env::var("VOX_FIXTURES_DIR").ok();
    let base = match &env_base {
        Some(d) => {
            let dir = std::path::PathBuf::from(d);
            [dir.join("shader"), dir.join("../shader"), dir.clone()]
                .into_iter()
                .find(|p| p.join("sphere.txt").exists())
                .unwrap_or_else(|| dir.join("shader"))
        }
        None => std::path::PathBuf::from(
            "/media/marwane/70C22D9422EFD8893/REA/vox/MagicaVoxel-0.99.7.1-win64/shader",
        ),
    };
    let pal = Palette::default();
    let mut counts = Vec::new();
    for name in [
        "sphere",
        "round",
        "torus",
        "gear",
        "poly",
        "mandelbulb",
        "stair",
    ] {
        let Ok(src) = std::fs::read_to_string(base.join(format!("{name}.txt"))) else {
            if env_base.is_some() {
                panic!("VOX_FIXTURES_DIR set but shader {name}.txt missing in {base:?}");
            }
            continue;
        };
        let p = XsParams {
            sels: vec![7, 8, 9],
            args: [("m_radius".into(), 3.0), ("m_gear".into(), 6.0)]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let out = apply_xs(&vol(&pal), &pal, &src, &p)
            .unwrap_or_else(|e| panic!("shader {name} failed: {e}"));
        let n = out.voxel_count();
        assert!(n > 0, "shader {name} produced an empty volume");
        eprintln!("shader {name}: {n} voxels");
        counts.push(n);
    }
    if std::env::var("VOX_FIXTURES_DIR").is_ok() {
        assert_eq!(counts.len(), 7, "all 7 shipped shaders must run");
        // Distinct shaders must not collapse to identical volumes
        // on the same 8^3 input (count signature sanity).
        let mut uniq = counts.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert!(uniq.len() >= 5, "shader outputs too uniform: {counts:?}");
    }
}

#[test]
fn builtin_voxel_echoes_input() {
    let pal = Palette::default();
    let mut m = Model::new([5, 5, 5]).unwrap();
    m.set(2, 2, 2, 9).unwrap();
    let src = "float map(vec3 p){ return voxel(p); }";
    let out = apply_xs(&m, &pal, src, &XsParams::default()).unwrap();
    assert_eq!(out.voxel_count(), 1);
    assert_eq!(out.get(2, 2, 2).unwrap(), 9);
}

#[test]
fn builtin_palette_reads_rgb() {
    let mut pal = Palette::default();
    pal.set(9, crate::Rgba::new(255, 0, 0, 255));
    let src = "float map(vec3 p){ vec4 c = palette(9.0); return c.r > 0.5 ? 5.0 : 0.0; }";
    let out = apply_xs(&vol(&pal), &pal, src, &XsParams::default()).unwrap();
    assert_eq!(out.voxel_count(), 512);
    assert_eq!(out.get(0, 0, 0).unwrap(), 5);
    pal.set(9, crate::Rgba::new(0, 0, 0, 255));
    let out = apply_xs(&vol(&pal), &pal, src, &XsParams::default()).unwrap();
    assert_eq!(out.voxel_count(), 0);
}

#[test]
fn builtin_color_sel_picks_sels() {
    let pal = Palette::default();
    let params = XsParams {
        sels: vec![7, 9],
        ..Default::default()
    };
    let src = "float map(vec3 p){ return color_sel(1.0); }";
    let out = apply_xs(&vol(&pal), &pal, src, &params).unwrap();
    assert_eq!(out.voxel_count(), 512);
    assert_eq!(out.get(3, 3, 3).unwrap(), 9);
    let src0 = "float map(vec3 p){ return color_sel(5.0); }";
    let out = apply_xs(&vol(&pal), &pal, src0, &params).unwrap();
    assert_eq!(out.get(0, 0, 0).unwrap(), 9, "index clamps to last sel");
}

#[test]
fn uniforms_axis_mirror_rand_iter_args() {
    let pal = Palette::default();
    // i_axis is independent from i_mirror (REA 09/11): axis.x on,
    // mirror.x off still fills.
    let src = "float map(vec3 p){ return i_axis.x > 0.5 && i_mirror.x < 0.5 ? 3.0 : 0.0; }";
    let on = XsParams {
        axis: [true, false, false],
        ..Default::default()
    };
    let out = apply_xs(&vol(&pal), &pal, src, &on).unwrap();
    assert_eq!(out.voxel_count(), 512);
    assert_eq!(out.get(0, 0, 0).unwrap(), 3);
    let out = apply_xs(&vol(&pal), &pal, src, &XsParams::default()).unwrap();
    assert_eq!(out.voxel_count(), 0);
    // i_rand: first stepped value of the reference seed is
    // (0.0509..., 0.0188..., ...) — assert both branches.
    let src = "float map(vec3 p){ return i_rand.x > 0.04 && i_rand.y < 0.05 ? 4.0 : 0.0; }";
    let mut state = XS_RAND_SEED;
    let stepped = XsParams {
        rand: xs_rand_step(&mut state),
        ..Default::default()
    };
    let out = apply_xs(&vol(&pal), &pal, src, &stepped).unwrap();
    assert_eq!(out.voxel_count(), 512);
    let zero = XsParams {
        rand: [0.0; 4],
        ..Default::default()
    };
    let out = apply_xs(&vol(&pal), &pal, src, &zero).unwrap();
    assert_eq!(out.voxel_count(), 0);
    // i_iter: only the second pass fills.
    let src = "float map(vec3 p){ return i_iter > 0.5 ? 6.0 : 0.0; }";
    let two = XsParams {
        iterations: 2,
        ..Default::default()
    };
    let out = apply_xs(&vol(&pal), &pal, src, &two).unwrap();
    assert_eq!(out.voxel_count(), 512);
    assert_eq!(out.get(0, 0, 0).unwrap(), 6);
    let one = XsParams::default();
    let out = apply_xs(&vol(&pal), &pal, src, &one).unwrap();
    assert_eq!(out.voxel_count(), 0);
    // i_args[16] positional uniforms.
    let src = "float map(vec3 p){ return i_args[2]; }";
    let mut p = XsParams::default();
    p.args16[2] = 11.0;
    let out = apply_xs(&vol(&pal), &pal, src, &p).unwrap();
    assert_eq!(out.get(0, 0, 0).unwrap(), 11);
}

#[test]
fn uniforms_color_sels_and_camelcase_aliases() {
    let mut pal = Palette::default();
    pal.set(9, crate::Rgba::new(255, 0, 0, 255));
    // REA 09: i_color_sels[256] palette array + camelCase aliases.
    let src = "float map(vec3 p){ return (i_color_sels[9].r > 0.5 && iMirror.x > 0.5 && iAxis.y < 0.5 && iRand.x > 0.04 && iIter < 0.5 && iFrame < 0.5) ? 5.0 : 0.0; }";
    let mut state = XS_RAND_SEED;
    let params = XsParams {
        mirror: [true, false, false],
        rand: xs_rand_step(&mut state),
        ..Default::default()
    };
    let out = apply_xs(&vol(&pal), &pal, src, &params).unwrap();
    assert_eq!(out.voxel_count(), 512);
    assert_eq!(out.get(0, 0, 0).unwrap(), 5);
    // Out-of-range index is a clean type error, not a panic.
    let bad = "float map(vec3 p){ return i_color_sels[300].r; }";
    assert!(apply_xs(&vol(&pal), &pal, bad, &XsParams::default()).is_err());
}
