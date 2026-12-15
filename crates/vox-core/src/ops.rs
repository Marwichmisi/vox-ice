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
}
