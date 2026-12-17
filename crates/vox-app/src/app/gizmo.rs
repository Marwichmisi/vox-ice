//! Selection gizmo operations (extracted from edit.rs).

use super::*;

impl VoxIceApp {
    pub(super) fn selection_bbox(&self) -> Option<([u8; 3], [u8; 3])> {
        if self.selection.is_empty() {
            return None;
        }
        let mut lo = [u8::MAX; 3];
        let mut hi = [0u8; 3];
        for &(x, y, z) in &self.selection {
            lo[0] = lo[0].min(x);
            lo[1] = lo[1].min(y);
            lo[2] = lo[2].min(z);
            hi[0] = hi[0].max(x);
            hi[1] = hi[1].max(y);
            hi[2] = hi[2].max(z);
        }
        Some((lo, hi))
    }

    /// Gizmo-style selection transforms (move/rotate/scale/wrap),
    /// applied as single journaled voxel batches on selection_model.
    pub(super) fn gizmo_selection(&mut self, kind: &str) {
        let midx = self.selection_model;
        let Some(model) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let Some((lo, hi)) = self.selection_bbox() else {
            self.status = "gizmo: empty selection".into();
            return;
        };
        let size = model.size();
        let old: Vec<VoxelEdit> = self
            .selection
            .iter()
            .map(|&(x, y, z)| VoxelEdit { x, y, z, index: 0 })
            .collect();
        let mut draw: Vec<VoxelEdit> = Vec::new();
        let mut refuse = false;
        match kind {
            "move_x+" | "move_x-" | "move_y+" | "move_y-" | "move_z+" | "move_z-" => {
                let d: [i32; 3] = match kind {
                    "move_x+" => [1, 0, 0],
                    "move_x-" => [-1, 0, 0],
                    "move_y+" => [0, 1, 0],
                    "move_y-" => [0, -1, 0],
                    "move_z+" => [0, 0, 1],
                    _ => [0, 0, -1],
                };
                for &(x, y, z) in &self.selection {
                    let idx = model.get(x as u32, y as u32, z as u32).unwrap_or(0);
                    let c = [x as i32 + d[0], y as i32 + d[1], z as i32 + d[2]];
                    if c.iter().zip(size).any(|(&v, m)| v < 0 || v as u32 >= m) {
                        refuse = true;
                        break;
                    }
                    draw.push(VoxelEdit {
                        x: c[0] as u8,
                        y: c[1] as u8,
                        z: c[2] as u8,
                        index: idx,
                    });
                }
            }
            "rot_x" | "rot_y" | "rot_z" => {
                // Rotate the selection 90 degrees within its bbox
                // around the named axis (cyclic, matching rot90 +dir).
                let axis = match kind {
                    "rot_x" => 0usize,
                    "rot_y" => 1usize,
                    _ => 2usize,
                };
                let (u, v) = match axis {
                    0 => (2usize, 1usize),
                    1 => (2usize, 0usize),
                    _ => (0usize, 1usize),
                };
                let du = (hi[u] - lo[u] + 1) as i32;
                let dv = (hi[v] - lo[v] + 1) as i32;
                for &(x, y, z) in &self.selection {
                    let idx = model.get(x as u32, y as u32, z as u32).unwrap_or(0);
                    let p = [x as i32, y as i32, z as i32];
                    let mut c = p;
                    c[u] = lo[u] as i32 + (dv - 1 - (p[v] - lo[v] as i32));
                    c[v] = lo[v] as i32 + (p[u] - lo[u] as i32);
                    let _ = du;
                    if c.iter().zip(size).any(|(&v, m)| v < 0 || v as u32 >= m) {
                        refuse = true;
                        break;
                    }
                    draw.push(VoxelEdit {
                        x: c[0] as u8,
                        y: c[1] as u8,
                        z: c[2] as u8,
                        index: idx,
                    });
                }
            }
            "scale2x" => {
                for &(x, y, z) in &self.selection {
                    let idx = model.get(x as u32, y as u32, z as u32).unwrap_or(0);
                    let base = [
                        lo[0] as i32 + 2 * (x as i32 - lo[0] as i32),
                        lo[1] as i32 + 2 * (y as i32 - lo[1] as i32),
                        lo[2] as i32 + 2 * (z as i32 - lo[2] as i32),
                    ];
                    for dz in 0..2 {
                        for dy in 0..2 {
                            for dx in 0..2 {
                                let c = [base[0] + dx, base[1] + dy, base[2] + dz];
                                if c.iter().zip(size).any(|(&v, m)| v < 0 || v as u32 >= m) {
                                    refuse = true;
                                } else {
                                    draw.push(VoxelEdit {
                                        x: c[0] as u8,
                                        y: c[1] as u8,
                                        z: c[2] as u8,
                                        index: idx,
                                    });
                                }
                            }
                        }
                    }
                }
            }
            "wrap" => {
                // Tile the selection pattern across the whole model.
                let bs = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
                let mut pat = Model::new([bs[0] as u32, bs[1] as u32, bs[2] as u32]).unwrap();
                for &(x, y, z) in &self.selection {
                    let idx = model.get(x as u32, y as u32, z as u32).unwrap_or(0);
                    let _ = pat.set(
                        (x - lo[0]) as u32,
                        (y - lo[1]) as u32,
                        (z - lo[2]) as u32,
                        idx,
                    );
                }
                let mut oz = 0i32;
                while oz < size[2] as i32 {
                    let mut oy = 0i32;
                    while oy < size[1] as i32 {
                        let mut ox = 0i32;
                        while ox < size[0] as i32 {
                            draw.extend(vox_core::ops::pattern_stamp(
                                &pat,
                                [ox, oy, oz],
                                0,
                                false,
                                size,
                            ));
                            ox += bs[0] as i32;
                        }
                        oy += bs[1] as i32;
                    }
                    oz += bs[2] as i32;
                }
            }
            _ => {}
        }
        if refuse {
            self.status = format!("gizmo {kind} refused: outside model");
            return;
        }
        let mut all = old;
        all.extend(draw);
        // Selection follows the move/rotate/scale result approximately:
        // recompute from the drawn edits (excluding erasures).
        let new_selection: std::collections::HashSet<(u8, u8, u8)> = all
            .iter()
            .filter(|e| e.index != 0)
            .map(|e| (e.x, e.y, e.z))
            .collect();
        self.apply_edit(midx, all);
        self.selection = new_selection;
    }
}
