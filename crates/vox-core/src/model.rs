use serde::{Deserialize, Serialize};

use crate::MAX_MODEL_AXIS;

/// One occupied voxel: coordinates inside [`Model`] plus its palette index
/// (never 0; 0 would mean empty and is not stored).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voxel {
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub index: u8,
}

/// A dense voxel volume of at most 256 per axis (documented MagicaVoxel
/// canvas). Storage is dense `u8` (index 0 = empty): 256^3 = 16 MiB worst
/// case, and typical models are far smaller. Sparse chunking is a later
/// optimisation kept behind this same API.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    size: [u32; 3],
    cells: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("model axis {axis} = {value} exceeds limit {MAX_MODEL_AXIS}")]
    AxisTooLarge { axis: usize, value: u32 },
    #[error("model volume {volume} overflows or exceeds cap")]
    VolumeTooLarge { volume: u64 },
    #[error("voxel ({x},{y},{z}) outside model size {size:?}")]
    OutOfBounds {
        x: u32,
        y: u32,
        z: u32,
        size: [u32; 3],
    },
}

impl Model {
    pub fn new(size: [u32; 3]) -> Result<Self, ModelError> {
        let mut volume: u64 = 1;
        for (axis, &v) in size.iter().enumerate() {
            if v == 0 || v > MAX_MODEL_AXIS {
                return Err(ModelError::AxisTooLarge { axis, value: v });
            }
            volume = volume
                .checked_mul(v as u64)
                .ok_or(ModelError::VolumeTooLarge { volume: u64::MAX })?;
        }
        if volume > 64 * 1024 * 1024 {
            return Err(ModelError::VolumeTooLarge { volume });
        }
        Ok(Self {
            size,
            cells: vec![0u8; volume as usize],
        })
    }

    pub fn size(&self) -> [u32; 3] {
        self.size
    }

    fn offset(&self, x: u32, y: u32, z: u32) -> Result<usize, ModelError> {
        let [sx, sy, _sz] = self.size;
        if x >= self.size[0] || y >= self.size[1] || z >= self.size[2] {
            return Err(ModelError::OutOfBounds {
                x,
                y,
                z,
                size: self.size,
            });
        }
        Ok(((z * sy + y) * sx + x) as usize)
    }

    pub fn get(&self, x: u32, y: u32, z: u32) -> Result<u8, ModelError> {
        Ok(self.cells[self.offset(x, y, z)?])
    }

    /// Set a voxel; index 0 clears it.
    pub fn set(&mut self, x: u32, y: u32, z: u32, index: u8) -> Result<(), ModelError> {
        let o = self.offset(x, y, z)?;
        self.cells[o] = index;
        Ok(())
    }

    pub fn voxel_count(&self) -> usize {
        self.cells.iter().filter(|&&c| c != 0).count()
    }

    pub fn is_empty(&self) -> bool {
        self.voxel_count() == 0
    }

    /// Iterate occupied voxels in deterministic (z, y, x) order.
    pub fn voxels(&self) -> impl Iterator<Item = Voxel> + '_ {
        let [sx, sy, sz] = self.size;
        let cells = &self.cells;
        (0..sz).flat_map(move |z| {
            (0..sy).flat_map(move |y| {
                (0..sx).filter_map(move |x| {
                    let v = cells[((z * sy + y) * sx + x) as usize];
                    (v != 0).then_some(Voxel {
                        x: x as u8,
                        y: y as u8,
                        z: z as u8,
                        index: v,
                    })
                })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_round_trip_and_bounds() {
        let mut m = Model::new([3, 3, 3]).unwrap();
        m.set(1, 2, 0, 42).unwrap();
        assert_eq!(m.get(1, 2, 0).unwrap(), 42);
        assert_eq!(m.voxel_count(), 1);
        assert!(m.set(3, 0, 0, 1).is_err());
        m.set(1, 2, 0, 0).unwrap();
        assert!(m.is_empty());
    }

    #[test]
    fn rejects_oversized_axis() {
        assert!(Model::new([257, 1, 1]).is_err());
        assert!(Model::new([0, 1, 1]).is_err());
    }
}
