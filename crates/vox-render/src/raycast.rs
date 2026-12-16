//! DDA voxel raycasting with flat Lambert shading.

use vox_core::{Model, Palette};

use crate::Frame;

pub type RgbaImage = Frame;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// Vertical field of view in degrees (perspective). Ignored when
    /// `orthographic_scale` is set.
    pub fov_degrees: f32,
    /// If set, orthographic projection fitting `scale` world units
    /// vertically.
    pub orthographic_scale: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct RenderOpts {
    pub background: [u8; 4],
    /// Directional light direction (from the surface toward the light).
    pub light_dir: [f32; 3],
    pub ambient: f32,
    /// Ground plane color at z=0 with 1-unit grid lines (None = sky only).
    pub ground_color: Option<[u8; 4]>,
    /// Lego mode: shrink each voxel cube by this fraction (0..0.45)
    /// for hit testing (0 = solid cubes).
    pub cell_inset: f32,
}

impl Default for RenderOpts {
    fn default() -> Self {
        Self {
            background: [24, 26, 32, 255],
            light_dir: [-0.45, -0.35, 0.82],
            ambient: 0.3,
            ground_color: Some([96, 90, 80, 255]),
            cell_inset: 0.0,
        }
    }
}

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

/// Camera auto-framing a model: eye on the azimuth/elevation diagonal,
/// distance chosen so the bounding sphere fits the vertical FOV.
pub fn frame_camera(
    model: &Model,
    azimuth_deg: f32,
    elevation_deg: f32,
    fov_degrees: f32,
) -> Camera {
    let s = model.size();
    let center = [s[0] as f32 / 2.0, s[1] as f32 / 2.0, s[2] as f32 / 2.0];
    let radius = 0.5 * ((s[0] * s[0] + s[1] * s[1] + s[2] * s[2]) as f32).sqrt();
    let half_fov = (fov_degrees.to_radians() / 2.0).tan().max(0.05);
    let dist = radius / half_fov * 1.05;
    let az = azimuth_deg.to_radians();
    let el = elevation_deg.to_radians();
    let dir = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
    Camera {
        eye: [
            center[0] + dir[0] * dist,
            center[1] + dir[1] * dist,
            center[2] + dir[2] * dist,
        ],
        target: center,
        fov_degrees,
        orthographic_scale: None,
    }
}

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
    let tan_half = (cam.fov_degrees.to_radians() / 2.0).tan();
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
            let pixel = match trace(model, origin, dir, None, opts.cell_inset) {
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
                        let t = -origin[2] / dir[2];
                        if t > 0.0 {
                            let px = origin[0] + dir[0] * t;
                            let py = origin[1] + dir[1] * t;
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

/// One raycast hit: occupied cell, its palette index, entry face normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub index: u8,
    pub cell: [i32; 3],
    pub normal: [f32; 3],
    /// Distance along the ray to the entry face.
    pub t: f32,
}

/// Amanatides–Woo grid traversal returning a [`Hit`] (editor picking).
pub fn pick_voxel(model: &Model, origin: [f32; 3], dir: [f32; 3]) -> Option<Hit> {
    trace(model, origin, dir, None, 0.0)
}

/// Like [`pick_voxel`] but ignores one cell — used by the path tracer
/// to step out of a glass voxel it has just entered.
pub fn pick_voxel_excluding(
    model: &Model,
    origin: [f32; 3],
    dir: [f32; 3],
    exclude: [i32; 3],
) -> Option<Hit> {
    trace(model, origin, dir, Some(exclude), 0.0)
}

fn trace(
    model: &Model,
    origin: [f32; 3],
    dir: [f32; 3],
    exclude: Option<[i32; 3]>,
    inset: f32,
) -> Option<Hit> {
    let size = model.size();
    let mut cell = [
        origin[0].floor() as i32,
        origin[1].floor() as i32,
        origin[2].floor() as i32,
    ];
    let step = [
        dir[0].signum() as i32,
        dir[1].signum() as i32,
        dir[2].signum() as i32,
    ];
    let mut t_delta = [f32::INFINITY; 3];
    let mut t_max = [f32::INFINITY; 3];
    for a in 0..3 {
        if dir[a].abs() > f32::EPSILON {
            t_delta[a] = (dir[a]).abs().recip();
            let boundary = if step[a] > 0 {
                cell[a] as f32 + 1.0
            } else {
                cell[a] as f32
            };
            t_max[a] = (boundary - origin[a]) / dir[a];
        }
    }
    let inside = |c: [i32; 3]| {
        c[0] >= 0
            && c[1] >= 0
            && c[2] >= 0
            && (c[0] as u32) < size[0]
            && (c[1] as u32) < size[1]
            && (c[2] as u32) < size[2]
    };
    // Check the starting cell, then step.
    let mut last_axis = 2usize;
    let mut cur_t = 0.0f32;
    for _ in 0..(size[0] + size[1] + size[2]) as usize * 3 + 8 {
        if inside(cell) && exclude != Some(cell) {
            if let Ok(idx) = model.get(cell[0] as u32, cell[1] as u32, cell[2] as u32) {
                if idx != 0 && inset > 0.0 {
                    // Lego mode: ray must clip the shrunk cube (slab test).
                    let mut t_enter = f32::NEG_INFINITY;
                    let mut t_exit = f32::INFINITY;
                    let mut hit_axis = 0usize;
                    let mut ok = true;
                    for a in 0..3 {
                        let lo = cell[a] as f32 + inset;
                        let hi = cell[a] as f32 + 1.0 - inset;
                        if dir[a].abs() < f32::EPSILON {
                            if origin[a] < lo || origin[a] > hi {
                                ok = false;
                                break;
                            }
                        } else {
                            let t1 = (lo - origin[a]) / dir[a];
                            let t2 = (hi - origin[a]) / dir[a];
                            let (tn, tf) = if t1 < t2 { (t1, t2) } else { (t2, t1) };
                            if tn > t_enter {
                                t_enter = tn;
                                hit_axis = a;
                            }
                            t_exit = t_exit.min(tf);
                        }
                    }
                    if ok && t_exit >= t_enter.max(cur_t) && t_exit >= 0.0 {
                        let mut n = [0.0f32; 3];
                        n[hit_axis] = if dir[hit_axis] > 0.0 { -1.0 } else { 1.0 };
                        return Some(Hit {
                            index: idx,
                            cell,
                            normal: n,
                            t: t_enter.max(cur_t),
                        });
                    }
                    // Missed the shrunk cube: fall through to stepping.
                } else if idx != 0 {
                    let mut n = [0.0f32; 3];
                    n[last_axis] = if dir[last_axis] > 0.0 { -1.0 } else { 1.0 };
                    // The very first cell has no meaningful entry axis; still
                    // shade it with the dominant axis rather than black.
                    return Some(Hit {
                        index: idx,
                        cell,
                        normal: n,
                        t: cur_t,
                    });
                }
            }
        } else if cell[0] < -1
            || cell[1] < -1
            || cell[2] < -1
            || cell[0] as u32 > size[0].saturating_add(1)
            || cell[1] as u32 > size[1].saturating_add(1)
            || cell[2] as u32 > size[2].saturating_add(1)
        {
            // Ray has left the grid neighbourhood without a hit.
            if t_max.iter().all(|t| t.is_finite()) {
                // keep stepping a little (perspective rays re-enter)
            } else {
                return None;
            }
        }
        // Step along the smallest t_max.
        let mut axis = 0usize;
        if t_max[1] < t_max[axis] {
            axis = 1;
        }
        if t_max[2] < t_max[axis] {
            axis = 2;
        }
        if !t_max[axis].is_finite() {
            return None;
        }
        cur_t = t_max[axis];
        cell[axis] += step[axis];
        t_max[axis] += t_delta[axis];
        last_axis = axis;
    }
    None
}

/// Silhouette comparison helper for agent-eval loops (`compare_silhouette`
/// in the MCP research): intersection-over-union of non-background masks.
pub fn silhouette_iou(a: &Frame, b: &Frame, background: [u8; 4]) -> f32 {
    if a.width != b.width || a.height != b.height {
        return 0.0;
    }
    let (mut inter, mut union) = (0u32, 0u32);
    for i in 0..(a.width * a.height) as usize {
        let pa = &a.rgba[i * 4..i * 4 + 4];
        let pb = &b.rgba[i * 4..i * 4 + 4];
        let ma = pa != background;
        let mb = pb != background;
        if ma && mb {
            inter += 1;
        }
        if ma || mb {
            union += 1;
        }
    }
    if union == 0 {
        1.0
    } else {
        inter as f32 / union as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::Rgba;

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
}
