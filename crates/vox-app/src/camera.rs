//! Orbit camera and projection math (shared by painting and picking).

use egui::{Pos2, Rect};
use serde::{Deserialize, Serialize};
use vox_core::Model;

/// Editor camera projection (reference view modes): perspective with
/// FOV, orthographic, or isometric (orthographic at the isometric
/// angles - the Iso preset also snaps azimuth/elevation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjMode {
    #[default]
    Perspective,
    Orthographic,
    Iso,
    /// Free-fly perspective (reference `cam_mode` Free): same
    /// projection math as Perspective; the difference is the
    /// drag vocabulary (span/zoom/focus/rotate keys), which this
    /// editor always enables.
    Free,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct OrbitCamera {
    pub azimuth_deg: f32,
    pub elevation_deg: f32,
    /// target offset in world units (WASDQE pan)
    pub target_offset: [f32; 3],
    /// zoom multiplier on the auto-fit distance
    pub zoom: f32,
    #[serde(default)]
    pub projection: ProjMode,
    /// Perspective field of view in degrees (reference range 30-90
    /// in the editor panel; the parser does not hard-clamp).
    #[serde(default = "default_fov")]
    pub fov_deg: f32,
    /// Camera roll in degrees around the view axis.
    #[serde(default)]
    pub roll_deg: f32,
}

fn default_fov() -> f32 {
    50.0
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            azimuth_deg: 45.0,
            elevation_deg: 35.0,
            target_offset: [0.0; 3],
            zoom: 1.0,
            projection: ProjMode::Perspective,
            fov_deg: default_fov(),
            roll_deg: 0.0,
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
    /// True for perspective projection (project() divides by depth).
    pub perspective: bool,
    /// Perspective half-FOV tangent (unused for orthographic).
    pub tan_half: f32,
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
    let right0 = norm(cross(forward, up_world));
    let up0 = cross(right0, forward);
    // Camera roll rotates the right/up axes around forward.
    let roll = cam.roll_deg.to_radians();
    let (right, up) = if roll.abs() > f32::EPSILON {
        let (sn, cs) = roll.sin_cos();
        (
            norm([
                right0[0] * cs + up0[0] * sn,
                right0[1] * cs + up0[1] * sn,
                right0[2] * cs + up0[2] * sn,
            ]),
            norm([
                -right0[0] * sn + up0[0] * cs,
                -right0[1] * sn + up0[1] * cs,
                -right0[2] * sn + up0[2] * cs,
            ]),
        )
    } else {
        (right0, up0)
    };
    let fit = rect.width().min(rect.height()) * 0.82;
    let scale = fit / max_dim.max(1.0) * cam.zoom;
    ViewBasis {
        eye,
        target,
        right,
        up,
        forward,
        scale,
        perspective: matches!(cam.projection, ProjMode::Perspective | ProjMode::Free),
        tan_half: (cam.fov_deg.clamp(1.0, 179.0).to_radians() / 2.0).tan(),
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
    let depth = dot(d, b.forward);
    if b.perspective {
        // Perspective divide from the eye: focal length in pixels
        // for the vertical FOV, scaled by the fit zoom so the
        // framing matches the orthographic fit at the target depth.
        let e = sub(p, b.eye);
        let zd = dot(e, b.forward).max(0.001);
        let focal = (rect.height() / 2.0) / b.tan_half.max(0.001);
        let x = dot(e, b.right) / zd * focal;
        let y = dot(e, b.up) / zd * focal;
        let _ = d;
        (Pos2::new(rect.center().x + x, rect.center().y - y), depth)
    } else {
        let x = dot(d, b.right) * b.scale;
        let y = dot(d, b.up) * b.scale;
        (Pos2::new(rect.center().x + x, rect.center().y - y), depth)
    }
}

/// Screen pointer -> world ray (origin, direction) for `vox_render::pick_voxel`.
pub fn ray_for_pointer(b: &ViewBasis, rect: Rect, pointer: Pos2) -> ([f32; 3], [f32; 3]) {
    let ndc_x = (pointer.x - rect.center().x) / (rect.width() / 2.0).max(1.0);
    let ndc_y = (rect.center().y - pointer.y) / (rect.height() / 2.0).max(1.0);
    if b.perspective {
        let tan_half = b.tan_half;
        let aspect = rect.width() / rect.height().max(1.0);
        let dir = norm([
            b.forward[0] + b.right[0] * ndc_x * aspect * tan_half + b.up[0] * ndc_y * tan_half,
            b.forward[1] + b.right[1] * ndc_x * aspect * tan_half + b.up[1] * ndc_y * tan_half,
            b.forward[2] + b.right[2] * ndc_x * aspect * tan_half + b.up[2] * ndc_y * tan_half,
        ]);
        (b.eye, dir)
    } else {
        // Orthographic: parallel rays through the pointer plane.
        let scale = b.scale.max(f32::EPSILON);
        let ox = ndc_x * (rect.width() / 2.0) / scale;
        let oy = ndc_y * (rect.height() / 2.0) / scale;
        let origin = [
            b.eye[0] + b.right[0] * ox + b.up[0] * oy,
            b.eye[1] + b.right[1] * ox + b.up[1] * oy,
            b.eye[2] + b.right[2] * ox + b.up[2] * oy,
        ];
        (origin, b.forward)
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 200.0))
    }

    fn model() -> vox_core::Model {
        vox_core::Model::new([10, 10, 10]).unwrap()
    }

    #[test]
    fn ortho_rays_are_parallel_perspective_diverge() {
        let rect = rect();
        let model = model();
        let mut cam = OrbitCamera::default();
        cam.projection = ProjMode::Orthographic;
        let b = basis(&cam, &model, rect);
        let (_, d1) = ray_for_pointer(&b, rect, egui::pos2(20.0, 20.0));
        let (_, d2) = ray_for_pointer(&b, rect, egui::pos2(180.0, 180.0));
        assert_eq!(d1, d2, "orthographic rays must be parallel");
        assert_eq!(d1, b.forward);
        cam.projection = ProjMode::Perspective;
        let b = basis(&cam, &model, rect);
        let (_, d1) = ray_for_pointer(&b, rect, egui::pos2(20.0, 20.0));
        let (_, d2) = ray_for_pointer(&b, rect, egui::pos2(180.0, 180.0));
        assert_ne!(d1, d2, "perspective rays must diverge");
        let (_, dc) = ray_for_pointer(&b, rect, rect.center());
        assert!(
            (dot(dc, b.forward) - 1.0).abs() < 1e-5,
            "center ray = forward"
        );
    }

    #[test]
    fn roll_rotates_up_and_fov_widens_rays() {
        let rect = rect();
        let model = model();
        let base = OrbitCamera::default();
        let b0 = basis(&base, &model, rect);
        let mut rolled = OrbitCamera::default();
        rolled.roll_deg = 90.0;
        let br = basis(&rolled, &model, rect);
        assert!(
            dot(br.up, b0.up).abs() < 0.01,
            "90-degree roll: up perpendicular to original up"
        );
        assert!(
            dot(br.up, b0.right).abs() > 0.99,
            "rolled up aligns with right"
        );
        // Wider FOV -> corner ray more off-axis.
        let mut narrow = OrbitCamera::default();
        narrow.fov_deg = 30.0;
        let mut wide = OrbitCamera::default();
        wide.fov_deg = 90.0;
        let bn = basis(&narrow, &model, rect);
        let bw = basis(&wide, &model, rect);
        let (_, dn) = ray_for_pointer(&bn, rect, egui::pos2(199.0, 199.0));
        let (_, dw) = ray_for_pointer(&bw, rect, egui::pos2(199.0, 199.0));
        assert!(
            dot(dw, bw.forward) < dot(dn, bn.forward),
            "wide FOV bends corner ray more"
        );
    }
    #[test]
    fn free_projection_matches_perspective() {
        let rect = rect();
        let model = model();
        let mut persp = OrbitCamera::default();
        persp.projection = ProjMode::Perspective;
        let mut free = persp;
        free.projection = ProjMode::Free;
        let bp = basis(&persp, &model, rect);
        let bf = basis(&free, &model, rect);
        assert_eq!(bp.forward, bf.forward);
        assert_eq!(bp.up, bf.up);
        let (_, dp) = ray_for_pointer(&bp, rect, egui::pos2(20.0, 180.0));
        let (_, df) = ray_for_pointer(&bf, rect, egui::pos2(20.0, 180.0));
        assert_eq!(dp, df, "Free uses perspective ray divergence");
        let mut iso = persp;
        iso.projection = ProjMode::Iso;
        let bi = basis(&iso, &model, rect);
        let (_, di) = ray_for_pointer(&bi, rect, egui::pos2(20.0, 180.0));
        assert_eq!(di, bi.forward, "Iso rays stay parallel");
    }
}
