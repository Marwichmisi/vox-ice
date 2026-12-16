//! Coarse occupancy grid for sparse-volume traversal (`pt_sv`):
//! one bit per 8^3 block; rays skip wholly empty blocks in the
//! DDA. Results are identical to the dense march (acceleration
//! only). Extracted from raycast.rs.

use vox_core::Model;

/// Coarse occupancy grid for sparse-volume traversal (`pt_sv`):
/// one bit per 8³ block; rays skip wholly empty blocks in the DDA.
/// Results are identical to the dense march (acceleration only).
pub struct SparseGrid {
    blocks: [usize; 3],
    occupied: Vec<bool>,
}

impl SparseGrid {
    pub const BLOCK: i32 = 8;

    pub fn build(model: &Model) -> Self {
        let size = model.size();
        let b = Self::BLOCK as u32;
        let blocks = [
            (size[0].div_ceil(b) as usize).max(1),
            (size[1].div_ceil(b) as usize).max(1),
            (size[2].div_ceil(b) as usize).max(1),
        ];
        let mut occupied = vec![false; blocks[0] * blocks[1] * blocks[2]];
        for v in model.voxels() {
            let b = [
                (v.x as i32 / Self::BLOCK) as usize,
                (v.y as i32 / Self::BLOCK) as usize,
                (v.z as i32 / Self::BLOCK) as usize,
            ];
            occupied[b[0] + blocks[0] * (b[1] + blocks[1] * b[2])] = true;
        }
        Self { blocks, occupied }
    }

    pub(super) fn block_occupied(&self, cell: [i32; 3]) -> bool {
        let b = [
            cell[0].div_euclid(Self::BLOCK),
            cell[1].div_euclid(Self::BLOCK),
            cell[2].div_euclid(Self::BLOCK),
        ];
        if b.iter()
            .zip(&self.blocks)
            .any(|(c, n)| *c < 0 || (*c as usize) >= *n)
        {
            return false;
        }
        self.occupied
            [b[0] as usize + self.blocks[0] * (b[1] as usize + self.blocks[1] * b[2] as usize)]
    }
}
