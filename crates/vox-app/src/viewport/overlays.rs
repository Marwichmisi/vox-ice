//! Viewport overlays: ground grid, frame box, axes/view-cube and
//! ruler (extracted from viewport.rs; behaviour unchanged).

use super::*;

/// Grid lines on the z=0 plane + first-model frame box (local coords).
pub(super) fn draw_overlays(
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
        let gc = popts.grid_color;
        let col = Color32::from_rgba_unmultiplied(gc[0], gc[1], gc[2], gc[3]);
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
        let fc = popts.frame_color;
        let col = Color32::from_rgba_unmultiplied(fc[0], fc[1], fc[2], fc[3]);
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
        draw_axes_lines(&painter, rect, b);
    }
    if popts.view_cube {
        draw_view_cube(&painter, rect, b);
    }
    if popts.ruler {
        draw_ruler(&painter, rect, b, model_size);
    }
}

/// Three world-axis direction lines at the top-left corner.
fn draw_axes_lines(painter: &egui::Painter, rect: Rect, b: &ViewBasis) {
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

/// Orientation cube (view cube) at the viewport top-right:
/// world-aligned cube projected through the camera basis, visible
/// faces shaded by the key light, X/Y/Z labels at the axis tips.
fn draw_view_cube(painter: &egui::Painter, rect: Rect, b: &ViewBasis) {
    let ctr = egui::pos2(rect.right() - 42.0, rect.top() + 42.0);
    let (center, _) = project(b, rect, b.target);
    // Screen-space direction (unit) of each world axis.
    let mut dirs = [egui::Vec2::ZERO; 3];
    for axis in 0..3 {
        let mut tip = b.target;
        tip[axis] += 10.0;
        let (p1, _) = project(b, rect, tip);
        let d = p1 - center;
        let len = d.length();
        dirs[axis] = if len > 0.01 {
            d / len
        } else {
            egui::Vec2::ZERO
        };
    }
    let s = 15.0f32;
    let corner = |sx: f32, sy: f32, sz: f32| -> egui::Pos2 {
        ctr + dirs[0] * (sx * s) + dirs[1] * (sy * s) + dirs[2] * (sz * s)
    };
    let faces: [[[f32; 3]; 4]; 6] = [
        // +X, -X, +Y, -Y, +Z, -Z (outward normals)
        [
            [1.0, -1.0, -1.0],
            [1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [1.0, -1.0, 1.0],
        ],
        [
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, -1.0],
        ],
        [
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ],
        [
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, -1.0],
        ],
        [
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, -1.0, 1.0],
        ],
        [
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [1.0, 1.0, -1.0],
        ],
    ];
    let normals = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let light = norm([-0.45, -0.35, 0.82]);
    let mut visible: Vec<(usize, f32)> = Vec::new();
    for (i, n) in normals.iter().enumerate() {
        let facing = dot(*n, b.forward);
        if facing < 0.0 {
            visible.push((i, facing));
        }
    }
    // Far faces first (more positive facing = farther from camera).
    visible.sort_by(|a, b2| b2.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    for (i, _) in visible {
        let n = normals[i];
        let ndl = dot(n, light).max(0.0);
        let f = 0.35 + 0.65 * ndl;
        let base = [150.0f32, 155.0, 168.0];
        let color = Color32::from_rgb(
            (base[0] * f) as u8,
            (base[1] * f) as u8,
            (base[2] * f) as u8,
        );
        let pts: Vec<egui::Pos2> = faces[i].iter().map(|c| corner(c[0], c[1], c[2])).collect();
        painter.add(egui::Shape::convex_polygon(
            pts,
            color,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(40, 42, 52, 220)),
        ));
    }
    // Axis labels at the positive tips.
    let labels = [
        ("X", Color32::from_rgb(196, 90, 46)),
        ("Y", Color32::from_rgb(217, 142, 50)),
        ("Z", Color32::from_rgb(84, 130, 140)),
    ];
    for (axis, (text, col)) in labels.iter().enumerate() {
        let end = ctr + dirs[axis] * (s + 9.0);
        painter.text(
            end,
            egui::Align2::CENTER_CENTER,
            *text,
            egui::FontId::proportional(11.0),
            *col,
        );
    }
}

/// World-unit rulers: X ticks along the bottom edge, Z ticks along
/// the left edge, labels every fourth tick.
fn draw_ruler(painter: &egui::Painter, rect: Rect, b: &ViewBasis, model_size: [u32; 3]) {
    let col = Color32::from_rgba_unmultiplied(185, 172, 150, 190);
    let font = egui::FontId::proportional(10.0);
    let step = if model_size[0].max(model_size[2]) <= 32 {
        1
    } else {
        8
    };
    for (x, labeled) in ruler_ticks(model_size[0], step) {
        let (p, _) = project(b, rect, [x as f32, 0.0, 0.0]);
        if p.x >= rect.left() && p.x <= rect.right() {
            painter.add(egui::Shape::line_segment(
                [
                    egui::pos2(p.x, rect.bottom() - 7.0),
                    egui::pos2(p.x, rect.bottom()),
                ],
                Stroke::new(1.0, col),
            ));
            if labeled {
                painter.text(
                    egui::pos2(p.x, rect.bottom() - 12.0),
                    egui::Align2::CENTER_CENTER,
                    x.to_string(),
                    font.clone(),
                    col,
                );
            }
        }
    }
    for (z, labeled) in ruler_ticks(model_size[2], step) {
        let (p, _) = project(b, rect, [0.0, 0.0, z as f32]);
        if p.y >= rect.top() && p.y <= rect.bottom() {
            painter.add(egui::Shape::line_segment(
                [
                    egui::pos2(rect.left(), p.y),
                    egui::pos2(rect.left() + 7.0, p.y),
                ],
                Stroke::new(1.0, col),
            ));
            if labeled {
                painter.text(
                    egui::pos2(rect.left() + 12.0, p.y),
                    egui::Align2::CENTER_CENTER,
                    z.to_string(),
                    font.clone(),
                    col,
                );
            }
        }
    }
}

/// Pure ruler tick computation: `(value, labeled)` every `step`
/// world units, labeled every fourth tick and at the far end.
fn ruler_ticks(max: u32, step: u32) -> Vec<(u32, bool)> {
    let mut out = Vec::new();
    let mut v = 0u32;
    let mut i = 0u32;
    loop {
        out.push((v, i.is_multiple_of(4) || v == max));
        if v >= max {
            break;
        }
        v = (v + step).min(max);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::ruler_ticks;

    #[test]
    fn ruler_ticks_label_every_fourth_and_end() {
        let t = ruler_ticks(10, 1);
        assert_eq!(t.len(), 11);
        assert_eq!(t[0], (0, true));
        assert_eq!(t[1], (1, false));
        assert_eq!(t[4], (4, true));
        assert_eq!(t[10], (10, true));
        let coarse = ruler_ticks(20, 8);
        assert_eq!(coarse, vec![(0, true), (8, false), (16, false), (20, true)]);
        assert_eq!(ruler_ticks(0, 1), vec![(0, true)]);
    }
}
