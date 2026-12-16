//! 3D viewport: egui-painter projection of voxel faces + screen picking.
//!
//! The painter path (sorted convex polygons) is the Phase 6 viewport;
//! the wgpu backend of eframe only matters as the window renderer here.
//! A GPU meshing pass in `vox-render` replaces this later without
//! changing the surrounding UI contract (same camera/pick helpers).

use egui::{Color32, Pos2, Rect, Stroke};
use vox_core::{Model, Palette};

use crate::camera::{basis, dot, norm, project, scene_basis, sub, OrbitCamera, ViewBasis};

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

/// Display toggles (editor Display panel parity).
#[derive(Clone, Debug)]
pub struct PaintOpts {
    pub edges: bool,
    pub wireframe: bool,
    pub constant_shading: bool,
    pub grid: bool,
    pub frame: bool,
    pub axes: bool,
    /// Paint non-selected scene objects behind the active model.
    pub bg_objects: bool,
    /// Faces facing away from the key light are shadowed by
    /// neighbouring voxels (simple occlusion, editor preview).
    pub shadow: bool,
    /// Per-face ambient occlusion from same-face neighbours.
    pub ao: bool,
    /// Distance fade toward the background at the viewport edge.
    pub fade: bool,
    /// Model index treated as the active (foreground) model.
    pub active_model: usize,
    /// Current voxel selection, highlighted on the active model.
    pub selection: Option<std::collections::HashSet<(u8, u8, u8)>>,
}

impl Default for PaintOpts {
    fn default() -> Self {
        Self {
            edges: true,
            wireframe: false,
            constant_shading: false,
            grid: true,
            frame: false,
            axes: true,
            bg_objects: true,
            shadow: false,
            ao: false,
            fade: false,
            active_model: 0,
            selection: None,
        }
    }
}

/// Per-shape paint context (rotation, translation, display options).
struct FaceCtx<'a> {
    rot: &'a [[i32; 3]; 3],
    trans: [i32; 3],
    popts: &'a PaintOpts,
    /// Brightness multiplier (background objects are dimmed).
    dim: f32,
    /// Whether this shape is the active model (selection highlight).
    highlight_sel: bool,
}

fn collect_faces(
    model: &Model,
    palette: &Palette,
    b: &ViewBasis,
    rect: Rect,
    ctx: &FaceCtx<'_>,
    out: &mut Vec<Face>,
) {
    let rot = ctx.rot;
    let trans = ctx.trans;
    let popts = ctx.popts;
    let light = norm([-0.45, -0.35, 0.82]);
    // Light direction in model-local space (rot is the local->world
    // rotation; local = R^T * world for integer rotations).
    let light_local = norm([
        rot[0][0] as f32 * light[0] + rot[1][0] as f32 * light[1] + rot[2][0] as f32 * light[2],
        rot[0][1] as f32 * light[0] + rot[1][1] as f32 * light[1] + rot[2][1] as f32 * light[2],
        rot[0][2] as f32 * light[0] + rot[1][2] as f32 * light[1] + rot[2][2] as f32 * light[2],
    ]);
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
            let mut f = if popts.constant_shading {
                1.0
            } else {
                0.32 + 0.68 * ndl
            };
            if popts.ao {
                // Ambient occlusion: occupied neighbours around the
                // voxel (excluding the culled outward neighbour)
                // darken the face.
                let mut occ = 0;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            if (dx, dy, dz) == (0, 0, 0) || [dx, dy, dz] == delta {
                                continue;
                            }
                            if neighbor(model, x + dx, y + dy, z + dz) != 0 {
                                occ += 1;
                            }
                        }
                    }
                }
                f *= (1.0 - 0.07 * occ as f32).max(0.35);
            }
            if popts.shadow {
                // March from the face toward the light in voxel
                // space; any occupied voxel in the way shadows it.
                let origin = [
                    x as f32 + 0.5 + delta[0] as f32 * 0.5,
                    y as f32 + 0.5 + delta[1] as f32 * 0.5,
                    z as f32 + 0.5 + delta[2] as f32 * 0.5,
                ];
                let mut t = 1.5f32;
                let mut shadowed = false;
                while t <= 24.0 {
                    let p = [
                        origin[0] + light_local[0] * t,
                        origin[1] + light_local[1] * t,
                        origin[2] + light_local[2] * t,
                    ];
                    let (gx, gy, gz) = (
                        p[0].floor() as i32,
                        p[1].floor() as i32,
                        p[2].floor() as i32,
                    );
                    if (gx, gy, gz) != (x, y, z) && neighbor(model, gx, gy, gz) != 0 {
                        shadowed = true;
                        break;
                    }
                    t += 0.5;
                }
                if shadowed {
                    f *= 0.45;
                }
            }
            f *= ctx.dim;
            let shade = |c: u8| (c as f32 * f).round().clamp(0.0, 255.0) as u8;
            let mut color = Color32::from_rgb(shade(base.r), shade(base.g), shade(base.b));
            if ctx.highlight_sel {
                if let Some(sel) = &popts.selection {
                    if sel.contains(&(x as u8, y as u8, z as u8)) {
                        let hl = Color32::from_rgb(255, 220, 120);
                        color = Color32::from_rgb(
                            ((color.r() as u16 + hl.r() as u16) / 2) as u8,
                            ((color.g() as u16 + hl.g() as u16) / 2) as u8,
                            ((color.b() as u16 + hl.b() as u16) / 2) as u8,
                        );
                    }
                }
            }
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

fn draw_faces(ui: &egui::Ui, rect: Rect, mut faces: Vec<Face>, popts: &PaintOpts) {
    faces.sort_by(|a, b2| b2.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let painter = ui.painter_at(rect);
    // Distance fade: far faces blend toward the background tone.
    let fade_range = if popts.fade && !faces.is_empty() {
        let min_d = faces.iter().map(|f| f.0).fold(f32::INFINITY, f32::min);
        let max_d = faces.iter().map(|f| f.0).fold(f32::NEG_INFINITY, f32::max);
        Some((min_d, max_d))
    } else {
        None
    };
    for (depth, pts, color) in faces {
        let color = if let Some((min_d, max_d)) = fade_range {
            let t = if max_d > min_d {
                ((depth - min_d) / (max_d - min_d)).clamp(0.0, 1.0) * 0.55
            } else {
                0.0
            };
            let bg = Color32::from_rgb(26, 28, 36);
            Color32::from_rgb(
                (color.r() as f32 * (1.0 - t) + bg.r() as f32 * t) as u8,
                (color.g() as f32 * (1.0 - t) + bg.g() as f32 * t) as u8,
                (color.b() as f32 * (1.0 - t) + bg.b() as f32 * t) as u8,
            )
        } else {
            color
        };
        if popts.wireframe {
            painter.add(egui::Shape::convex_polygon(
                pts.to_vec(),
                Color32::TRANSPARENT,
                Stroke::new(1.0, color),
            ));
        } else if popts.edges {
            let dark = Color32::from_rgb(
                (color.r() as u32 * 2 / 5) as u8,
                (color.g() as u32 * 2 / 5) as u8,
                (color.b() as u32 * 2 / 5) as u8,
            );
            painter.add(egui::Shape::convex_polygon(
                pts.to_vec(),
                color,
                Stroke::new(1.0, dark),
            ));
        } else {
            painter.add(egui::Shape::convex_polygon(
                pts.to_vec(),
                color,
                Stroke::NONE,
            ));
        }
    }
}

/// Grid lines on the z=0 plane + first-model frame box (local coords).
fn draw_overlays(
    ui: &egui::Ui,
    rect: Rect,
    b: &ViewBasis,
    model_size: [u32; 3],
    popts: &PaintOpts,
) {
    let painter = ui.painter_at(rect);
    let line = |p1: [f32; 3], p2: [f32; 3], col: Color32| {
        let (a, _) = project(b, rect, p1);
        let (c, _) = project(b, rect, p2);
        painter.add(egui::Shape::line_segment([a, c], Stroke::new(1.0, col)));
    };
    if popts.grid {
        let col = Color32::from_rgba_unmultiplied(130, 118, 100, 110);
        let step_x = (model_size[0] / 16).max(1);
        let step_y = (model_size[1] / 16).max(1);
        let mut x = 0;
        while x <= model_size[0] {
            line(
                [x as f32, 0.0, 0.0],
                [x as f32, model_size[1] as f32, 0.0],
                col,
            );
            x += step_x;
        }
        let mut y = 0;
        while y <= model_size[1] {
            line(
                [0.0, y as f32, 0.0],
                [model_size[0] as f32, y as f32, 0.0],
                col,
            );
            y += step_y;
        }
    }
    if popts.frame {
        let col = Color32::from_rgba_unmultiplied(196, 90, 46, 200);
        let (sx, sy, sz) = (
            model_size[0] as f32,
            model_size[1] as f32,
            model_size[2] as f32,
        );
        for (a, c) in [
            ([0.0, 0.0, 0.0], [sx, 0.0, 0.0]),
            ([sx, 0.0, 0.0], [sx, sy, 0.0]),
            ([sx, sy, 0.0], [0.0, sy, 0.0]),
            ([0.0, sy, 0.0], [0.0, 0.0, 0.0]),
            ([0.0, 0.0, sz], [sx, 0.0, sz]),
            ([sx, 0.0, sz], [sx, sy, sz]),
            ([sx, sy, sz], [0.0, sy, sz]),
            ([0.0, sy, sz], [0.0, 0.0, sz]),
            ([0.0, 0.0, 0.0], [0.0, 0.0, sz]),
            ([sx, 0.0, 0.0], [sx, 0.0, sz]),
            ([sx, sy, 0.0], [sx, sy, sz]),
            ([0.0, sy, 0.0], [0.0, sy, sz]),
        ] {
            line(a, c, col);
        }
    }
    if popts.axes {
        let origin = rect.left_top() + egui::vec2(34.0, 34.0);
        let (center, _) = project(b, rect, b.target);
        let cols = [
            Color32::from_rgb(196, 90, 46),
            Color32::from_rgb(217, 142, 50),
            Color32::from_rgb(84, 130, 140),
        ];
        for (axis, col) in cols.iter().enumerate() {
            let mut tip = b.target;
            tip[axis] += 10.0;
            let (p1, _) = project(b, rect, tip);
            let d = p1 - center;
            let len = d.length();
            let end = if len > 0.01 {
                origin + d / len * 26.0
            } else {
                origin
            };
            painter.add(egui::Shape::line_segment(
                [origin, end],
                Stroke::new(2.0, *col),
            ));
        }
    }
}

/// Paint one model (identity transform) into `rect`.
pub fn paint_model(
    ui: &egui::Ui,
    rect: Rect,
    model: &Model,
    palette: &Palette,
    cam: &OrbitCamera,
    popts: &PaintOpts,
) {
    let b = basis(cam, model, rect);
    let mut faces = Vec::new();
    collect_faces(
        model,
        palette,
        &b,
        rect,
        &FaceCtx {
            rot: &[[1, 0, 0], [0, 1, 0], [0, 0, 1]],
            trans: [0; 3],
            popts,
            dim: 1.0,
            highlight_sel: popts.active_model == 0,
        },
        &mut faces,
    );
    draw_faces(ui, rect, faces, popts);
    draw_overlays(ui, rect, &b, model.size(), popts);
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
    popts: &PaintOpts,
) {
    let Some(first) = doc.models.first() else {
        return;
    };
    let Ok(graph) = vox_core::scene::parse_scene(&doc.raw_chunks) else {
        paint_model(ui, rect, first, &doc.palette, cam, popts);
        return;
    };
    if graph.nodes.is_empty() {
        paint_model(ui, rect, first, &doc.palette, cam, popts);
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
            let is_active = mid as usize == popts.active_model;
            if !popts.bg_objects && !is_active {
                continue;
            }
            collect_faces(
                model,
                &doc.palette,
                &b,
                rect,
                &FaceCtx {
                    rot: &rot,
                    trans,
                    popts,
                    dim: if is_active { 1.0 } else { 0.55 },
                    highlight_sel: is_active,
                },
                &mut faces,
            );
        }
    }
    draw_faces(ui, rect, faces, popts);
    draw_overlays(ui, rect, &b, first.size(), popts);
}
