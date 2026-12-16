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
