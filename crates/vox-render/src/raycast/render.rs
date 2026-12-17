//! Flat-shaded preview rendering over the DDA (extracted from
//! raycast.rs; behaviour unchanged).

use vox_core::{Model, Palette};

use super::{cross, dot, norm, sub, trace, Camera, RenderOpts};
use crate::Frame;

/// Render one model. Deterministic: same inputs ⇒ identical pixels.
pub fn render_model(
    model: &Model,
    palette: &Palette,
    cam: &Camera,
    width: u32,
    height: u32,
    opts: &RenderOpts,
) -> Frame {
    let forward = norm(sub(cam.target, cam.eye));
    let up_world = if forward[2].abs() > 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = norm(cross(forward, up_world));
    let up = cross(right, forward);
    let aspect = if height == 0 {
        1.0
    } else {
        width as f32 / height as f32
    };
    let tan_half = (cam.fov_degrees.clamp(1.0, 359.0).to_radians() / 2.0).tan();
    let light = norm(opts.light_dir);

    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for py in 0..height {
        // NDC: x in [-aspect, aspect]*tan, y in [-1,1]*tan (y up), flipped for rows.
        let ndc_y = 1.0 - 2.0 * (py as f32 + 0.5) / height.max(1) as f32;
        for px in 0..width {
            let ndc_x = 2.0 * (px as f32 + 0.5) / width.max(1) as f32 - 1.0;
            let (origin, dir) = if let Some(scale) = cam.orthographic_scale {
                let o = [
                    cam.eye[0]
                        + right[0] * ndc_x * aspect * scale / 2.0
                        + up[0] * ndc_y * scale / 2.0,
                    cam.eye[1]
                        + right[1] * ndc_x * aspect * scale / 2.0
                        + up[1] * ndc_y * scale / 2.0,
                    cam.eye[2]
                        + right[2] * ndc_x * aspect * scale / 2.0
                        + up[2] * ndc_y * scale / 2.0,
                ];
                (o, forward)
            } else {
                let d = norm([
                    forward[0] + right[0] * ndc_x * aspect * tan_half + up[0] * ndc_y * tan_half,
                    forward[1] + right[1] * ndc_x * aspect * tan_half + up[1] * ndc_y * tan_half,
                    forward[2] + right[2] * ndc_x * aspect * tan_half + up[2] * ndc_y * tan_half,
                ]);
                (cam.eye, d)
            };
            // Voxel scale (R-05): trace in unit space by dividing
            // the ray origin by cell_size (directions/normals are
            // scale-invariant); the ground grid follows suit.
            let s = opts.cell_size.max(0.01);
            let t_origin = [origin[0] / s, origin[1] / s, origin[2] / s];
            let pixel = match trace(model, t_origin, dir, None, opts.cell_inset, None) {
                Some(hit) => {
                    let c = palette.get(hit.index);
                    let normal = hit.normal;
                    let ndl = dot(normal, light).max(0.0);
                    let f = opts.ambient + (1.0 - opts.ambient) * ndl;
                    let s = |v: u8| (v as f32 * f).round().clamp(0.0, 255.0) as u8;
                    [s(c.r), s(c.g), s(c.b), 255]
                }
                None => match (opts.ground_color, dir[2] < -0.001) {
                    (Some(g), true) => {
                        let t = -t_origin[2] / dir[2];
                        if t > 0.0 {
                            let px = t_origin[0] + dir[0] * t;
                            let py = t_origin[1] + dir[1] * t;
                            let on_grid = px.fract().abs() < 0.04
                                || px.fract() > 0.96
                                || py.fract().abs() < 0.04
                                || py.fract() > 0.96;
                            let f = if on_grid { 0.62 } else { 1.0 };
                            let s = |v: u8| (v as f32 * f).round() as u8;
                            [s(g[0]), s(g[1]), s(g[2]), 255]
                        } else {
                            opts.background
                        }
                    }
                    _ => opts.background,
                },
            };
            let o = ((py * width + px) * 4) as usize;
            rgba[o..o + 4].copy_from_slice(&pixel);
        }
    }
    Frame {
        width,
        height,
        rgba,
    }
}
