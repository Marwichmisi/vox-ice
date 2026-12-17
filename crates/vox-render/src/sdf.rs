//! SDF shape rendering (Sphere / Cylinder voxel shapes) by sphere
//! tracing over a local union-of-primitives field.
//!
//! Each occupied voxel becomes a sphere (Sphere mode) or a vertical
//! capsule segment (Cylinder mode); the field is evaluated over the
//! 3×3×3 neighbourhood of the current cell for speed. Clay mode in the
//! reference is a smoothed isosurface — approximated here by the
//! sphere union with a slightly larger radius (documented).

use vox_core::{Model, Palette};

use crate::raycast::{Camera, RenderOpts};
use crate::Frame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdfShape {
    Sphere,
    Cylinder,
    /// Smoothed union (polynomial smooth-min over spheres):
    /// the reference clay look.
    Clay,
}

/// Polynomial smooth-min (k = smoothing radius).
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 - 0.5 * (a - b) / k).clamp(0.0, 1.0);
    a + (b - a) * h - k * h * (1.0 - h)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt();
    if l > 0.0 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// (distance, nearest occupied palette index) at world point `p`.
fn field(model: &Model, p: [f32; 3], shape: SdfShape, radius_scale: f32) -> (f32, u8) {
    let size = model.size();
    let c = [
        p[0].floor() as i32,
        p[1].floor() as i32,
        p[2].floor() as i32,
    ];
    let mut best = (f32::INFINITY, 0u8);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (x, y, z) = (c[0] + dx, c[1] + dy, c[2] + dz);
                if x < 0
                    || y < 0
                    || z < 0
                    || x as u32 >= size[0]
                    || y as u32 >= size[1]
                    || z as u32 >= size[2]
                {
                    continue;
                }
                let Ok(idx) = model.get(x as u32, y as u32, z as u32) else {
                    continue;
                };
                if idx == 0 {
                    continue;
                }
                let d = match shape {
                    SdfShape::Sphere => {
                        let center = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                        let w = sub(p, center);
                        dot(w, w).sqrt() - 0.55 * radius_scale
                    }
                    SdfShape::Cylinder => {
                        let zc = p[2].clamp(z as f32, z as f32 + 1.0);
                        let q = [x as f32 + 0.5, y as f32 + 0.5, zc];
                        let w = sub(p, q);
                        dot(w, w).sqrt() - 0.55 * radius_scale
                    }
                    SdfShape::Clay => {
                        let center = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                        let w = sub(p, center);
                        dot(w, w).sqrt() - 0.62 * radius_scale
                    }
                };
                if shape == SdfShape::Clay && best.1 != 0 {
                    // Smooth-min blend with the running best field.
                    let blended = smin(best.0, d, 0.45 * radius_scale);
                    if blended < best.0 {
                        best = (blended, idx);
                    }
                } else if d < best.0 {
                    best = (d, idx);
                }
            }
        }
    }
    if best.1 == 0 {
        (2.0, 0)
    } else {
        best
    }
}

fn gradient(model: &Model, p: [f32; 3], shape: SdfShape, radius_scale: f32) -> [f32; 3] {
    let e = 0.05f32;
    let gx = field(model, [p[0] + e, p[1], p[2]], shape, radius_scale).0
        - field(model, [p[0] - e, p[1], p[2]], shape, radius_scale).0;
    let gy = field(model, [p[0], p[1] + e, p[2]], shape, radius_scale).0
        - field(model, [p[0], p[1] - e, p[2]], shape, radius_scale).0;
    let gz = field(model, [p[0], p[1], p[2] + e], shape, radius_scale).0
        - field(model, [p[0], p[1], p[2] - e], shape, radius_scale).0;
    norm([gx, gy, gz])
}

/// Sphere-trace `shape` over the model from `cam`.
pub fn render_sdf(
    model: &Model,
    palette: &Palette,
    cam: &Camera,
    width: u32,
    height: u32,
    opts: &RenderOpts,
    shape: SdfShape,
) -> Frame {
    let forward = norm(sub(cam.target, cam.eye));
    let up_world = if forward[2].abs() > 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = norm(cross(forward, up_world));
    let up = cross(right, forward);
    let aspect = width as f32 / height.max(1) as f32;
    let tan_half = (cam.fov_degrees.clamp(1.0, 359.0).to_radians() / 2.0).tan();
    let light = norm(opts.light_dir);
    let size = model.size();
    let diag =
        ((size[0] * size[0] + size[1] * size[1] + size[2] * size[2]) as f32).sqrt() * 2.0 + 10.0;

    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for py in 0..height {
        let ndc_y = 1.0 - 2.0 * (py as f32 + 0.5) / height.max(1) as f32;
        for px in 0..width {
            let ndc_x = 2.0 * (px as f32 + 0.5) / width.max(1) as f32 - 1.0;
            let dir = norm([
                forward[0] + right[0] * ndc_x * aspect * tan_half + up[0] * ndc_y * tan_half,
                forward[1] + right[1] * ndc_x * aspect * tan_half + up[1] * ndc_y * tan_half,
                forward[2] + right[2] * ndc_x * aspect * tan_half + up[2] * ndc_y * tan_half,
            ]);
            let mut t = 0.0f32;
            let mut pixel = opts.background;
            for _ in 0..128 {
                let p = add(cam.eye, scale(dir, t));
                let (d, idx) = field(model, p, shape, opts.cell_size);
                if idx != 0 && d < 0.005 {
                    let n = gradient(model, p, shape, opts.cell_size);
                    let c = palette.get(idx);
                    let ndl = dot(n, light).max(0.0);
                    let f = opts.ambient + (1.0 - opts.ambient) * ndl;
                    let s = |v: u8| (v as f32 * f).round().clamp(0.0, 255.0) as u8;
                    pixel = [s(c.r), s(c.g), s(c.b), 255];
                    break;
                }
                t += d.clamp(0.02, 1.0);
                if t > diag {
                    break;
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raycast::{frame_camera, RenderOpts};
    use vox_core::Rgba;

    #[test]
    fn sphere_shape_renders_voxel() {
        let mut m = Model::new([4, 4, 4]).unwrap();
        m.set(2, 2, 2, 5).unwrap();
        let mut p = Palette::default();
        p.set(5, Rgba::new(220, 80, 40, 255));
        let cam = frame_camera(&m, 45.0, 35.0, 50.0);
        let f = render_sdf(
            &m,
            &p,
            &cam,
            48,
            36,
            &RenderOpts::default(),
            SdfShape::Sphere,
        );
        let non_bg = f
            .rgba
            .chunks(4)
            .filter(|px| *px != [24, 26, 32, 255])
            .count();
        assert!(non_bg > 10, "sphere blob should be visible ({non_bg} px)");
        let c = render_sdf(
            &m,
            &p,
            &cam,
            48,
            36,
            &RenderOpts::default(),
            SdfShape::Cylinder,
        );
        assert!(
            c.rgba
                .chunks(4)
                .filter(|px| *px != [24, 26, 32, 255])
                .count()
                > 10
        );
    }

    #[test]
    fn clay_shape_renders_voxel() {
        let mut m = Model::new([4, 4, 4]).unwrap();
        m.set(2, 2, 2, 5).unwrap();
        let mut p = Palette::default();
        p.set(5, Rgba::new(220, 80, 40, 255));
        let cam = frame_camera(&m, 45.0, 35.0, 50.0);
        let f = render_sdf(&m, &p, &cam, 32, 32, &RenderOpts::default(), SdfShape::Clay);
        assert!(
            f.rgba
                .chunks(4)
                .filter(|px| *px != [24, 26, 32, 255])
                .count()
                > 10,
            "clay should render the voxel"
        );
    }
}
