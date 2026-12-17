//! Deterministic edit generators: pure functions producing
//! [`VoxelEdit`] lists that callers apply (and journal) as
//! [`Command::SetVoxels`]. Clipped to the model bounds; no clocks, no
//! randomness — same inputs always produce the same edits (MCP invariant).

mod prims;
pub use prims::*;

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
/// Region-select flood with reference options (`b_region`): colour
/// connectivity vs geometry connectivity (any occupied), and
/// 6-neighbour vs 26-neighbour search. The reference 4/8 choice is a
/// 2D-projected neighbourhood; in 3D we map it to 6/26 neighbours.
pub fn flood_region_ex(
    model: &crate::Model,
    seed: [u32; 3],
    same_color: bool,
    geo: bool,
    neigh8: bool,
) -> Vec<(u8, u8, u8)> {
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
    let mut offsets: Vec<(i32, i32, i32)> = vec![
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    if neigh8 {
        for dx in -1i32..=1 {
            for dy in -1i32..=1 {
                for dz in -1i32..=1 {
                    if (dx, dy, dz) != (0, 0, 0) && !(dx.abs() + dy.abs() + dz.abs() == 1) {
                        offsets.push((dx, dy, dz));
                    }
                }
            }
        }
    }
    while let Some((x, y, z)) = queue.pop_front() {
        out.push((x, y, z));
        for (dx, dy, dz) in &offsets {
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
            if v == 0 || (!geo && same_color && v != seed_idx) {
                continue;
            }
            visited.insert(key);
            queue.push_back(key);
        }
    }
    out
}

/// Square outline between two corners (geo sub-mode): perimeter of
/// the rectangle spanned by `a`-`b` in the plane perpendicular to
/// the segment's dominant axis, at `a`'s coordinate on that axis.
pub fn square_outline_edits(a: [u32; 3], b: [u32; 3], index: u8, size: [u32; 3]) -> Vec<VoxelEdit> {
    let d = [
        b[0] as i32 - a[0] as i32,
        b[1] as i32 - a[1] as i32,
        b[2] as i32 - a[2] as i32,
    ];
    let axis = (0..3).max_by_key(|&i| d[i].abs()).unwrap_or(2);
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let (umin, umax) = (a[u].min(b[u]), a[u].max(b[u]));
    let (vmin, vmax) = (a[v].min(b[v]), a[v].max(b[v]));
    let mut out = Vec::new();
    let mut push = |p: [u32; 3]| {
        if p.iter().zip(size).all(|(c, s)| *c < s) {
            out.push(VoxelEdit {
                x: p[0] as u8,
                y: p[1] as u8,
                z: p[2] as u8,
                index,
            });
        }
    };
    for uu in umin..=umax {
        for vv in vmin..=vmax {
            if uu == umin || uu == umax || vv == vmin || vv == vmax {
                let mut p = a;
                p[axis] = a[axis];
                p[u] = uu;
                p[v] = vv;
                push(p);
            }
        }
    }
    out
}

/// Fill enclosed empty space (reference Modify "flood" tool):
/// BFS from every border empty cell marks the exterior; empty
/// cells never reached are interior and get `index`.
pub fn flood_fill_interior(model: &crate::Model, index: u8) -> Vec<VoxelEdit> {
    use std::collections::{HashSet, VecDeque};
    let size = model.size();
    let (sx, sy, sz) = (size[0], size[1], size[2]);
    let empty =
        |x: u32, y: u32, z: u32| -> bool { model.get(x, y, z).map(|i| i == 0).unwrap_or(false) };
    let mut seen: HashSet<(u32, u32, u32)> = HashSet::new();
    let mut queue: VecDeque<(u32, u32, u32)> = VecDeque::new();
    let seed = |p: (u32, u32, u32),
                seen: &mut HashSet<(u32, u32, u32)>,
                q: &mut VecDeque<(u32, u32, u32)>| {
        if empty(p.0, p.1, p.2) && seen.insert(p) {
            q.push_back(p);
        }
    };
    for x in 0..sx {
        for y in 0..sy {
            seed((x, y, 0), &mut seen, &mut queue);
            seed((x, y, sz - 1), &mut seen, &mut queue);
        }
        for z in 0..sz {
            seed((x, 0, z), &mut seen, &mut queue);
            seed((x, sy - 1, z), &mut seen, &mut queue);
        }
    }
    for y in 0..sy {
        for z in 0..sz {
            seed((0, y, z), &mut seen, &mut queue);
            seed((sx - 1, y, z), &mut seen, &mut queue);
        }
    }
    while let Some((x, y, z)) = queue.pop_front() {
        for (dx, dy, dz) in [
            (1i32, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let (nx, ny, nz) = (x as i32 + dx, y as i32 + dy, z as i32 + dz);
            if nx < 0 || ny < 0 || nz < 0 || nx as u32 >= sx || ny as u32 >= sy || nz as u32 >= sz {
                continue;
            }
            let p = (nx as u32, ny as u32, nz as u32);
            if !seen.contains(&p) && empty(p.0, p.1, p.2) {
                seen.insert(p);
                queue.push_back(p);
            }
        }
    }
    let mut out = Vec::new();
    for z in 0..sz {
        for y in 0..sy {
            for x in 0..sx {
                if empty(x, y, z) && !seen.contains(&(x, y, z)) {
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

#[cfg(test)]
mod tests;
