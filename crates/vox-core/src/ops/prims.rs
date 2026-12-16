//! Primitive generators: ellipsoid/cylinder/pyramid/cone, maze,
//! value noise, pattern mask/texture, fractal stamp.

use crate::command::VoxelEdit;
use crate::ops::pattern_stamp;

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
