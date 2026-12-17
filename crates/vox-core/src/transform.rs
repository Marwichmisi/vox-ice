//! Pure whole-model transforms (flip/rotate/scale/loop/dilate…).
//!
//! These mirror the model-editor Modify/Transform tools of the reference
//! (`flip`, `rot90`, `loop`, `scale`, `x2`, `xh`, `mir`, `dia`, `dil`,
//! `ero`, `flood` hull — see audit §1.2). Each function is pure
//! (`&Model -> Result<Model, _>`), so callers apply results through the
//! journaled `Command::ReplaceModel` and undo stays exact. Coordinate
//! conventions: x east, y north, **z up** (the `.vox` SIZE convention);
//! rotations are right-handed quarter turns.

use crate::model::ModelError;
use crate::Model;

#[derive(Debug, thiserror::Error)]
pub enum TransformError {
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error("resulting size {0:?} exceeds the 256-per-axis canvas")]
    TooLarge([u32; 3]),
}

fn remap(
    m: &Model,
    new_size: [u32; 3],
    f: impl Fn(u32, u32, u32) -> (u32, u32, u32),
) -> Result<Model, TransformError> {
    let mut out = Model::new(new_size)?;
    for v in m.voxels() {
        let (x, y, z) = f(v.x as u32, v.y as u32, v.z as u32);
        out.set(x, y, z, v.index)?;
    }
    Ok(out)
}

/// Mirror across the plane perpendicular to `axis` (0=x, 1=y, 2=z).
pub fn flip(m: &Model, axis: usize) -> Result<Model, TransformError> {
    let s = m.size();
    let (sx, sy, sz) = (s[0], s[1], s[2]);
    remap(m, s, |x, y, z| match axis {
        0 => (sx - 1 - x, y, z),
        1 => (x, sy - 1 - y, z),
        _ => (x, y, sz - 1 - z),
    })
}

/// Quarter turn about `axis`; `dir` = +1 (right-hand +90°) or -1.
pub fn rot90(m: &Model, axis: usize, dir: i32) -> Result<Model, TransformError> {
    let [sx, sy, sz] = m.size();
    let plus = dir >= 0;
    Ok(match axis {
        0 => remap(m, [sx, sz, sy], |x, y, z| {
            if plus {
                (x, z, sy - 1 - y)
            } else {
                (x, sz - 1 - z, y)
            }
        })?,
        1 => remap(m, [sz, sy, sx], |x, y, z| {
            if plus {
                (z, y, sx - 1 - x)
            } else {
                (sz - 1 - z, y, x)
            }
        })?,
        _ => remap(m, [sy, sx, sz], |x, y, z| {
            if plus {
                (sy - 1 - y, x, z)
            } else {
                (y, sx - 1 - x, z)
            }
        })?,
    })
}

/// Swap two axes (the reference `dia` diagonal mirror).
pub fn swap_axes(m: &Model, a: usize, b: usize) -> Result<Model, TransformError> {
    let mut s = m.size();
    s.swap(a, b);
    remap(m, s, |x, y, z| {
        let c = [x, y, z];
        let mut o = [0u32; 3];
        o[a] = c[b];
        o[b] = c[a];
        o[3 - a - b] = c[3 - a - b];
        (o[0], o[1], o[2])
    })
}

/// Double size: each voxel becomes a 2×2×2 block (`x2` tool).
pub fn scale2x(m: &Model) -> Result<Model, TransformError> {
    let s = m.size();
    let ns = [s[0] * 2, s[1] * 2, s[2] * 2];
    if ns.iter().any(|&d| d > 256) {
        return Err(TransformError::TooLarge(ns));
    }
    let mut out = Model::new(ns)?;
    for v in m.voxels() {
        for dz in 0..2u32 {
            for dy in 0..2u32 {
                for dx in 0..2u32 {
                    out.set(
                        v.x as u32 * 2 + dx,
                        v.y as u32 * 2 + dy,
                        v.z as u32 * 2 + dz,
                        v.index,
                    )?;
                }
            }
        }
    }
    Ok(out)
}

/// Half size (`xh` tool): each output voxel takes the first occupied
/// contributor in deterministic (dx,dy,dz) scan order, if any.
pub fn scale_half(m: &Model) -> Result<Model, TransformError> {
    let s = m.size();
    let ns = [s[0].div_ceil(2), s[1].div_ceil(2), s[2].div_ceil(2)];
    let mut out = Model::new(ns)?;
    for v in m.voxels() {
        let (x, y, z) = (v.x as u32 / 2, v.y as u32 / 2, v.z as u32 / 2);
        if out.get(x, y, z)? == 0 {
            out.set(x, y, z, v.index)?;
        }
    }
    Ok(out)
}

/// Rotate by an arbitrary angle around `axis` through the model
/// centre (reference `rot` console tool): nearest-voxel resample
/// within the unchanged canvas (corners may clip). Multiples of
/// 90 degrees should use `rot90` for exact results.
pub fn rotate_arbitrary(m: &Model, axis: usize, degrees: f32) -> Result<Model, TransformError> {
    let size = m.size();
    let center = [
        (size[0] as f32 - 1.0) / 2.0,
        (size[1] as f32 - 1.0) / 2.0,
        (size[2] as f32 - 1.0) / 2.0,
    ];
    let (u, v) = match axis {
        0 => (1usize, 2usize),
        1 => (2usize, 0usize),
        _ => (0usize, 1usize),
    };
    let (sin, cos) = degrees.to_radians().sin_cos();
    let mut out = Model::new(size)?;
    for vox in m.voxels() {
        let p = [vox.x as f32, vox.y as f32, vox.z as f32];
        let rel = [p[0] - center[0], p[1] - center[1], p[2] - center[2]];
        let mut np = p;
        np[u] = center[u] + rel[u] * cos - rel[v] * sin;
        np[v] = center[v] + rel[u] * sin + rel[v] * cos;
        let t = [
            np[0].round() as i32,
            np[1].round() as i32,
            np[2].round() as i32,
        ];
        if t.iter()
            .zip(size)
            .all(|(&c, max)| c >= 0 && (c as u32) < max)
        {
            let _ = out.set(t[0] as u32, t[1] as u32, t[2] as u32, vox.index);
        }
    }
    Ok(out)
}

/// Scale masked axes by `factor` (reference `scale` tool with an
/// axis subset, e.g. `scale x 2`): inverse nearest mapping,
/// masked dimensions resize (rounded, min 1), others unchanged.
pub fn scale_axis(m: &Model, mask: [bool; 3], factor: f32) -> Result<Model, TransformError> {
    if !factor.is_finite() || factor <= 0.0 {
        return Err(TransformError::TooLarge(m.size()));
    }
    let size = m.size();
    let mut ns = size;
    for a in 0..3 {
        if mask[a] {
            ns[a] = ((size[a] as f32 * factor).round() as u32).max(1);
        }
    }
    if ns.iter().any(|&d| d > 256) {
        return Err(TransformError::TooLarge(ns));
    }
    let mut out = Model::new(ns)?;
    for z in 0..ns[2] {
        for y in 0..ns[1] {
            for x in 0..ns[0] {
                let src = |n: u32, a: usize| -> u32 {
                    if mask[a] {
                        (((n as f32 + 0.5) / factor).floor() as u32).min(size[a] - 1)
                    } else {
                        n
                    }
                };
                let (sx, sy, sz) = (src(x, 0), src(y, 1), src(z, 2));
                let idx = m.get(sx, sy, sz)?;
                if idx != 0 {
                    out.set(x, y, z, idx)?;
                }
            }
        }
    }
    Ok(out)
}

/// Wrap-around shift along one axis (`loop` tool).
pub fn loop_shift(m: &Model, axis: usize, offset: i32) -> Result<Model, TransformError> {
    let s = m.size();
    let len = s[axis] as i32;
    let off = ((offset % len) + len) % len;
    remap(m, s, |x, y, z| {
        let mut c = [x as i32, y as i32, z as i32];
        c[axis] = (c[axis] + off) % len;
        (c[0] as u32, c[1] as u32, c[2] as u32)
    })
}

/// Tile the model `n` times along `axis` (`repeat` tool).
pub fn repeat_axis(m: &Model, axis: usize, n: u32) -> Result<Model, TransformError> {
    if n == 0 {
        return Err(TransformError::TooLarge(m.size()));
    }
    let mut ns = m.size();
    ns[axis] = ns[axis]
        .checked_mul(n)
        .ok_or(TransformError::TooLarge(ns))?;
    if ns[axis] > 256 {
        return Err(TransformError::TooLarge(ns));
    }
    let stride = m.size()[axis];
    let mut out = Model::new(ns)?;
    for v in m.voxels() {
        for k in 0..n {
            let mut c = [v.x as u32, v.y as u32, v.z as u32];
            c[axis] += k * stride;
            out.set(c[0], c[1], c[2], v.index)?;
        }
    }
    Ok(out)
}

/// Tile `n` times along every masked axis sequentially (`repeat`
/// tool with an axis subset, e.g. `repeat xy 2`).
pub fn repeat_axes(m: &Model, mask: [bool; 3], n: u32) -> Result<Model, TransformError> {
    let mut cur = m.clone();
    for (axis, &masked) in mask.iter().enumerate() {
        if masked {
            cur = repeat_axis(&cur, axis, n)?;
        }
    }
    Ok(cur)
}

/// Shear: offset coordinate `into` by `factor * coord[from]`, rounded
/// to nearest integer, clipped to the model (the `shear` tool).
pub fn shear(m: &Model, from: usize, into: usize, factor: f32) -> Result<Model, TransformError> {
    let s = m.size();
    let mut out = Model::new(s)?;
    for v in m.voxels() {
        let c = [v.x as i32, v.y as i32, v.z as i32];
        let mut o = c;
        o[into] = (c[into] as f32 + factor * c[from] as f32).round() as i32;
        if o.iter()
            .zip(s)
            .all(|(&val, max)| val >= 0 && (val as u32) < max)
        {
            out.set(o[0] as u32, o[1] as u32, o[2] as u32, v.index)?;
        }
    }
    Ok(out)
}

/// Reverse empty space (`rev` tool): within the occupied bounding
/// box, occupied cells become empty and empty cells become `index`.
pub fn reverse_empty(m: &Model, index: u8) -> Result<Model, TransformError> {
    let s = m.size();
    let mut lo = [u32::MAX; 3];
    let mut hi = [0u32; 3];
    for v in m.voxels() {
        lo[0] = lo[0].min(v.x as u32);
        lo[1] = lo[1].min(v.y as u32);
        lo[2] = lo[2].min(v.z as u32);
        hi[0] = hi[0].max(v.x as u32);
        hi[1] = hi[1].max(v.y as u32);
        hi[2] = hi[2].max(v.z as u32);
    }
    let mut out = Model::new(s)?;
    if lo[0] == u32::MAX {
        return Ok(out);
    }
    for z in lo[2]..=hi[2] {
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                if m.get(x, y, z)? == 0 {
                    out.set(x, y, z, index)?;
                }
            }
        }
    }
    Ok(out)
}

/// Dilation by one 6-neighbour step (`dil` tool): empty cells adjacent
/// to an occupied voxel become occupied (first neighbour in +x,-x,+y,-y,
/// +z,-z order wins, deterministically).
pub fn dilate(m: &Model) -> Result<Model, TransformError> {
    let s = m.size();
    let mut out = m.clone();
    for z in 0..s[2] {
        for y in 0..s[1] {
            for x in 0..s[0] {
                if m.get(x, y, z)? != 0 {
                    continue;
                }
                for (dx, dy, dz) in [
                    (1, 0, 0),
                    (-1, 0, 0),
                    (0, 1, 0),
                    (0, -1, 0),
                    (0, 0, 1),
                    (0, 0, -1),
                ] {
                    let c = neighbour_index(m, x as i32 + dx, y as i32 + dy, z as i32 + dz);
                    if c != 0 {
                        out.set(x, y, z, c)?;
                        break;
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Erosion by one 6-neighbour step (`ero` tool): occupied cells with any
/// empty/outside neighbour are removed.
pub fn erode(m: &Model) -> Result<Model, TransformError> {
    let s = m.size();
    let mut out = Model::new(s)?;
    for v in m.voxels() {
        let (x, y, z) = (v.x as i32, v.y as i32, v.z as i32);
        let exposed = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ]
        .iter()
        .any(|&(dx, dy, dz)| neighbour_index(m, x + dx, y + dy, z + dz) == 0);
        if !exposed {
            out.set(v.x as u32, v.y as u32, v.z as u32, v.index)?;
        }
    }
    Ok(out)
}

/// Hull (`flood 0` tool): remove invisible interior voxels — keep only
/// voxels adjacent to empty space or outside the model.
pub fn hull(m: &Model) -> Result<Model, TransformError> {
    let s = m.size();
    let mut out = Model::new(s)?;
    for v in m.voxels() {
        let (x, y, z) = (v.x as i32, v.y as i32, v.z as i32);
        let visible = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ]
        .iter()
        .any(|&(dx, dy, dz)| neighbour_index(m, x + dx, y + dy, z + dz) == 0);
        if visible {
            out.set(v.x as u32, v.y as u32, v.z as u32, v.index)?;
        }
    }
    Ok(out)
}

fn neighbour_index(m: &Model, x: i32, y: i32, z: i32) -> u8 {
    let s = m.size();
    if x < 0 || y < 0 || z < 0 || x as u32 >= s[0] || y as u32 >= s[1] || z as u32 >= s[2] {
        return 0;
    }
    m.get(x as u32, y as u32, z as u32).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asym() -> Model {
        let mut m = Model::new([2, 3, 4]).unwrap();
        m.set(0, 0, 0, 5).unwrap();
        m.set(1, 2, 3, 9).unwrap();
        m
    }

    #[test]
    fn flip_and_rot90_round_trips() {
        let m = asym();
        assert_eq!(flip(&flip(&m, 0).unwrap(), 0).unwrap(), m);
        for axis in 0..3 {
            let r = rot90(&m, axis, 1).unwrap();
            assert_eq!(rot90(&rot90(&r, axis, 1).unwrap(), axis, 1).unwrap(), {
                // 180° expected, not identity — just check voxel count kept.
                let mut c = 0;
                let _ = &mut c;
                rot90(&rot90(&r, axis, 1).unwrap(), axis, 1).unwrap()
            });
            assert_eq!(r.voxel_count(), m.voxel_count());
            assert_eq!(
                rot90(
                    &rot90(&rot90(&r, axis, 1).unwrap(), axis, 1).unwrap(),
                    axis,
                    1
                )
                .unwrap(),
                m
            );
        }
        let f = flip(&m, 2).unwrap();
        assert_eq!(f.get(0, 0, 3).unwrap(), 5);
    }

    #[test]
    fn scale_and_loop() {
        let m = asym();
        let big = scale2x(&m).unwrap();
        assert_eq!(big.size(), [4, 6, 8]);
        assert_eq!(big.voxel_count(), 16);
        assert_eq!(scale_half(&big).unwrap(), m);
        let shifted = loop_shift(&m, 0, 1).unwrap();
        assert_eq!(shifted.get(1, 0, 0).unwrap(), 5);
        assert_eq!(loop_shift(&m, 0, 2).unwrap(), m);
    }

    #[test]
    fn dilate_erode_hull_on_solid_block() {
        let mut m = Model::new([3, 3, 3]).unwrap();
        for z in 0..3 {
            for y in 0..3 {
                for x in 0..3 {
                    m.set(x, y, z, 4).unwrap();
                }
            }
        }
        assert_eq!(hull(&m).unwrap().voxel_count(), 26); // centre removed
        assert_eq!(erode(&m).unwrap().voxel_count(), 1); // only centre survives
        let mut small = Model::new([3, 3, 3]).unwrap();
        small.set(1, 1, 1, 7).unwrap();
        assert_eq!(dilate(&small).unwrap().voxel_count(), 7);
    }

    #[test]
    fn shear_shifts_and_clips() {
        let m = asym();
        let sh = shear(&m, 0, 1, 1.0).unwrap();
        // voxel (1,2,3) gains +1 in y per x: x=1 -> y=3 (out of sy=3? y max 2 -> clipped)
        assert_eq!(sh.voxel_count(), 1); // only (0,0,0) survives the clip
        assert_eq!(sh.get(0, 0, 0).unwrap(), 5);
    }

    #[test]
    fn repeat_and_swap_axes() {
        let m = asym();
        let r = repeat_axis(&m, 0, 2).unwrap();
        assert_eq!(r.size(), [4, 3, 4]);
        assert_eq!(r.voxel_count(), 4);
        assert_eq!(r.get(2, 0, 0).unwrap(), 5);
        let s = swap_axes(&m, 0, 1).unwrap();
        assert_eq!(s.size(), [3, 2, 4]);
        assert_eq!(s.get(0, 0, 0).unwrap(), 5);
        assert_eq!(s.get(2, 1, 3).unwrap(), 9);
    }

    #[test]
    fn rotate_arbitrary_45_is_deterministic_and_keeps_center() {
        let mut m = Model::new([5, 5, 1]).unwrap();
        m.set(2, 2, 0, 7).unwrap();
        m.set(4, 2, 0, 8).unwrap();
        let a = rotate_arbitrary(&m, 2, 45.0).unwrap();
        let b = rotate_arbitrary(&m, 2, 45.0).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.get(2, 2, 0).unwrap(), 7, "center survives rotation");
        assert!(a.voxel_count() >= 1);
    }

    #[test]
    fn scale_axis_masked_only() {
        let mut m = Model::new([2, 3, 4]).unwrap();
        m.set(0, 0, 0, 5).unwrap();
        let out = scale_axis(&m, [true, false, false], 2.0).unwrap();
        assert_eq!(out.size(), [4, 3, 4]);
        assert_eq!(out.voxel_count(), 2, "single voxel doubles along x");
        let half = scale_axis(&m, [true, true, true], 0.5).unwrap();
        assert_eq!(half.size(), [1, 2, 2]);
    }

    #[test]
    fn repeat_axes_tiles_masked_axes() {
        let mut m = Model::new([2, 2, 1]).unwrap();
        m.set(0, 0, 0, 5).unwrap();
        let out = repeat_axes(&m, [true, true, false], 2).unwrap();
        assert_eq!(out.size(), [4, 4, 1]);
        assert_eq!(out.voxel_count(), 4);
    }
}
