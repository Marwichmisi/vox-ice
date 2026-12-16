//! Orbit camera and projection math (shared by painting and picking).

use egui::{Pos2, Rect};
use vox_core::Model;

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

pub(crate) fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(crate) fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt();
    if l > 0.0 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn basis_for(cam: &OrbitCamera, rect: Rect, center: [f32; 3], max_dim: f32) -> ViewBasis {
    let target = [
        center[0] + cam.target_offset[0],
        center[1] + cam.target_offset[1],
        center[2] + cam.target_offset[2],
    ];
    let az = cam.azimuth_deg.to_radians();
    let el = cam.elevation_deg.to_radians();
    let eye_dir = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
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

pub fn basis(cam: &OrbitCamera, model: &Model, rect: Rect) -> ViewBasis {
    let s = model.size();
    let center = [s[0] as f32 / 2.0, s[1] as f32 / 2.0, s[2] as f32 / 2.0];
    let max_dim = s.iter().copied().max().unwrap_or(1) as f32;
    basis_for(cam, rect, center, max_dim)
}

/// Scene-aware basis: frames the union bounding box of every shape
/// model placed by its parent transform (rotation + translation).
pub fn scene_basis(
    cam: &OrbitCamera,
    rect: Rect,
    doc: &vox_core::Document,
    graph: &vox_core::scene::SceneGraph,
) -> ViewBasis {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let mut any = false;
    for n in &graph.nodes {
        let vox_core::scene::Node::Shape { models, .. } = n else {
            continue;
        };
        let Some(&(mid, _)) = models.first() else {
            continue;
        };
        let Some(model) = doc.models.get(mid as usize) else {
            continue;
        };
        // Parent transform (direct) if any.
        let mut rot = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
        let mut trans = [0f32; 3];
        for m in &graph.nodes {
            if let vox_core::scene::Node::Transform {
                child_id, frames, ..
            } = m
            {
                if *child_id == n.id() {
                    if let Some(f) = frames.first() {
                        rot = f.rotation;
                        trans = [
                            f.translation[0] as f32,
                            f.translation[1] as f32,
                            f.translation[2] as f32,
                        ];
                    }
                }
            }
        }
        let s = model.size();
        for corner in [[0.0, 0.0, 0.0], [s[0] as f32, s[1] as f32, s[2] as f32]] {
            let p = [
                rot[0][0] as f32 * corner[0]
                    + rot[0][1] as f32 * corner[1]
                    + rot[0][2] as f32 * corner[2]
                    + trans[0],
                rot[1][0] as f32 * corner[0]
                    + rot[1][1] as f32 * corner[1]
                    + rot[1][2] as f32 * corner[2]
                    + trans[1],
                rot[2][0] as f32 * corner[0]
                    + rot[2][1] as f32 * corner[1]
                    + rot[2][2] as f32 * corner[2]
                    + trans[2],
            ];
            any = true;
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        // Rotations permute axes: also consider all 8 corners for correctness.
        for mask in 0..8u32 {
            let corner = [
                if mask & 1 != 0 { s[0] as f32 } else { 0.0 },
                if mask & 2 != 0 { s[1] as f32 } else { 0.0 },
                if mask & 4 != 0 { s[2] as f32 } else { 0.0 },
            ];
            let p = [
                rot[0][0] as f32 * corner[0]
                    + rot[0][1] as f32 * corner[1]
                    + rot[0][2] as f32 * corner[2]
                    + trans[0],
                rot[1][0] as f32 * corner[0]
                    + rot[1][1] as f32 * corner[1]
                    + rot[1][2] as f32 * corner[2]
                    + trans[1],
                rot[2][0] as f32 * corner[0]
                    + rot[2][1] as f32 * corner[1]
                    + rot[2][2] as f32 * corner[2]
                    + trans[2],
            ];
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
    }
    if any {
        let center = [
            (lo[0] + hi[0]) / 2.0,
            (lo[1] + hi[1]) / 2.0,
            (lo[2] + hi[2]) / 2.0,
        ];
        let max_dim = (hi[0] - lo[0])
            .max(hi[1] - lo[1])
            .max(hi[2] - lo[2])
            .max(1.0);
        basis_for(cam, rect, center, max_dim)
    } else {
        basis_for(cam, rect, [0.0; 3], 1.0)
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
