//! 3D viewport: egui-painter projection of voxel faces + screen picking.
//!
//! The painter path (sorted convex polygons) is the Phase 6 viewport;
//! the wgpu backend of eframe only matters as the window renderer here.
//! A GPU meshing pass in `vox-render` replaces this later without
//! changing the surrounding UI contract (same camera/pick helpers).

use egui::{Color32, Pos2, Rect, Stroke};
use vox_core::{Model, Palette};

#[derive(Clone, Copy, Debug)]
pub struct OrbitCamera {
    pub azimuth_deg: f32,
    pub elevation_deg: f32,
    /// target offset in world units (WASDQE pan)
    pub target_offset: [f32; 3],
    /// zoom multiplier on the auto-fit distance
    pub zoom: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            azimuth_deg: 45.0,
            elevation_deg: 35.0,
            target_offset: [0.0; 3],
            zoom: 1.0,
        }
    }
}

pub struct ViewBasis {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub scale: f32,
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

pub fn basis(cam: &OrbitCamera, model: &Model, rect: Rect) -> ViewBasis {
    let s = model.size();
    let center = [s[0] as f32 / 2.0, s[1] as f32 / 2.0, s[2] as f32 / 2.0];
    let target = [
        center[0] + cam.target_offset[0],
        center[1] + cam.target_offset[1],
        center[2] + cam.target_offset[2],
    ];
    let az = cam.azimuth_deg.to_radians();
    let el = cam.elevation_deg.to_radians();
    let eye_dir = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
    let max_dim = s.iter().copied().max().unwrap_or(1) as f32;
    let dist = max_dim * 2.2 / cam.zoom.max(0.05);
    let eye = [
        target[0] + eye_dir[0] * dist,
        target[1] + eye_dir[1] * dist,
        target[2] + eye_dir[2] * dist,
    ];
    let forward = norm(sub(target, eye));
    let up_world = if forward[2].abs() > 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = norm(cross(forward, up_world));
    let up = cross(right, forward);
    let fit = rect.width().min(rect.height()) * 0.82;
    let scale = fit / max_dim.max(1.0) * cam.zoom;
    ViewBasis {
        eye,
        target,
        right,
        up,
        forward,
        scale,
    }
}

/// World point -> screen pos (egui coordinates) + view depth (larger = farther).
pub fn project(b: &ViewBasis, rect: Rect, p: [f32; 3]) -> (Pos2, f32) {
    let d = sub(p, b.target);
    let x = dot(d, b.right) * b.scale;
    let y = dot(d, b.up) * b.scale;
    let depth = dot(d, b.forward);
    (Pos2::new(rect.center().x + x, rect.center().y - y), depth)
}

/// Screen pointer -> world ray (origin, direction) for `vox_render::pick_voxel`.
pub fn ray_for_pointer(b: &ViewBasis, rect: Rect, pointer: Pos2) -> ([f32; 3], [f32; 3]) {
    let ndc_x = (pointer.x - rect.center().x) / (rect.width() / 2.0).max(1.0);
    let ndc_y = (rect.center().y - pointer.y) / (rect.height() / 2.0).max(1.0);
    let tan_half = (50.0f32.to_radians() / 2.0).tan();
    let aspect = rect.width() / rect.height().max(1.0);
    let dir = norm([
        b.forward[0] + b.right[0] * ndc_x * aspect * tan_half + b.up[0] * ndc_y * tan_half,
        b.forward[1] + b.right[1] * ndc_x * aspect * tan_half + b.up[1] * ndc_y * tan_half,
        b.forward[2] + b.right[2] * ndc_x * aspect * tan_half + b.up[2] * ndc_y * tan_half,
    ]);
    (b.eye, dir)
}

const FACES: [([i32; 3], [[i32; 3]; 4]); 6] = [
    ([0, 0, 1], [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]),
    ([0, 0, -1], [[0, 1, 0], [1, 1, 0], [1, 0, 0], [0, 0, 0]]),
    ([1, 0, 0], [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]]),
    ([-1, 0, 0], [[0, 1, 0], [0, 0, 0], [0, 0, 1], [0, 1, 1]]),
    ([0, 1, 0], [[1, 1, 0], [0, 1, 0], [0, 1, 1], [1, 1, 1]]),
    ([0, -1, 0], [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]]),
];

fn neighbor(model: &Model, x: i32, y: i32, z: i32) -> u8 {
    let s = model.size();
    if x < 0 || y < 0 || z < 0 || x as u32 >= s[0] || y as u32 >= s[1] || z as u32 >= s[2] {
        return 0;
    }
    model.get(x as u32, y as u32, z as u32).unwrap_or(0)
}

/// Paint the model faces into `rect` with the painter's algorithm.
/// Returns nothing; drawing happens through `ui.painter()`.
pub fn paint_model(ui: &egui::Ui, rect: Rect, model: &Model, palette: &Palette, cam: &OrbitCamera) {
    let b = basis(cam, model, rect);
    let light = norm([-0.45, -0.35, 0.82]);
    let mut faces: Vec<(f32, [Pos2; 4], Color32)> = Vec::new();
    for v in model.voxels() {
        let (x, y, z) = (v.x as i32, v.y as i32, v.z as i32);
        let base = palette.get(v.index);
        for &(delta, corners) in &FACES {
            if neighbor(model, x + delta[0], y + delta[1], z + delta[2]) != 0 {
                continue;
            }
            let ndl = (delta[0] as f32 * light[0]
                + delta[1] as f32 * light[1]
                + delta[2] as f32 * light[2])
                .max(0.0);
            let f = 0.32 + 0.68 * ndl;
            let shade = |c: u8| (c as f32 * f).round().clamp(0.0, 255.0) as u8;
            let color = Color32::from_rgb(shade(base.r), shade(base.g), shade(base.b));
            let mut pts = [Pos2::ZERO; 4];
            let mut depth = 0.0f32;
            for (i, c) in corners.iter().enumerate() {
                let p = [
                    x as f32 + c[0] as f32,
                    y as f32 + c[1] as f32,
                    z as f32 + c[2] as f32,
                ];
                let (pos, d) = project(&b, rect, p);
                pts[i] = pos;
                depth += d;
            }
            faces.push((depth / 4.0, pts, color));
        }
    }
    faces.sort_by(|a, b2| b2.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let painter = ui.painter_at(rect);
    for (_, pts, color) in faces {
        painter.add(egui::Shape::convex_polygon(
            pts.to_vec(),
            color,
            Stroke::NONE,
        ));
    }
}
