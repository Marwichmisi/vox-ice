//! Greedy coplanar quad merging for mesh exports (extracted from
//! mesh.rs; behaviour unchanged).

use std::collections::HashMap;

use vox_core::Model;

use super::{neighbor, FACES};

pub(super) struct Quad {
    pub(super) corners: [[i32; 3]; 4],
    pub(super) index: u8,
    pub(super) normal: [i32; 3],
    /// Owning voxel cell (needed by greedy face merging).
    pub(super) cell: [i32; 3],
}

pub(super) fn collect_quads(model: &Model) -> Vec<Quad> {
    let mut quads = Vec::new();
    for v in model.voxels() {
        let (x, y, z) = (v.x as i32, v.y as i32, v.z as i32);
        for &(delta, corners) in &FACES {
            if neighbor(model, x + delta[0], y + delta[1], z + delta[2]) != 0 {
                continue;
            }
            let mut pts = [[0i32; 3]; 4];
            for (i, c) in corners.iter().enumerate() {
                pts[i] = [x + c[0], y + c[1], z + c[2]];
            }
            quads.push(Quad {
                corners: pts,
                index: v.index,
                normal: delta,
                cell: [x, y, z],
            });
        }
    }
    quads
}

/// Greedy coplanar merge: group unit quads by (normal, plane, palette
/// index), then expand maximal rectangles per slice. Winding of the
/// source face template is preserved on merged rectangles.
pub(super) fn merge_quads(quads: Vec<Quad>) -> Vec<Quad> {
    use std::collections::HashSet;
    // (axis, plane coord, index, in-plane axis A, in-plane axis B)
    type SliceKey = ([i32; 3], i32, u8);
    let mut groups: HashMap<SliceKey, HashSet<(i32, i32)>> = HashMap::new();
    let mut templates: HashMap<[i32; 3], [[i32; 3]; 4]> = HashMap::new();
    for q in &quads {
        let axis = (0..3).find(|&a| q.normal[a] != 0).unwrap();
        let plane = q.corners[0][axis];
        let others: Vec<usize> = (0..3).filter(|&a| a != axis).collect();
        groups
            .entry((q.normal, plane, q.index))
            .or_default()
            .insert((q.cell[others[0]], q.cell[others[1]]));
        templates
            .entry(q.normal)
            .or_insert_with(|| FACES.iter().find(|f| f.0 == q.normal).unwrap().1);
        let _ = axis;
    }
    let mut out = Vec::new();
    for ((normal, plane, index), cells) in groups {
        let axis = (0..3).find(|&a| normal[a] != 0).unwrap();
        let others: Vec<usize> = (0..3).filter(|&a| a != axis).collect();
        let (a_ax, b_ax) = (others[0], others[1]);
        let tpl = templates[&normal];
        let mut remaining: HashSet<(i32, i32)> = cells;
        let mut sorted: Vec<(i32, i32)> = remaining.iter().copied().collect();
        sorted.sort();
        for &(u0, v0) in &sorted {
            if !remaining.contains(&(u0, v0)) {
                continue;
            }
            // Expand along A (ea direction axis) as far as possible.
            // Cell coordinates here are (a_ax, b_ax); ea may run along
            // either, so expand in cell space along the ea component.
            let (mut w, mut h) = (1i32, 1i32);
            // Width along first cell coordinate.
            while remaining.contains(&(u0 + w, v0)) {
                w += 1;
            }
            // Height along second, only while the full row segment holds.
            'grow: while {
                let vv = v0 + h;
                (0..w).all(|d| remaining.contains(&(u0 + d, vv)))
            } {
                h += 1;
                if h > 4096 {
                    break 'grow;
                }
            }
            for du in 0..w {
                for dv in 0..h {
                    remaining.remove(&(u0 + du, v0 + dv));
                }
            }
            // Merged corners: affine map of the unit template onto the
            // rectangle extent (offset 0 -> lo, 1 -> hi per in-plane
            // axis). This preserves template winding for every face,
            // including templates whose first edge runs negatively.
            let lattice = |cu: i32, cv: i32| {
                let mut pt = [0i32; 3];
                pt[axis] = plane;
                pt[a_ax] = cu;
                pt[b_ax] = cv;
                pt
            };
            let corners = [
                lattice(
                    if tpl[0][a_ax] == 0 { u0 } else { u0 + w },
                    if tpl[0][b_ax] == 0 { v0 } else { v0 + h },
                ),
                lattice(
                    if tpl[1][a_ax] == 0 { u0 } else { u0 + w },
                    if tpl[1][b_ax] == 0 { v0 } else { v0 + h },
                ),
                lattice(
                    if tpl[2][a_ax] == 0 { u0 } else { u0 + w },
                    if tpl[2][b_ax] == 0 { v0 } else { v0 + h },
                ),
                lattice(
                    if tpl[3][a_ax] == 0 { u0 } else { u0 + w },
                    if tpl[3][b_ax] == 0 { v0 } else { v0 + h },
                ),
            ];
            let mut cell = [0i32; 3];
            cell[a_ax] = u0;
            cell[b_ax] = v0;
            out.push(Quad {
                corners,
                index,
                normal,
                cell,
            });
        }
    }
    out
}
