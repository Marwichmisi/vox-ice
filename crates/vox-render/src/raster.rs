//! CPU triangle rasterizer for marching-cubes meshes (Render shape
//! mode *Marching Cubes*): z-buffered barycentric fill, flat shading.

use crate::raycast::Camera;
use crate::Frame;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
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

/// Rasterize a triangle mesh (vertex positions + RGB colors, index
/// triples) from `cam`. Background is a vertical sky gradient.
pub fn render_mesh(
    verts: &[([f32; 3], [u8; 3])],
    faces: &[[usize; 3]],
    cam: &Camera,
    width: u32,
    height: u32,
    light_dir: [f32; 3],
    ambient: f32,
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
    let light = norm(light_dir);
    let focal_h = height as f32 / (2.0 * tan_half);

    let project = |p: [f32; 3]| -> Option<([f32; 2], f32)> {
        let d = sub(p, cam.eye);
        let cz = dot(d, forward);
        if cz <= 0.01 {
            return None;
        }
        let sx = width as f32 / 2.0 + dot(d, right) / cz * focal_h;
        let sy = height as f32 / 2.0 - dot(d, up) / cz * focal_h;
        let _ = aspect;
        Some(([sx, sy], cz))
    };

    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        let t = y as f32 / height.max(1) as f32;
        for x in 0..width {
            let o = ((y * width + x) * 4) as usize;
            rgba[o] = (90.0 + 60.0 * (1.0 - t)) as u8;
            rgba[o + 1] = (120.0 + 40.0 * (1.0 - t)) as u8;
            rgba[o + 2] = (170.0 + 30.0 * (1.0 - t)) as u8;
            rgba[o + 3] = 255;
        }
    }
    let mut zbuf = vec![f32::INFINITY; (width * height) as usize];

    for f in faces {
        let (v0, c0) = verts[f[0]];
        let (v1, c1) = verts[f[1]];
        let (v2, c2) = verts[f[2]];
        let (Some((p0, z0)), Some((p1, z1)), Some((p2, z2))) =
            (project(v0), project(v1), project(v2))
        else {
            continue;
        };
        let n = norm(cross(sub(v1, v0), sub(v2, v0)));
        // Back-face cull: visible if normal faces the eye.
        if dot(n, sub(cam.eye, v0)) <= 0.0 {
            continue;
        }
        let ndl = dot(n, light).max(0.0);
        let shade = ambient + (1.0 - ambient) * ndl;
        let minx = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as i32;
        let maxx = p0[0].max(p1[0]).max(p2[0]).ceil().min(width as f32 - 1.0) as i32;
        let miny = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as i32;
        let maxy = p0[1].max(p1[1]).max(p2[1]).ceil().min(height as f32 - 1.0) as i32;
        let denom = (p1[1] - p2[1]) * (p0[0] - p2[0]) + (p2[0] - p1[0]) * (p0[1] - p2[1]);
        if denom.abs() < f32::EPSILON {
            continue;
        }
        for y in miny..=maxy {
            for x in minx..=maxx {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((p1[1] - p2[1]) * (px - p2[0]) + (p2[0] - p1[0]) * (py - p2[1])) / denom;
                let w1 = ((p2[1] - p0[1]) * (px - p2[0]) + (p0[0] - p2[0]) * (py - p2[1])) / denom;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * z0 + w1 * z1 + w2 * z2;
                let idx = (y as u32 * width + x as u32) as usize;
                if z >= zbuf[idx] {
                    continue;
                }
                zbuf[idx] = z;
                let mixc = |a: u8, b: u8, c: u8| {
                    ((a as f32 * w0 + b as f32 * w1 + c as f32 * w2) * shade).clamp(0.0, 255.0)
                        as u8
                };
                let o = idx * 4;
                rgba[o] = mixc(c0[0], c1[0], c2[0]);
                rgba[o + 1] = mixc(c0[1], c1[1], c2[1]);
                rgba[o + 2] = mixc(c0[2], c1[2], c2[2]);
                rgba[o + 3] = 255;
            }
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
    use crate::raycast::Camera;

    #[test]
    fn triangle_renders_non_background() {
        let cam = Camera {
            eye: [0.0, -10.0, 0.0],
            target: [0.0, 0.0, 0.0],
            fov_degrees: 50.0,
            orthographic_scale: None,
        };
        let verts = vec![
            ([-2.0, 0.0, -2.0], [255u8, 0, 0]),
            ([2.0, 0.0, -2.0], [0, 255, 0]),
            ([0.0, 0.0, 2.0], [0, 0, 255]),
        ];
        let f = render_mesh(&verts, &[[0, 1, 2]], &cam, 32, 32, [0.0, 0.0, 1.0], 0.4);
        let center = f.rgba.chunks(4).nth(16 * 32 + 16).unwrap();
        assert!(
            center[0] > 20 || center[1] > 20 || center[2] > 20,
            "centre should be shaded: {center:?}"
        );
    }
}
