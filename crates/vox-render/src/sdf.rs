//! SDF shape rendering (Sphere / Cylinder voxel shapes) by sphere
//! tracing over a local union-of-primitives field.
//!
//! Each occupied voxel becomes a sphere (Sphere mode) or a vertical
//! capsule segment (Cylinder mode); the field is evaluated over the
//! 3×3×3 neighbourhood of the current cell for speed. Clay mode is
//! the reference trilinear corner-bit isosurface (iso 0.5, REA
//! report 14 §2): DDA over cells (≤6144), Catmull-Rom cubic along
//! the ray + extremum bracketing + 10 bisections, analytic
//! trilinear-gradient normals. `_cell` does not affect clay.

use vox_core::{Model, Palette};

use crate::raycast::{Camera, RenderOpts};
use crate::Frame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdfShape {
    Sphere,
    Cylinder,
    /// Trilinear corner-bit isosurface (reference clay, report 14).
    Clay,
}

/// Reference sphere/cylinder radius: `0.25 + 0.24990001·cell`
/// (`cell_sq` uniform, REA report 14 §2.4; cell∈[0,1], default 1).
fn prim_radius(cell: f32) -> f32 {
    0.25 + 0.24990001 * cell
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
                let r = prim_radius(radius_scale);
                let d = match shape {
                    SdfShape::Sphere | SdfShape::Clay => {
                        let center = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                        let w = sub(p, center);
                        dot(w, w).sqrt() - r
                    }
                    SdfShape::Cylinder => {
                        let zc = p[2].clamp(z as f32, z as f32 + 1.0);
                        let q = [x as f32 + 0.5, y as f32 + 0.5, zc];
                        let w = sub(p, q);
                        dot(w, w).sqrt() - r
                    }
                };
                if d < best.0 {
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

/// Corner offsets in reference bit order: bit k = dx + 2·dy + 4·dz.
const CORNERS: [[i32; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];

fn cell_mask(model: &Model, cell: [i32; 3]) -> u8 {
    let size = model.size();
    // Reference mask texture is generated only for interior cells
    // 0..size-2 per axis (FUN_140081680); other cells read as air.
    for a in 0..3 {
        if size[a] < 2 || cell[a] < 0 || cell[a] as u32 > size[a] - 2 {
            return 0;
        }
    }
    let mut mask = 0u8;
    for (k, c) in CORNERS.iter().enumerate() {
        let p = [cell[0] + c[0], cell[1] + c[1], cell[2] + c[2]];
        if p.iter().zip(size).all(|(&v, m)| v >= 0 && (v as u32) < m)
            && model
                .get(p[0] as u32, p[1] as u32, p[2] as u32)
                .unwrap_or(0)
                != 0
        {
            mask |= 1 << k;
        }
    }
    mask
}

fn bits_of(mask: u8) -> [f32; 8] {
    let mut v = [0.0f32; 8];
    for (k, slot) in v.iter_mut().enumerate() {
        *slot = if mask & (1 << k) != 0 { 1.0 } else { 0.0 };
    }
    v
}

fn trilinear(v: &[f32; 8], p: [f32; 3]) -> f32 {
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(
        mix(mix(v[0], v[1], p[0]), mix(v[2], v[3], p[0]), p[1]),
        mix(mix(v[4], v[5], p[0]), mix(v[6], v[7], p[0]), p[1]),
        p[2],
    )
}

fn trilinear_grad(v: &[f32; 8], p: [f32; 3]) -> [f32; 3] {
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x0 = mix(mix(v[0], v[2], p[1]), mix(v[4], v[6], p[1]), p[2]);
    let x1 = mix(mix(v[1], v[3], p[1]), mix(v[5], v[7], p[1]), p[2]);
    let y0 = mix(mix(v[0], v[4], p[2]), mix(v[1], v[5], p[2]), p[0]);
    let y1 = mix(mix(v[2], v[6], p[2]), mix(v[3], v[7], p[2]), p[0]);
    let z0 = mix(mix(v[0], v[1], p[0]), mix(v[2], v[3], p[0]), p[1]);
    let z1 = mix(mix(v[4], v[5], p[0]), mix(v[6], v[7], p[0]), p[1]);
    [x1 - x0, y1 - y0, z1 - z0]
}

/// Roots of the cubic derivative `B + 2Ct + 3Dt²` inside `(lo, hi)`.
fn derivative_roots(b: f32, c: f32, d: f32, lo: f32, hi: f32) -> Vec<f32> {
    let mut roots = Vec::new();
    if d.abs() <= 1e-6 {
        if c.abs() > 1e-6 {
            let r = -b / (2.0 * c);
            if r > lo && r < hi {
                roots.push(r);
            }
        }
        return roots;
    }
    // 3D t² + 2C t + B = 0  ⇔  t = (−C ± √(C²−3DB)) / (3D)
    let disc = c * c - 3.0 * d * b;
    if disc < 0.0 {
        return roots;
    }
    let sq = disc.sqrt();
    for s in [1.0f32, -1.0] {
        let r = (-c + s * sq) / (3.0 * d);
        if r > lo && r < hi {
            roots.push(r);
        }
    }
    roots.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    roots
}

/// Clay ray intersection (reference algorithm, report 14 §2.3):
/// DDA over cells (≤6144 steps), per-cell Catmull-Rom cubic along
/// the ray + extremum bracketing + 10 bisections, iso = 0.5.
/// Returns (distance, unit normal, palette index).
pub(crate) fn clay_hit(
    model: &Model,
    origin: [f32; 3],
    dir: [f32; 3],
) -> Option<(f32, [f32; 3], u8)> {
    let size = model.size();
    let mut cell = [
        origin[0].floor() as i32,
        origin[1].floor() as i32,
        origin[2].floor() as i32,
    ];
    let step: [i32; 3] = [
        if dir[0] > 0.0 {
            1
        } else if dir[0] < 0.0 {
            -1
        } else {
            0
        },
        if dir[1] > 0.0 {
            1
        } else if dir[1] < 0.0 {
            -1
        } else {
            0
        },
        if dir[2] > 0.0 {
            1
        } else if dir[2] < 0.0 {
            -1
        } else {
            0
        },
    ];
    let t_delta = [
        if dir[0].abs() > 1e-8 {
            (1.0 / dir[0]).abs()
        } else {
            f32::INFINITY
        },
        if dir[1].abs() > 1e-8 {
            (1.0 / dir[1]).abs()
        } else {
            f32::INFINITY
        },
        if dir[2].abs() > 1e-8 {
            (1.0 / dir[2]).abs()
        } else {
            f32::INFINITY
        },
    ];
    let mut t_max = [f32::INFINITY; 3];
    for a in 0..3 {
        if step[a] > 0 {
            t_max[a] = ((cell[a] + 1) as f32 - origin[a]) * t_delta[a];
        } else if step[a] < 0 {
            t_max[a] = (origin[a] - cell[a] as f32) * t_delta[a];
        }
    }
    let diag = ((size[0] * size[0] + size[1] * size[1] + size[2] * size[2]) as f32).sqrt() * 2.0
        + origin[0].abs()
        + origin[1].abs()
        + origin[2].abs()
        + 10.0;
    let mut t_cur = 0.0f32;
    let mut entry_normal = [0.0, 0.0, 1.0];
    for _ in 0..6144 {
        let axis = (0..3).min_by(|&a, &b| {
            t_max[a]
                .partial_cmp(&t_max[b])
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
        let t_exit = t_max[axis];
        if !t_exit.is_finite() || t_exit > diag {
            return None;
        }
        let seg_len = (t_exit - t_cur).max(0.0);
        let mask = cell_mask(model, cell);
        if mask == 255 {
            let idx = model
                .get(cell[0] as u32, cell[1] as u32, cell[2] as u32)
                .unwrap_or(0);
            return Some((t_cur, entry_normal, idx));
        }
        if mask != 0 {
            let v = bits_of(mask);
            let o = [
                origin[0] + dir[0] * t_cur - cell[0] as f32,
                origin[1] + dir[1] * t_cur - cell[1] as f32,
                origin[2] + dir[2] * t_cur - cell[2] as f32,
            ];
            let sample = |t: f32, v: &[f32; 8]| {
                trilinear(v, [o[0] + dir[0] * t, o[1] + dir[1] * t, o[2] + dir[2] * t])
            };
            let (v0s, v1s, v2s, v3s) = (
                sample(0.0, &v),
                sample(1.0, &v),
                sample(-1.0, &v),
                sample(2.0, &v),
            );
            let a = v0s;
            let c = (v1s + v2s) * 0.5 - a;
            let d = (v3s - v1s - v1s + a - c - c) * (1.0 / 6.0);
            let b = v1s - a - c - d;
            let poly = |t: f32| a + t * (b + t * (c + t * d)) - 0.5;
            let (mut lo_t, mut hi_t) = (0.0f32, seg_len);
            let mut vlo = poly(lo_t);
            let mut vhi = poly(hi_t);
            let mut hit_t: Option<f32> = None;
            if vlo >= 0.0 {
                hit_t = Some(0.0);
            } else {
                for r in derivative_roots(b, c, d, lo_t, hi_t) {
                    let vm = poly(r);
                    if (vm < 0.0) == (vlo < 0.0) {
                        lo_t = r;
                        vlo = vm;
                    } else {
                        hi_t = r;
                        vhi = vm;
                    }
                }
                if (vlo < 0.0) != (vhi < 0.0) {
                    for _ in 0..10 {
                        let mid = (lo_t + hi_t) * 0.5;
                        let vm = poly(mid);
                        if (vm < 0.0) == (vlo < 0.0) {
                            lo_t = mid;
                            vlo = vm;
                        } else {
                            hi_t = mid;
                        }
                    }
                    hit_t = Some(lo_t);
                }
            }
            if let Some(ht) = hit_t {
                let loc = [o[0] + dir[0] * ht, o[1] + dir[1] * ht, o[2] + dir[2] * ht];
                let grad = trilinear_grad(&v, loc);
                let mut n = [-grad[0], -grad[1], -grad[2]];
                let nl = dot(n, n).sqrt();
                if nl > 1e-6 {
                    n = scale(n, 1.0 / nl);
                } else {
                    n = entry_normal;
                }
                // Material: occupied corner with max opposite weight.
                let mut best_k = 0usize;
                let mut best_w = f32::NEG_INFINITY;
                for (k, _) in CORNERS.iter().enumerate() {
                    if mask & (1 << k) == 0 {
                        continue;
                    }
                    let opp = CORNERS[7 - k];
                    let w = (loc[0] - opp[0] as f32).abs()
                        * (loc[1] - opp[1] as f32).abs()
                        * (loc[2] - opp[2] as f32).abs();
                    if w > best_w {
                        best_w = w;
                        best_k = k;
                    }
                }
                let cp = CORNERS[best_k];
                let cp_i = [cell[0] + cp[0], cell[1] + cp[1], cell[2] + cp[2]];
                let idx = if cp_i
                    .iter()
                    .zip(size)
                    .all(|(&vv, m)| vv >= 0 && (vv as u32) < m)
                {
                    model
                        .get(cp_i[0] as u32, cp_i[1] as u32, cp_i[2] as u32)
                        .unwrap_or(0)
                } else {
                    0
                };
                let idx = if idx != 0 {
                    idx
                } else if cell
                    .iter()
                    .zip(size)
                    .all(|(&vv, m)| vv >= 0 && (vv as u32) < m)
                {
                    model
                        .get(cell[0] as u32, cell[1] as u32, cell[2] as u32)
                        .unwrap_or(0)
                } else {
                    0
                };
                if idx != 0 {
                    return Some((t_cur + ht, n, idx));
                }
            }
        }
        // Advance DDA.
        entry_normal = [0.0, 0.0, 0.0];
        entry_normal[axis] = -step[axis] as f32;
        cell[axis] += step[axis];
        t_cur = t_max[axis];
        t_max[axis] += t_delta[axis];
    }
    None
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
            if shape == SdfShape::Clay {
                if let Some((_, n, idx)) = clay_hit(model, cam.eye, dir) {
                    let c = palette.get(idx);
                    let ndl = dot(n, light).max(0.0);
                    let f = opts.ambient + (1.0 - opts.ambient) * ndl;
                    let s = |v: u8| (v as f32 * f).round().clamp(0.0, 255.0) as u8;
                    pixel = [s(c.r), s(c.g), s(c.b), 255];
                }
                let o = ((py * width + px) * 4) as usize;
                rgba[o..o + 4].copy_from_slice(&pixel);
                continue;
            }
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

#[cfg(test)]
mod clay_tests {
    use super::*;

    #[test]
    fn clay_filled_block_hits_entry_face() {
        // 2x2x2 fully occupied: cell (0,0,0) mask=255 opaque entry.
        let mut m = Model::new([2, 2, 2]).unwrap();
        for z in 0..2u32 {
            for y in 0..2u32 {
                for x in 0..2u32 {
                    m.set(x, y, z, 5).unwrap();
                }
            }
        }
        let hit = clay_hit(&m, [-3.0, 0.5, 0.5], [1.0, 0.0, 0.0]).expect("hit");
        assert!((hit.0 - 3.0).abs() < 1e-4, "entry at x=0: t={}", hit.0);
        assert_eq!(hit.1, [-1.0, 0.0, 0.0]);
        assert_eq!(hit.2, 5);
    }

    #[test]
    fn clay_single_corner_blob_hit_and_normal() {
        // Single voxel (0,0,0): ray through its corner region from -x.
        let mut m = Model::new([3, 3, 3]).unwrap();
        m.set(0, 0, 0, 7).unwrap();
        let hit = clay_hit(&m, [-3.0, 0.2, 0.2], [1.0, 0.0, 0.0]).expect("corner blob hit");
        // Interior-mask restriction: first mask cell is (0,0,0);
        // entry point already inside the iso region (T=0.64), so
        // the reference takes the hit at entry (t=3, x=0 face).
        assert!((hit.0 - 3.0).abs() < 1e-4, "entry-face hit: t={}", hit.0);
        // Reference entry-hit quirk: normal = -grad at entry =
        // (0.64, 0.8, 0.8) normalized (points away from corner).
        let el = (0.64f32.powi(2) + 0.8f32.powi(2) * 2.0).sqrt();
        assert!((hit.1[0] - 0.64 / el).abs() < 1e-4, "normal: {:?}", hit.1);
        assert!((hit.1[1] - 0.8 / el).abs() < 1e-4);
        assert_eq!(hit.2, 7, "material from the occupied corner voxel");
        // Ray far from the voxel misses entirely.
        assert!(clay_hit(&m, [-3.0, 2.5, 2.5], [1.0, 0.0, 0.0]).is_none());
    }

    #[test]
    fn clay_pair_entry_hit_at_front_face() {
        // Two voxels along x: ray below the pair (y=-3 -> +y at
        // x=0.5, z=0) enters cell (0,0,0) already inside the iso
        // region (T=1 at entry), so the reference takes the hit at
        // the entry face with normal -grad = (0,1,1)/sqrt2.
        let mut m = Model::new([2, 2, 2]).unwrap();
        m.set(0, 0, 0, 4).unwrap();
        m.set(1, 0, 0, 4).unwrap();
        let hit = clay_hit(&m, [0.5, -3.0, 0.0], [0.0, 1.0, 0.0]).expect("pair front hit");
        assert!((hit.0 - 3.0).abs() < 1e-4, "entry at y=0: t={}", hit.0);
        assert!(
            hit.1[1] > 0.7 && hit.1[2] > 0.7,
            "entry -grad normal: {:?}",
            hit.1
        );
        assert_eq!(hit.2, 4);
    }

    #[test]
    fn prim_radius_matches_reference_formula() {
        assert!((prim_radius(1.0) - (0.25f32 + 0.24990001f32)).abs() < 1e-6);
        assert!((prim_radius(0.0) - 0.25).abs() < 1e-6);
        assert!((prim_radius(0.5) - (0.25f32 + 0.24990001f32 * 0.5)).abs() < 1e-6);
    }
}
