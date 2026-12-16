//! Mesh exports: Wavefront OBJ (+MTL + palette PNG) and ASCII PLY.
//!
//! Format anchors (observed literals in the reference binary, audit §02):
//! OBJ uses one material named `palette`, a `map_Kd` palette PNG (256×1),
//! `v/vn/vt/f` triples; PLY is ASCII 1.0 with `property uchar red/green/blue`
//! and `property list uchar int vertex_index` faces. Coordinate conversions
//! are explicit options (`io_obj`/`io_ply` in the reference config):
//! `XYZ` = Z-up passthrough, `XZ-Y` = Y-up `(x, z, -y)` (a proper rotation).
//!
//! Voxel faces between two occupied voxels are culled. Marching-cubes
//! smoothing (`mc`) is a separate, later exporter — this module exports
//! exact voxel cubes, it does not pretend to be an isosurface.

use std::collections::HashMap;

use vox_core::{Document, Model};

/// Shared export options (mirror the reference `io_obj`/`io_ply` blocks).
#[derive(Clone, Copy, Debug)]
pub struct MeshOptions {
    pub scale: f32,
    /// true = `XZ-Y` (Y-up), false = `XYZ` (Z-up).
    pub y_up: bool,
    /// true = clockwise winding (reference `cw = 1`).
    pub cw: bool,
    /// true = export model-local coordinates (ignore scene transforms);
    /// false = world-space objects (reference default).
    pub local_space: bool,
    /// true = greedily merge coplanar adjacent faces of equal palette
    /// index into rectangles (reference `io_obj` merge option).
    /// REA (`docs/reverse/08-rea-iso2d.md` §5): constructor default
    /// `merge = 1` and shipped `io_obj` config `merge = 1`, hence
    /// the library default is `true`.
    pub merge_faces: bool,
}

impl Default for MeshOptions {
    fn default() -> Self {
        Self {
            scale: 0.1,
            y_up: true,
            cw: false,
            local_space: false,
            merge_faces: true,
        }
    }
}

pub(crate) fn map_point(p: [i32; 3], y_up: bool) -> [i32; 3] {
    let [x, y, z] = p;
    if y_up {
        [x, z, -y]
    } else {
        [x, y, z]
    }
}

fn fmt_coord(p: [i32; 3], y_up: bool, scale: f32) -> (f32, f32, f32) {
    let m = map_point(p, y_up);
    (
        m[0] as f32 * scale,
        m[1] as f32 * scale,
        m[2] as f32 * scale,
    )
}

/// The six faces of a unit cube at integer corner offsets, CCW from outside.
/// Each face: (neighbour delta, 4 corner offsets in winding order).
pub(crate) const FACES: [([i32; 3], [[i32; 3]; 4]); 6] = [
    ([0, 0, 1], [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]),
    ([0, 0, -1], [[0, 1, 0], [1, 1, 0], [1, 0, 0], [0, 0, 0]]),
    ([1, 0, 0], [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]]),
    ([-1, 0, 0], [[0, 1, 0], [0, 0, 0], [0, 0, 1], [0, 1, 1]]),
    ([0, 1, 0], [[1, 1, 0], [0, 1, 0], [0, 1, 1], [1, 1, 1]]),
    ([0, -1, 0], [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]]),
];

fn neighbor(model: &Model, x: i32, y: i32, z: i32) -> u8 {
    let [sx, sy, sz] = model.size();
    if x < 0 || y < 0 || z < 0 || x as u32 >= sx || y as u32 >= sy || z as u32 >= sz {
        return 0;
    }
    model.get(x as u32, y as u32, z as u32).unwrap_or(0)
}

/// One emitted quad: four corner points (pre-transform integer lattice),
/// the palette index of the owning voxel, and the outward normal delta.
struct Quad {
    corners: [[i32; 3]; 4],
    index: u8,
    normal: [i32; 3],
    /// Owning voxel cell (needed by greedy face merging).
    cell: [i32; 3],
}

fn collect_quads(model: &Model) -> Vec<Quad> {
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
fn merge_quads(quads: Vec<Quad>) -> Vec<Quad> {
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

fn maybe_flip(pts: &mut [[i32; 3]; 4], flip: bool) {
    if flip {
        pts.reverse();
    }
}

/// Copy of `model` (same size) restricted to the selected voxels;
/// used by selection-only mesh exports (reference io selection mode).
pub fn selection_model(
    model: &Model,
    selection: &std::collections::HashSet<(u8, u8, u8)>,
) -> Model {
    let mut out = Model::new(model.size()).expect("same size as source model");
    for v in model.voxels() {
        if selection.contains(&(v.x, v.y, v.z)) {
            let _ = out.set(v.x as u32, v.y as u32, v.z as u32, v.index);
        }
    }
    out
}

/// Export the whole document (all models at their own origin) as OBJ.
/// Returns (obj_text, mtl_text); the palette PNG comes from
/// [`crate::palette_png::palette_to_png`].
pub fn export_obj(doc: &Document, name: &str, opts: &MeshOptions) -> (String, String) {
    let mut obj = String::from("# Vox Ice OBJ export (MagicaVoxel-compatible conventions)\n");
    obj.push_str(&format!("mtllib {name}.mtl\n"));
    let mut mtl = String::from("# Vox Ice palette material\nnewmtl palette\nKa 1.000 1.000 1.000\nKd 1.000 1.000 1.000\nKs 0.000 0.000 0.000\n");
    mtl.push_str(&format!("map_Kd {name}.png\n"));
    // Palette UVs: one texcoord per palette index 1..=255 on the 256x1 line.
    for idx in 1..=255u16 {
        let u = (idx as f32 - 0.5) / 256.0;
        obj.push_str(&format!("vt {u:.6} 0.500000\n"));
    }

    // Object list: (model, rotation, translation, object name).
    // Scene-aware when a scene graph is present (world positions,
    // per-object `o` lines), like the reference exporter.
    struct ObjItem<'a> {
        model: &'a Model,
        rot: [[i32; 3]; 3],
        trans: [i32; 3],
        label: String,
    }
    let graph = vox_core::scene::parse_scene(&doc.raw_chunks).ok();
    let mut items: Vec<ObjItem> = Vec::new();
    let identity = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
    if let Some(g) = &graph {
        if !g.nodes.is_empty() && !opts.local_space {
            type ObjTransform = ([[i32; 3]; 3], [i32; 3], String);
            let mut by_child: std::collections::HashMap<i32, ObjTransform> =
                std::collections::HashMap::new();
            for n in &g.nodes {
                if let vox_core::scene::Node::Transform {
                    id,
                    child_id,
                    frames,
                    ..
                } = n
                {
                    let f = frames.first();
                    by_child.insert(
                        *child_id,
                        (
                            f.map(|f| f.rotation).unwrap_or(identity),
                            f.map(|f| f.translation).unwrap_or([0; 3]),
                            n.name().unwrap_or("").to_string(),
                        ),
                    );
                    let _ = id;
                }
            }
            for n in &g.nodes {
                if let vox_core::scene::Node::Shape { id, models, .. } = n {
                    let Some(&(mid, _)) = models.first() else {
                        continue;
                    };
                    let Some(model) = doc.models.get(mid as usize) else {
                        continue;
                    };
                    let (rot, trans, tname) =
                        by_child
                            .get(id)
                            .cloned()
                            .unwrap_or((identity, [0; 3], String::new()));
                    let label = n
                        .name()
                        .map(|s| s.to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(tname);
                    let label = if label.is_empty() {
                        format!("{name}-{mid}-{id}")
                    } else {
                        label
                    };
                    items.push(ObjItem {
                        model,
                        rot,
                        trans,
                        label,
                    });
                }
            }
        }
    }
    if items.is_empty() {
        for (i, m) in doc.models.iter().enumerate() {
            items.push(ObjItem {
                model: m,
                rot: identity,
                trans: [0; 3],
                label: format!("{name}-{i}"),
            });
        }
    }

    let mut verts: HashMap<[i32; 3], usize> = HashMap::new();
    let mut normals: HashMap<[i32; 3], usize> = HashMap::new();
    let mut normal_lines: Vec<String> = Vec::new();
    let mut faces_text = String::new();
    for item in &items {
        faces_text.push_str(&format!("o {}\n", item.label));
        let quads = collect_quads(item.model);
        let quads = if opts.merge_faces {
            merge_quads(quads)
        } else {
            quads
        };
        for mut q in quads {
            maybe_flip(&mut q.corners, opts.cw);
            // Transform normal by rotation, then axis-map.
            let nd = [
                item.rot[0][0] * q.normal[0]
                    + item.rot[0][1] * q.normal[1]
                    + item.rot[0][2] * q.normal[2],
                item.rot[1][0] * q.normal[0]
                    + item.rot[1][1] * q.normal[1]
                    + item.rot[1][2] * q.normal[2],
                item.rot[2][0] * q.normal[0]
                    + item.rot[2][1] * q.normal[1]
                    + item.rot[2][2] * q.normal[2],
            ];
            let nkey = map_point(nd, opts.y_up);
            let normal_id = match normals.get(&nkey) {
                Some(&id) => id,
                None => {
                    let id = normals.len() + 1;
                    normals.insert(nkey, id);
                    normal_lines.push(format!("vn {} {} {}\n", nkey[0], nkey[1], nkey[2]));
                    id
                }
            };
            let mut ids = [0usize; 4];
            for (i, corner) in q.corners.iter().enumerate() {
                let world = [
                    item.rot[0][0] * corner[0]
                        + item.rot[0][1] * corner[1]
                        + item.rot[0][2] * corner[2]
                        + item.trans[0],
                    item.rot[1][0] * corner[0]
                        + item.rot[1][1] * corner[1]
                        + item.rot[1][2] * corner[2]
                        + item.trans[1],
                    item.rot[2][0] * corner[0]
                        + item.rot[2][1] * corner[1]
                        + item.rot[2][2] * corner[2]
                        + item.trans[2],
                ];
                let key = map_point(world, opts.y_up);
                ids[i] = match verts.get(&key) {
                    Some(&id) => id,
                    None => {
                        let id = verts.len() + 1;
                        verts.insert(key, id);
                        id
                    }
                };
            }
            let vt = q.index as usize;
            faces_text.push_str(&format!(
                "f {}/{vt}/{normal_id} {}/{vt}/{normal_id} {}/{vt}/{normal_id} {}/{vt}/{normal_id}\n",
                ids[0], ids[1], ids[2], ids[3]
            ));
        }
    }
    // Normal lines must precede faces in OBJ? They can appear anywhere
    // before use; emit them before the vert block for tidiness.
    for line in &normal_lines {
        obj.push_str(line);
    }
    let mut ordered: Vec<([i32; 3], usize)> = verts.into_iter().collect();
    ordered.sort_by_key(|&(_, id)| id);
    for (p, _) in &ordered {
        let (x, y, z) = fmt_coord(*p, false, opts.scale); // already mapped key
        obj.push_str(&format!("v {x:.6} {y:.6} {z:.6}\n"));
    }
    obj.push_str("usemtl palette\n");
    obj.push_str(&faces_text);
    (obj, mtl)
}

/// Export as ASCII PLY with per-vertex colors taken from the palette.
/// Vertices are keyed by (point, color) because PLY colors live on vertices.
pub fn export_ply(doc: &Document, opts: &MeshOptions) -> String {
    let mut verts: HashMap<([i32; 3], u8), usize> = HashMap::new();
    let mut faces: Vec<([usize; 4], u8)> = Vec::new();
    let mut vert_lines: Vec<String> = Vec::new();
    for model in &doc.models {
        let quads = collect_quads(model);
        let quads = if opts.merge_faces {
            merge_quads(quads)
        } else {
            quads
        };
        for mut q in quads {
            maybe_flip(&mut q.corners, opts.cw);
            let mut ids = [0usize; 4];
            for (i, corner) in q.corners.iter().enumerate() {
                let key = (map_point(*corner, opts.y_up), q.index);
                let id = *verts.entry(key).or_insert_with(|| {
                    let c = doc.palette.get(q.index);
                    let (x, y, z) = fmt_coord(key.0, false, opts.scale);
                    vert_lines.push(format!("{x:.6} {y:.6} {z:.6} {} {} {}", c.r, c.g, c.b));
                    vert_lines.len() - 1
                });
                ids[i] = id;
            }
            faces.push((ids, q.index));
        }
    }
    let mut ply = String::from("ply\nformat ascii 1.0\ncomment : Vox Ice exporter\n");
    ply.push_str(&format!("element vertex {}\n", vert_lines.len()));
    ply.push_str("property float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\n");
    ply.push_str(&format!("element face {}\n", faces.len()));
    ply.push_str("property list uchar int vertex_index\nend_header\n");
    for line in &vert_lines {
        ply.push_str(line);
        ply.push('\n');
    }
    for (ids, _) in &faces {
        ply.push_str(&format!("4 {} {} {} {}\n", ids[0], ids[1], ids[2], ids[3]));
    }
    ply
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::Rgba;

    fn tiny_doc() -> Document {
        let mut doc = Document::default();
        let mut m = Model::new([1, 1, 1]).unwrap();
        m.set(0, 0, 0, 3).unwrap();
        doc.models.push(m);
        doc.palette.set(3, Rgba::new(255, 0, 0, 255));
        doc
    }

    #[test]
    fn single_cube_obj_has_six_faces_and_eight_verts() {
        let (obj, mtl) = export_obj(&tiny_doc(), "tiny", &MeshOptions::default());
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 8);
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 6);
        assert!(obj.contains("usemtl palette"));
        assert!(mtl.contains("map_Kd tiny.png"));
    }

    #[test]
    fn adjacent_voxels_cull_shared_face() {
        let mut doc = tiny_doc();
        doc.models[0] = Model::new([2, 1, 1]).unwrap();
        doc.models[0].set(0, 0, 0, 3).unwrap();
        doc.models[0].set(1, 0, 0, 3).unwrap();
        let (obj, _) = export_obj(
            &doc,
            "pair",
            &MeshOptions {
                merge_faces: false,
                ..Default::default()
            },
        );
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 10);
    }

    #[test]
    fn merge_faces_collapses_coplanar_equal_color() {
        // 3x3x1 plate, single colour: merged surface = 6 rectangles
        // (top, bottom, 4 sides), 8 corner vertices.
        let mut doc = Document::default();
        let mut m = Model::new([3, 3, 1]).unwrap();
        for y in 0..3 {
            for x in 0..3 {
                m.set(x, y, 0, 3).unwrap();
            }
        }
        doc.models.push(m);
        doc.palette.set(3, Rgba::new(255, 0, 0, 255));
        let merged = MeshOptions {
            merge_faces: true,
            ..Default::default()
        };
        let (obj, _) = export_obj(&doc, "plate", &merged);
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 6);
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 8);
        // Distinct colours never merge across the colour boundary:
        // two side-by-side voxels -> 10 faces even when merging.
        let mut doc2 = tiny_doc();
        doc2.models[0] = Model::new([2, 1, 1]).unwrap();
        doc2.models[0].set(0, 0, 0, 3).unwrap();
        doc2.models[0].set(1, 0, 0, 4).unwrap();
        doc2.palette.set(4, Rgba::new(0, 255, 0, 255));
        let (obj2, _) = export_obj(&doc2, "pair2", &merged);
        assert_eq!(obj2.lines().filter(|l| l.starts_with("f ")).count(), 10);
        // PLY honours the same option.
        let ply = export_ply(&doc, &merged);
        assert!(ply.contains("element face 6"), "{ply}");
    }

    #[test]
    fn selection_model_restricts_to_selected_voxels() {
        let mut m = Model::new([3, 1, 1]).unwrap();
        m.set(0, 0, 0, 3).unwrap();
        m.set(1, 0, 0, 3).unwrap();
        m.set(2, 0, 0, 3).unwrap();
        let sel: std::collections::HashSet<(u8, u8, u8)> =
            [(1, 0, 0), (2, 0, 0)].into_iter().collect();
        let sub = selection_model(&m, &sel);
        assert_eq!(sub.voxel_count(), 2);
        assert_eq!(sub.get(0, 0, 0).unwrap(), 0);
        assert_eq!(sub.get(1, 0, 0).unwrap(), 3);
    }

    #[test]
    fn ply_header_and_counts() {
        let ply = export_ply(&tiny_doc(), &MeshOptions::default());
        assert!(ply.contains("format ascii 1.0"));
        assert!(ply.contains("element vertex 8"));
        assert!(ply.contains("element face 6"));
        assert!(ply.contains("255 0 0"));
    }
}
