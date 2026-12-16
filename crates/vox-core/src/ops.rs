//! Deterministic edit generators: pure functions producing
//! [`VoxelEdit`] lists that callers apply (and journal) as
//! [`Command::SetVoxels`]. Clipped to the model bounds; no clocks, no
//! randomness — same inputs always produce the same edits (MCP invariant).

use crate::command::VoxelEdit;

/// Inclusive box `min..=max` filled with `index`, clipped to `size`.
/// Returns an empty vec for an inverted or fully-outside box.
pub fn box_edits(min: [u32; 3], max: [u32; 3], index: u8, size: [u32; 3]) -> Vec<VoxelEdit> {
    let mut out = Vec::new();
    if min.iter().zip(max).any(|(a, b)| *a > b) {
        return out;
    }
    for z in min[2]..=max[2].min(size[2].saturating_sub(1)) {
        for y in min[1]..=max[1].min(size[1].saturating_sub(1)) {
            for x in min[0]..=max[0].min(size[0].saturating_sub(1)) {
                out.push(VoxelEdit {
                    x: x as u8,
                    y: y as u8,
                    z: z as u8,
                    index,
                });
            }
        }
    }
    out
}

/// Voxels whose centre lies within `radius` of `center` (Euclidean),
/// clipped to `size`. Mirrors the XS `sphere.txt` convention.
pub fn sphere_edits(center: [f32; 3], radius: f32, index: u8, size: [u32; 3]) -> Vec<VoxelEdit> {
    let mut out = Vec::new();
    let r = radius.max(0.0);
    let lo = [
        (center[0] - r).floor().max(0.0) as u32,
        (center[1] - r).floor().max(0.0) as u32,
        (center[2] - r).floor().max(0.0) as u32,
    ];
    let hi = [
        ((center[0] + r).floor() as i64)
            .min(size[0] as i64 - 1)
            .max(-1) as u32,
        ((center[1] + r).floor() as i64)
            .min(size[1] as i64 - 1)
            .max(-1) as u32,
        ((center[2] + r).floor() as i64)
            .min(size[2] as i64 - 1)
            .max(-1) as u32,
    ];
    for z in lo[2]..=hi[2] {
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                let d2 = (x as f32 + 0.5 - center[0]).powi(2)
                    + (y as f32 + 0.5 - center[1]).powi(2)
                    + (z as f32 + 0.5 - center[2]).powi(2);
                if d2 <= r * r {
                    out.push(VoxelEdit {
                        x: x as u8,
                        y: y as u8,
                        z: z as u8,
                        index,
                    });
                }
            }
        }
    }
    out
}

/// 3D Bresenham line between two voxel coords (Geo *Line* brush),
/// clipped to `size`, endpoints included.
pub fn line_edits(a: [u32; 3], b: [u32; 3], index: u8, size: [u32; 3]) -> Vec<VoxelEdit> {
    // Parametric dominant-axis stepping: step i rounds each axis linearly;
    // the dominant axis advances every step, so points never duplicate.
    let mut out = Vec::new();
    let d = [
        b[0] as i32 - a[0] as i32,
        b[1] as i32 - a[1] as i32,
        b[2] as i32 - a[2] as i32,
    ];
    let steps = d[0].abs().max(d[1].abs()).max(d[2].abs());
    if steps == 0 {
        if a.iter().zip(size).all(|(&v, m)| v < m) {
            out.push(VoxelEdit {
                x: a[0] as u8,
                y: a[1] as u8,
                z: a[2] as u8,
                index,
            });
        }
        return out;
    }
    for i in 0..=steps {
        let p = [
            a[0] as i32 + (d[0] as f32 * i as f32 / steps as f32).round() as i32,
            a[1] as i32 + (d[1] as f32 * i as f32 / steps as f32).round() as i32,
            a[2] as i32 + (d[2] as f32 * i as f32 / steps as f32).round() as i32,
        ];
        if p.iter().zip(size).all(|(&v, m)| v >= 0 && (v as u32) < m) {
            let e = VoxelEdit {
                x: p[0] as u8,
                y: p[1] as u8,
                z: p[2] as u8,
                index,
            };
            if out.last() != Some(&e) {
                out.push(e);
            }
        }
    }
    out
}

/// Flat disc stamp in the plane perpendicular to `axis` (Geo *Circle*),
/// `square = false`; square stamp when true. Clipped to `size`.
pub fn disc_edits(
    center: [u32; 3],
    axis: usize,
    radius: u32,
    square: bool,
    index: u8,
    size: [u32; 3],
) -> Vec<VoxelEdit> {
    let mut out = Vec::new();
    let others: Vec<usize> = (0..3).filter(|&a| a != axis).collect();
    let r = radius as i32;
    for du in -r..=r {
        for dv in -r..=r {
            let inside = if square {
                du.abs() <= r && dv.abs() <= r
            } else {
                du * du + dv * dv <= r * r
            };
            if !inside {
                continue;
            }
            let mut c = [0i32; 3];
            c[axis] = center[axis] as i32;
            c[others[0]] = center[others[0]] as i32 + du;
            c[others[1]] = center[others[1]] as i32 + dv;
            if c.iter().zip(size).all(|(&v, m)| v >= 0 && (v as u32) < m) {
                out.push(VoxelEdit {
                    x: c[0] as u8,
                    y: c[1] as u8,
                    z: c[2] as u8,
                    index,
                });
            }
        }
    }
    out
}

/// Connected region containing `seed` (6-connectivity). With
/// `same_color`, only voxels sharing the seed's index are included;
/// otherwise any occupied voxel connected to the seed (Geo region).
/// Returns occupied coordinates in deterministic BFS order.
pub fn flood_region(model: &crate::Model, seed: [u32; 3], same_color: bool) -> Vec<(u8, u8, u8)> {
    use std::collections::{HashSet, VecDeque};
    let Ok(seed_idx) = model.get(seed[0], seed[1], seed[2]) else {
        return Vec::new();
    };
    if seed_idx == 0 {
        return Vec::new();
    }
    let size = model.size();
    let mut visited: HashSet<(u8, u8, u8)> = HashSet::new();
    let mut queue: VecDeque<(u8, u8, u8)> = VecDeque::new();
    let start = (seed[0] as u8, seed[1] as u8, seed[2] as u8);
    visited.insert(start);
    queue.push_back(start);
    let mut out = Vec::new();
    while let Some((x, y, z)) = queue.pop_front() {
        out.push((x, y, z));
        for (dx, dy, dz) in [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let (nx, ny, nz) = (x as i32 + dx, y as i32 + dy, z as i32 + dz);
            if nx < 0
                || ny < 0
                || nz < 0
                || nx as u32 >= size[0]
                || ny as u32 >= size[1]
                || nz as u32 >= size[2]
            {
                continue;
            }
            let key = (nx as u8, ny as u8, nz as u8);
            if visited.contains(&key) {
                continue;
            }
            let Ok(v) = model.get(nx as u32, ny as u32, nz as u32) else {
                continue;
            };
            if v == 0 || (same_color && v != seed_idx) {
                continue;
            }
            visited.insert(key);
            queue.push_back(key);
        }
    }
    out
}

/// Face-brush extrusion: flood the same-color (or any-occupied) region
/// on the plane of the clicked face and extrude it `depth` voxels along
/// `normal` (unit axis). The clicked cell is `hit_cell`.
pub fn extrude_face(
    model: &crate::Model,
    hit_cell: [u32; 3],
    normal: [i32; 3],
    depth: u32,
    index: u8,
    same_color: bool,
    size: [u32; 3],
) -> Vec<VoxelEdit> {
    let region = flood_region(model, hit_cell, same_color);
    let mut out = Vec::new();
    for (x, y, z) in region {
        for d in 1..=depth {
            let c = [
                x as i32 + normal[0] * d as i32,
                y as i32 + normal[1] * d as i32,
                z as i32 + normal[2] * d as i32,
            ];
            if c.iter().zip(size).all(|(&v, m)| v >= 0 && (v as u32) < m) {
                out.push(VoxelEdit {
                    x: c[0] as u8,
                    y: c[1] as u8,
                    z: c[2] as u8,
                    index,
                });
            }
        }
    }
    out
}

/// Pattern brush stamp: place `pattern` voxels at `offset` (target
/// coords, may be negative — clipped to `target_size`), rotated about
/// z by `rot_z_turns` quarter turns. `erase` stamps zeros instead of
/// the pattern indices (pattern-erase brush).
pub fn pattern_stamp(
    pattern: &crate::Model,
    offset: [i32; 3],
    rot_z_turns: u8,
    erase: bool,
    target_size: [u32; 3],
) -> Vec<VoxelEdit> {
    let ps = pattern.size();
    let mut out = Vec::new();
    for v in pattern.voxels() {
        let (x, y) = (v.x as i32, v.y as i32);
        let (rx, ry) = match rot_z_turns % 4 {
            0 => (x, y),
            1 => (ps[1] as i32 - 1 - y, x),
            2 => (ps[0] as i32 - 1 - x, ps[1] as i32 - 1 - y),
            _ => (y, ps[0] as i32 - 1 - x),
        };
        let c = [rx + offset[0], ry + offset[1], v.z as i32 + offset[2]];
        if c.iter()
            .zip(target_size)
            .all(|(&val, m)| val >= 0 && (val as u32) < m)
        {
            out.push(VoxelEdit {
                x: c[0] as u8,
                y: c[1] as u8,
                z: c[2] as u8,
                index: if erase { 0 } else { v.index },
            });
        }
    }
    out
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Ellipsoid primitive (`prim elli`): radii per axis, clipped to size.
pub fn ellipsoid_edits(
    center: [f32; 3],
    radii: [f32; 3],
    index: u8,
    size: [u32; 3],
) -> Vec<VoxelEdit> {
    let mut out = Vec::new();
    let lo = [
        (center[0] - radii[0]).floor().max(0.0) as u32,
        (center[1] - radii[1]).floor().max(0.0) as u32,
        (center[2] - radii[2]).floor().max(0.0) as u32,
    ];
    let hi = [
        ((center[0] + radii[0]).floor() as i64)
            .min(size[0] as i64 - 1)
            .max(-1) as u32,
        ((center[1] + radii[1]).floor() as i64)
            .min(size[1] as i64 - 1)
            .max(-1) as u32,
        ((center[2] + radii[2]).floor() as i64)
            .min(size[2] as i64 - 1)
            .max(-1) as u32,
    ];
    for z in lo[2]..=hi[2] {
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                let q = [
                    (x as f32 + 0.5 - center[0]) / radii[0].max(0.01),
                    (y as f32 + 0.5 - center[1]) / radii[1].max(0.01),
                    (z as f32 + 0.5 - center[2]) / radii[2].max(0.01),
                ];
                if q[0] * q[0] + q[1] * q[1] + q[2] * q[2] <= 1.0 {
                    out.push(VoxelEdit {
                        x: x as u8,
                        y: y as u8,
                        z: z as u8,
                        index,
                    });
                }
            }
        }
    }
    out
}

/// Cylinder primitive (`prim cyli`) along `axis`, clipped to size.
pub fn cylinder_edits(
    center: [f32; 3],
    axis: usize,
    radius: f32,
    index: u8,
    size: [u32; 3],
) -> Vec<VoxelEdit> {
    let mut radii = [radius; 3];
    radii[axis] = f32::INFINITY;
    ellipsoid_edits(center, radii, index, size)
}

/// Pyramid primitive (`prim pyra`): square base half-size `base` at
/// z = base_z, tapering linearly to a point at base_z+height.
pub fn pyramid_edits(
    center_xy: [f32; 2],
    base_z: f32,
    base_half: f32,
    height: f32,
    index: u8,
    size: [u32; 3],
) -> Vec<VoxelEdit> {
    let mut out = Vec::new();
    for z in 0..size[2] {
        let t = (z as f32 + 0.5 - base_z) / height.max(0.01);
        if !(0.0..=1.0).contains(&t) {
            continue;
        }
        let half = base_half * (1.0 - t);
        for y in 0..size[1] {
            for x in 0..size[0] {
                if (x as f32 + 0.5 - center_xy[0]).abs() <= half
                    && (y as f32 + 0.5 - center_xy[1]).abs() <= half
                {
                    out.push(VoxelEdit {
                        x: x as u8,
                        y: y as u8,
                        z: z as u8,
                        index,
                    });
                }
            }
        }
    }
    out
}

/// Cone primitive (`prim cone`): circular base radius at base_z tapering
/// to a point at base_z+height.
pub fn cone_edits(
    center_xy: [f32; 2],
    base_z: f32,
    base_radius: f32,
    height: f32,
    index: u8,
    size: [u32; 3],
) -> Vec<VoxelEdit> {
    let mut out = Vec::new();
    for z in 0..size[2] {
        let t = (z as f32 + 0.5 - base_z) / height.max(0.01);
        if !(0.0..=1.0).contains(&t) {
            continue;
        }
        let r = base_radius * (1.0 - t);
        for y in 0..size[1] {
            for x in 0..size[0] {
                let dx = x as f32 + 0.5 - center_xy[0];
                let dy = y as f32 + 0.5 - center_xy[1];
                if dx * dx + dy * dy <= r * r {
                    out.push(VoxelEdit {
                        x: x as u8,
                        y: y as u8,
                        z: z as u8,
                        index,
                    });
                }
            }
        }
    }
    out
}

/// Deterministic perfect maze (`prim maze` approximation): recursive
/// backtracker over 2-voxel cells, extruded through all z.
/// Paths get `index`, walls stay empty.
pub fn maze_model(
    size: [u32; 3],
    seed: u64,
    index: u8,
) -> Result<crate::Model, crate::model::ModelError> {
    let mut model = crate::Model::new(size)?;
    let (cw, ch) = (size[0].div_ceil(2) as usize, size[1].div_ceil(2) as usize);
    if cw == 0 || ch == 0 {
        return Ok(model);
    }
    let mut visited = vec![false; cw * ch];
    let mut rng_state = seed ^ 0x4D41_5A45;
    let mut next_rand = || {
        rng_state = splitmix(rng_state);
        rng_state
    };
    let mut stack = vec![(0usize, 0usize)];
    visited[0] = true;
    let carve = |model: &mut crate::Model, x: i32, y: i32| {
        if x >= 0 && y >= 0 && (x as u32) < size[0] && (y as u32) < size[1] {
            for z in 0..size[2] {
                let _ = model.set(x as u32, y as u32, z, index);
            }
        }
    };
    carve(&mut model, 0, 0);
    while let Some(&(cx, cy)) = stack.last() {
        let mut options: Vec<(usize, usize)> = Vec::new();
        for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
            if nx >= 0
                && ny >= 0
                && (nx as usize) < cw
                && (ny as usize) < ch
                && !visited[ny as usize * cw + nx as usize]
            {
                options.push((nx as usize, ny as usize));
            }
        }
        if options.is_empty() {
            stack.pop();
            continue;
        }
        let pick = options[(next_rand() as usize) % options.len()];
        visited[pick.1 * cw + pick.0] = true;
        // Corridor midpoint between cell centres (2 voxels apart).
        carve(
            &mut model,
            cx as i32 * 2 + pick.0 as i32,
            cy as i32 * 2 + pick.1 as i32,
        );
        carve(&mut model, pick.0 as i32 * 2, pick.1 as i32 * 2);
        stack.push(pick);
    }
    Ok(model)
}

fn value_noise(seed: u64, x: f32, y: f32, z: f32) -> f32 {
    let hash = |ix: i32, iy: i32, iz: i32| -> f32 {
        let h = splitmix(
            seed ^ (ix as u64).wrapping_mul(0xA24B_AED5)
                ^ (iy as u64).wrapping_mul(0x9E37_79B9)
                ^ (iz as u64).wrapping_mul(0xC2B2_AE3D),
        );
        (h >> 40) as f32 / (1u64 << 24) as f32
    };
    let (x0, y0, z0) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let (fx, fy, fz) = (x - x0 as f32, y - y0 as f32, z - z0 as f32);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy, fz) = (smooth(fx), smooth(fy), smooth(fz));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c000 = hash(x0, y0, z0);
    let c100 = hash(x0 + 1, y0, z0);
    let c010 = hash(x0, y0 + 1, z0);
    let c110 = hash(x0 + 1, y0 + 1, z0);
    let c001 = hash(x0, y0, z0 + 1);
    let c101 = hash(x0 + 1, y0, z0 + 1);
    let c011 = hash(x0, y0 + 1, z0 + 1);
    let c111 = hash(x0 + 1, y0 + 1, z0 + 1);
    lerp(
        lerp(lerp(c000, c100, fx), lerp(c010, c110, fx), fy),
        lerp(lerp(c001, c101, fx), lerp(c011, c111, fx), fy),
        fz,
    )
}

/// Perlin-style noise fill (`noise <seed> <scale> <min> <max>`, console
/// parity): empty cells whose value noise exceeds `threshold` get
/// `index`. Threshold derives from min/max as (min+max)/2 documented.
pub fn noise_edits(
    model: &crate::Model,
    seed: u64,
    scale: f32,
    threshold: f32,
    index: u8,
) -> Vec<VoxelEdit> {
    let mut out = Vec::new();
    let s = model.size();
    let scale = scale.max(0.01);
    for z in 0..s[2] {
        for y in 0..s[1] {
            for x in 0..s[0] {
                if model.get(x, y, z).unwrap_or(0) != 0 {
                    continue;
                }
                let n = value_noise(seed, x as f32 / scale, y as f32 / scale, z as f32 / scale);
                if n > threshold {
                    out.push(VoxelEdit {
                        x: x as u8,
                        y: y as u8,
                        z: z as u8,
                        index,
                    });
                }
            }
        }
    }
    out
}

/// Mask with pattern (tiled): erase model voxels where the pattern
/// (same coords, modulo its size) is empty.
pub fn mask_with_pattern(model: &crate::Model, pattern: &crate::Model) -> Vec<VoxelEdit> {
    let ps = pattern.size();
    model
        .voxels()
        .filter(|v| {
            pattern
                .get(v.x as u32 % ps[0], v.y as u32 % ps[1], v.z as u32 % ps[2])
                .unwrap_or(0)
                == 0
        })
        .map(|v| VoxelEdit {
            x: v.x,
            y: v.y,
            z: v.z,
            index: 0,
        })
        .collect()
}

/// Texture with pattern (tiled): replace model voxel colors by the
/// pattern's index at the same (modulo) coords where pattern occupied.
pub fn tex_with_pattern(model: &crate::Model, pattern: &crate::Model) -> Vec<VoxelEdit> {
    let ps = pattern.size();
    model
        .voxels()
        .filter_map(|v| {
            let p = pattern
                .get(v.x as u32 % ps[0], v.y as u32 % ps[1], v.z as u32 % ps[2])
                .unwrap_or(0);
            (p != 0 && p != v.index).then_some(VoxelEdit {
                x: v.x,
                y: v.y,
                z: v.z,
                index: p,
            })
        })
        .collect()
}

/// Fractal stamp (`fractal` tool, documented approximation): stamp
/// the pattern at full size centred, then at half size in the four
/// footprint corners of the model (two levels).
pub fn fractal_edits(pattern: &crate::Model, size: [u32; 3]) -> Vec<VoxelEdit> {
    let ps = pattern.size();
    let mut out = Vec::new();
    let center = [
        (size[0] as i32 - ps[0] as i32) / 2,
        (size[1] as i32 - ps[1] as i32) / 2,
        (size[2] as i32 - ps[2] as i32) / 2,
    ];
    out.extend(pattern_stamp(pattern, center, 0, false, size));
    // Half-size copies: downsample pattern by 2 (nearest) at corners.
    let half_size = [(ps[0] / 2).max(1), (ps[1] / 2).max(1), (ps[2] / 2).max(1)];
    let mut half = crate::Model::new(half_size).unwrap();
    for v in pattern.voxels() {
        let _ = half.set(
            (v.x as u32) / 2,
            (v.y as u32) / 2,
            (v.z as u32) / 2,
            v.index,
        );
    }
    for (ox, oy) in [
        (0i32, 0i32),
        (size[0] as i32 - half_size[0] as i32, 0),
        (0, size[1] as i32 - half_size[1] as i32),
        (
            size[0] as i32 - half_size[0] as i32,
            size[1] as i32 - half_size[1] as i32,
        ),
    ] {
        out.extend(pattern_stamp(&half, [ox, oy, center[2]], 0, false, size));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_counts_and_clipping() {
        assert_eq!(box_edits([0, 0, 0], [1, 1, 1], 5, [4, 4, 4]).len(), 8);
        assert_eq!(box_edits([3, 3, 3], [9, 9, 9], 5, [4, 4, 4]).len(), 1);
        assert!(box_edits([2, 0, 0], [1, 0, 0], 5, [4, 4, 4]).is_empty());
    }

    #[test]
    fn sphere_is_deterministic_and_centered() {
        let a = sphere_edits([4.0, 4.0, 4.0], 2.0, 7, [8, 8, 8]);
        let b = sphere_edits([4.0, 4.0, 4.0], 2.0, 7, [8, 8, 8]);
        assert_eq!(a, b);
        assert!(a.len() >= 27);
        assert!(a.iter().all(|v| v.index == 7));
    }

    #[test]
    fn line_disc_flood_extrude() {
        let line = line_edits([0, 0, 0], [3, 0, 0], 5, [4, 4, 4]);
        assert_eq!(line.len(), 4);
        let diag = line_edits([0, 0, 0], [2, 2, 0], 5, [4, 4, 4]);
        assert!(diag.len() >= 3);
        let disc = disc_edits([4, 4, 4], 2, 1, false, 9, [9, 9, 9]);
        assert_eq!(disc.len(), 5); // centre + 4 neighbours in plane
        let square = disc_edits([4, 4, 4], 2, 1, true, 9, [9, 9, 9]);
        assert_eq!(square.len(), 9);

        let mut m = crate::Model::new([4, 4, 2]).unwrap();
        m.set(1, 1, 0, 7).unwrap();
        m.set(2, 1, 0, 7).unwrap();
        m.set(2, 2, 0, 8).unwrap();
        let region = flood_region(&m, [1, 1, 0], true);
        assert_eq!(region.len(), 2);
        let geo = flood_region(&m, [1, 1, 0], false);
        assert_eq!(geo.len(), 3);
        let ext = extrude_face(&m, [1, 1, 0], [0, 0, 1], 1, 3, true, [4, 4, 2]);
        assert_eq!(ext.len(), 2);
        assert!(ext.iter().all(|v| v.z == 1 && v.index == 3));
    }

    #[test]
    fn pattern_stamp_rotates_and_clips() {
        let mut p = crate::Model::new([1, 1, 1]).unwrap();
        p.set(0, 0, 0, 4).unwrap();
        let one = pattern_stamp(&p, [1, 2, 0], 0, false, [4, 4, 4]);
        assert_eq!(
            one,
            vec![VoxelEdit {
                x: 1,
                y: 2,
                z: 0,
                index: 4
            }]
        );
        let erased = pattern_stamp(&p, [1, 2, 0], 0, true, [4, 4, 4]);
        assert_eq!(erased[0].index, 0);
        // 2x1 pattern rotated 90deg about z becomes 1x2 footprint.
        let mut p2 = crate::Model::new([2, 1, 1]).unwrap();
        p2.set(1, 0, 0, 9).unwrap();
        let rot = pattern_stamp(&p2, [0, 0, 0], 1, false, [4, 4, 4]);
        assert_eq!(
            rot,
            vec![VoxelEdit {
                x: 0,
                y: 1,
                z: 0,
                index: 9
            }]
        );
        assert!(pattern_stamp(&p, [-1, 0, 0], 0, false, [4, 4, 4]).is_empty());
    }

    #[test]
    fn primitives_maze_noise_mask() {
        let elli = ellipsoid_edits([4.0, 4.0, 4.0], [2.0, 1.0, 1.0], 5, [9, 9, 9]);
        assert!(elli.len() >= 7);
        let cyl = cylinder_edits([4.0, 4.0, 4.0], 2, 1.0, 5, [9, 9, 9]);
        // Cylinder along z: every layer; centre (4,4) sits between voxel
        // centres, so the radius-1 disc holds 4 cells per layer.
        assert_eq!(cyl.len(), 36);
        assert!(cyl
            .iter()
            .all(|v| (v.x as f32 + 0.5 - 4.0).powi(2) + (v.y as f32 + 0.5 - 4.0).powi(2) <= 1.0));
        let pyr = pyramid_edits([4.0, 4.0], 0.0, 3.0, 4.0, 5, [9, 9, 9]);
        assert!(pyr.len() > 10);
        let cone = cone_edits([4.0, 4.0], 0.0, 3.0, 4.0, 5, [9, 9, 9]);
        assert!(cone.len() > 5 && cone.len() < pyr.len());

        let mz = maze_model([9, 9, 2], 42, 3).unwrap();
        assert!(mz.voxel_count() > 20);
        let mz2 = maze_model([9, 9, 2], 42, 3).unwrap();
        assert_eq!(mz, mz2, "maze must be deterministic for a seed");

        let mut m = crate::Model::new([6, 6, 1]).unwrap();
        let noisy = noise_edits(&m, 7, 2.0, 0.6, 9);
        assert!(!noisy.is_empty() && noisy.len() < 36);
        for e in &noisy {
            m.set(e.x as u32, e.y as u32, e.z as u32, e.index).unwrap();
        }
        let mut pat = crate::Model::new([2, 2, 1]).unwrap();
        pat.set(0, 0, 0, 8).unwrap();
        let masked = mask_with_pattern(&m, &pat);
        assert!(!masked.is_empty());
        let texed = tex_with_pattern(&m, &pat);
        assert!(texed.iter().all(|e| e.index == 8));
    }
}
