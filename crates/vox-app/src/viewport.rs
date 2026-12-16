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

type Face = (f32, [Pos2; 4], Color32);

fn collect_faces(
    model: &Model,
    palette: &Palette,
    b: &ViewBasis,
    rect: Rect,
    rot: &[[i32; 3]; 3],
    trans: [i32; 3],
    out: &mut Vec<Face>,
) {
    let light = norm([-0.45, -0.35, 0.82]);
    let apply = |p: [f32; 3]| -> [f32; 3] {
        [
            rot[0][0] as f32 * p[0]
                + rot[0][1] as f32 * p[1]
                + rot[0][2] as f32 * p[2]
                + trans[0] as f32,
            rot[1][0] as f32 * p[0]
                + rot[1][1] as f32 * p[1]
                + rot[1][2] as f32 * p[2]
                + trans[1] as f32,
            rot[2][0] as f32 * p[0]
                + rot[2][1] as f32 * p[1]
                + rot[2][2] as f32 * p[2]
                + trans[2] as f32,
        ]
    };
    for v in model.voxels() {
        let (x, y, z) = (v.x as i32, v.y as i32, v.z as i32);
        let base = palette.get(v.index);
        for &(delta, corners) in &FACES {
            if neighbor(model, x + delta[0], y + delta[1], z + delta[2]) != 0 {
                continue;
            }
            let n_world = apply([delta[0] as f32, delta[1] as f32, delta[2] as f32]);
            let n_off = sub(n_world, apply([0.0; 3]));
            let ndl = dot(norm(n_off), light).max(0.0);
            let f = 0.32 + 0.68 * ndl;
            let shade = |c: u8| (c as f32 * f).round().clamp(0.0, 255.0) as u8;
            let color = Color32::from_rgb(shade(base.r), shade(base.g), shade(base.b));
            let mut pts = [Pos2::ZERO; 4];
            let mut depth = 0.0f32;
            for (i, c) in corners.iter().enumerate() {
                let p = apply([
                    x as f32 + c[0] as f32,
                    y as f32 + c[1] as f32,
                    z as f32 + c[2] as f32,
                ]);
                let (pos, d) = project(b, rect, p);
                pts[i] = pos;
                depth += d;
            }
            out.push((depth / 4.0, pts, color));
        }
    }
}

fn draw_faces(ui: &egui::Ui, rect: Rect, mut faces: Vec<Face>) {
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

/// Paint one model (identity transform) into `rect`.
pub fn paint_model(ui: &egui::Ui, rect: Rect, model: &Model, palette: &Palette, cam: &OrbitCamera) {
    let b = basis(cam, model, rect);
    let mut faces = Vec::new();
    collect_faces(
        model,
        palette,
        &b,
        rect,
        &[[1, 0, 0], [0, 1, 0], [0, 0, 1]],
        [0; 3],
        &mut faces,
    );
    draw_faces(ui, rect, faces);
}

/// Paint every shape in the document's scene graph at its frame-0
/// transform. Falls back to the first model when there is no scene.
/// Animation shapes (multiple `_f` entries) paint their first entry.
pub fn paint_scene(
    ui: &egui::Ui,
    rect: Rect,
    doc: &vox_core::Document,
    cam: &OrbitCamera,
    frame: Option<i32>,
) {
    let Some(first) = doc.models.first() else {
        return;
    };
    let Ok(graph) = vox_core::scene::parse_scene(&doc.raw_chunks) else {
        paint_model(ui, rect, first, &doc.palette, cam);
        return;
    };
    if graph.nodes.is_empty() {
        paint_model(ui, rect, first, &doc.palette, cam);
        return;
    }
    let b = scene_basis(cam, rect, doc, &graph);
    // child node id -> (rotation, translation) of its parent transform.
    let mut by_child: std::collections::HashMap<i32, ([[i32; 3]; 3], [i32; 3])> =
        std::collections::HashMap::new();
    for n in &graph.nodes {
        if let vox_core::scene::Node::Transform {
            child_id, frames, ..
        } = n
        {
            let f = frames.first();
            by_child.insert(
                *child_id,
                (
                    f.map(|f| f.rotation)
                        .unwrap_or([[1, 0, 0], [0, 1, 0], [0, 0, 1]]),
                    f.map(|f| f.translation).unwrap_or([0; 3]),
                ),
            );
        }
    }
    let mut faces = Vec::new();
    for n in &graph.nodes {
        if let vox_core::scene::Node::Shape { id, models, .. } = n {
            // Animation entry for the requested frame, else first entry.
            let entry = frame
                .and_then(|f| {
                    models.iter().find(|(_, attrs)| {
                        vox_core::scene::dict_get(attrs, "_f").and_then(|s| s.parse::<i32>().ok())
                            == Some(f)
                    })
                })
                .or_else(|| models.first());
            let Some(&(mid, _)) = entry else {
                continue;
            };
            let Some(model) = doc.models.get(mid as usize) else {
                continue;
            };
            let (rot, trans) = by_child
                .get(id)
                .copied()
                .unwrap_or(([[1, 0, 0], [0, 1, 0], [0, 0, 1]], [0; 3]));
            collect_faces(model, &doc.palette, &b, rect, &rot, trans, &mut faces);
        }
    }
    draw_faces(ui, rect, faces);
}

/// (transform node id, rotation, translation) keyed by child node id.
type ChildTransform = (i32, [[i32; 3]; 3], [i32; 3]);

/// A world-space pick: which object was hit, and where (model-local).
#[allow(dead_code)] // shape_id kept for callers/diagnostics
pub struct SceneHit {
    pub transform_id: i32,
    pub shape_id: i32,
    pub model_id: usize,
    pub local: vox_render::Hit,
}

/// Pick against every scene shape: inverse-transform the world ray
/// into each model's local space (rotation inverse = transpose for
/// signed permutations) and keep the nearest hit.
pub fn pick_scene(
    doc: &vox_core::Document,
    graph: &vox_core::scene::SceneGraph,
    origin: [f32; 3],
    dir: [f32; 3],
    frame: Option<i32>,
) -> Option<SceneHit> {
    let mut by_child: std::collections::HashMap<i32, ChildTransform> =
        std::collections::HashMap::new();
    for n in &graph.nodes {
        if let vox_core::scene::Node::Transform {
            id,
            child_id,
            frames,
            ..
        } = n
        {
            let f = frames.first();
            by_child.insert(
                *child_id,
                (
                    *id,
                    f.map(|f| f.rotation)
                        .unwrap_or([[1, 0, 0], [0, 1, 0], [0, 0, 1]]),
                    f.map(|f| f.translation).unwrap_or([0; 3]),
                ),
            );
        }
    }
    let inv_apply = |rot: &[[i32; 3]; 3], trans: [i32; 3], p: [f32; 3]| -> [f32; 3] {
        let d = [
            p[0] - trans[0] as f32,
            p[1] - trans[1] as f32,
            p[2] - trans[2] as f32,
        ];
        // Transpose multiply (inverse rotation).
        [
            rot[0][0] as f32 * d[0] + rot[1][0] as f32 * d[1] + rot[2][0] as f32 * d[2],
            rot[0][1] as f32 * d[0] + rot[1][1] as f32 * d[1] + rot[2][1] as f32 * d[2],
            rot[0][2] as f32 * d[0] + rot[1][2] as f32 * d[1] + rot[2][2] as f32 * d[2],
        ]
    };
    let inv_dir = |rot: &[[i32; 3]; 3], d: [f32; 3]| -> [f32; 3] {
        [
            rot[0][0] as f32 * d[0] + rot[1][0] as f32 * d[1] + rot[2][0] as f32 * d[2],
            rot[0][1] as f32 * d[0] + rot[1][1] as f32 * d[1] + rot[2][1] as f32 * d[2],
            rot[0][2] as f32 * d[0] + rot[1][2] as f32 * d[1] + rot[2][2] as f32 * d[2],
        ]
    };
    let mut best: Option<(f32, SceneHit)> = None;
    for n in &graph.nodes {
        let vox_core::scene::Node::Shape { id, models, .. } = n else {
            continue;
        };
        let entry = frame
            .and_then(|f| {
                models.iter().find(|(_, attrs)| {
                    vox_core::scene::dict_get(attrs, "_f").and_then(|s| s.parse::<i32>().ok())
                        == Some(f)
                })
            })
            .or_else(|| models.first());
        let Some(&(mid, _)) = entry else { continue };
        let Some(model) = doc.models.get(mid as usize) else {
            continue;
        };
        let (tid, rot, trans) = by_child.get(id).copied().unwrap_or((
            n.id(),
            [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
            [0; 3],
        ));
        let lo = inv_apply(&rot, trans, origin);
        let ld = inv_dir(&rot, dir);
        if let Some(hit) = vox_render::pick_voxel(model, lo, ld) {
            if best.as_ref().map(|(t, _)| hit.t < *t).unwrap_or(true) {
                best = Some((
                    hit.t,
                    SceneHit {
                        transform_id: tid,
                        shape_id: *id,
                        model_id: mid as usize,
                        local: hit,
                    },
                ));
            }
        }
    }
    best.map(|(_, h)| h)
}
