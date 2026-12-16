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

mod merge;

use merge::{collect_quads, merge_quads};

/// Shared export options (mirror the reference `io_obj`/`io_ply` blocks).
#[derive(Clone, Copy, Debug)]
pub struct MeshOptions {
    pub scale: f32,
    /// true = `XZ-Y` (Y-up), false = `XYZ` (Z-up). Legacy switch;
    /// overridden by `axis` when set.
    pub y_up: bool,
    /// Explicit axis map (reference `axis` key). `None` falls back
    /// to the `y_up` legacy mapping.
    pub axis: Option<AxisMap>,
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

/// Axis permutation + signs for mesh export (reference `axis`
/// key: up to three axis letters X/Y/Z, each with an optional
/// `-`/`+` prefix, e.g. `XZ-Y`). Improper maps (det < 0) flip
/// face winding, XORed with the `cw` option like the reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisMap {
    pub perm: [usize; 3],
    pub sign: [i32; 3],
}

impl AxisMap {
    /// Identity (`XYZ`).
    pub fn xyz() -> Self {
        Self {
            perm: [0, 1, 2],
            sign: [1, 1, 1],
        }
    }

    /// Y-up (`XZ-Y`): the historical `y_up` mapping.
    pub fn xz_y() -> Self {
        Self {
            perm: [0, 2, 1],
            sign: [1, 1, -1],
        }
    }

    /// Parse the reference axis syntax (`XZ-Y`, `xyz`, `-ZXY`...).
    /// Exactly three distinct axis letters are required.
    pub fn parse(s: &str) -> Option<Self> {
        let mut perm = [usize::MAX; 3];
        let mut sign = [1i32; 3];
        let mut out = 0usize;
        let mut cur_sign = 1i32;
        for c in s.chars() {
            match c {
                '-' => cur_sign = -1,
                '+' => cur_sign = 1,
                _ => {
                    let idx = match c.to_ascii_uppercase() {
                        'X' => 0,
                        'Y' => 1,
                        'Z' => 2,
                        _ => return None,
                    };
                    if out >= 3 || perm.contains(&idx) {
                        return None;
                    }
                    perm[out] = idx;
                    sign[out] = cur_sign;
                    out += 1;
                    cur_sign = 1;
                }
            }
        }
        if out != 3 {
            return None;
        }
        Some(Self { perm, sign })
    }

    /// True when the map reverses handedness (det < 0).
    pub fn is_improper(&self) -> bool {
        let mut inversions = 0u32;
        for i in 0..3 {
            for j in i + 1..3 {
                if self.perm[i] > self.perm[j] {
                    inversions += 1;
                }
            }
        }
        let perm_sign = if inversions.is_multiple_of(2) { 1 } else { -1 };
        let sign_prod = self.sign[0] * self.sign[1] * self.sign[2];
        perm_sign * sign_prod < 0
    }

    pub fn apply_i32(self, p: [i32; 3]) -> [i32; 3] {
        [
            self.sign[0] * p[self.perm[0]],
            self.sign[1] * p[self.perm[1]],
            self.sign[2] * p[self.perm[2]],
        ]
    }

    pub fn apply_f32(self, p: [f32; 3]) -> [f32; 3] {
        [
            self.sign[0] as f32 * p[self.perm[0]],
            self.sign[1] as f32 * p[self.perm[1]],
            self.sign[2] as f32 * p[self.perm[2]],
        ]
    }
}

impl Default for MeshOptions {
    fn default() -> Self {
        Self {
            scale: 0.1,
            y_up: true,
            axis: None,
            cw: false,
            local_space: false,
            merge_faces: true,
        }
    }
}

impl MeshOptions {
    /// Effective axis map: explicit `axis`, else legacy `y_up`.
    pub fn eff_axis(&self) -> AxisMap {
        self.axis.unwrap_or(if self.y_up {
            AxisMap::xz_y()
        } else {
            AxisMap::xyz()
        })
    }

    /// Effective face-winding flip: `cw` XOR axis handedness.
    pub fn eff_flip(&self) -> bool {
        self.cw ^ self.eff_axis().is_improper()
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
            maybe_flip(&mut q.corners, opts.eff_flip());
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
            let nkey = opts.eff_axis().apply_i32(nd);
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
                let key = opts.eff_axis().apply_i32(world);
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
            maybe_flip(&mut q.corners, opts.eff_flip());
            let mut ids = [0usize; 4];
            for (i, corner) in q.corners.iter().enumerate() {
                let key = (opts.eff_axis().apply_i32(*corner), q.index);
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
mod tests;
