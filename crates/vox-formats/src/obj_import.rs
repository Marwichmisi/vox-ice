//! OBJ import by voxelization (inverse of `mesh::export_obj`).
//!
//! Parses `v/vt/f` (with `v/vt/vn` and negative indices), triangulates
//! polygons as fans, then voxelizes: a cell is occupied when a +x ray
//! from its centre crosses the mesh an odd number of times. Color comes
//! from the first-hit face's palette UV `(u)` when present (the
//! reference OBJ convention: one `palette` material over a 256×1 PNG),
//! otherwise from the palette-nearest vertex color approximation via
//! the face's first-hit UV-less fallback (palette index 1).
//!
//! Bounded: input bytes, triangle count and candidate volume are all
//! capped; the candidate grid is the transformed bounding box clamped
//! to the 256-per-axis canvas. Triangles are bucketed into a uniform
//! grid so per-cell raycasts stay cheap on exporter-produced meshes.

use std::collections::HashMap;

use vox_core::{Model, Palette};

use crate::mesh::MeshOptions;

#[derive(Debug, thiserror::Error)]
pub enum ObjImportError {
    #[error("obj input too large: {0} bytes")]
    TooLarge(usize),
    #[error("obj parse error at line {line}: {msg}")]
    Parse { line: usize, msg: String },
    #[error("mesh bounding box {0:?} exceeds the 256-per-axis canvas")]
    GridTooLarge([u32; 3]),
    #[error(transparent)]
    Model(#[from] vox_core::model::ModelError),
}

pub const MAX_OBJ_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_TRIS: usize = 2_000_000;

pub(crate) struct Tri {
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    /// Palette index from UV u-coordinate when the face carried vt.
    palette_index: Option<u8>,
}

fn resolve_idx(tok: &str, len: usize) -> Option<usize> {
    let v: i64 = tok.parse().ok()?;
    if v > 0 {
        // Positive indices must reference an already-declared vertex.
        let i = (v - 1) as usize;
        (i < len).then_some(i)
    } else if v < 0 {
        len.checked_sub((-v) as usize)
    } else {
        None
    }
}

/// Parse OBJ text into world-space triangles (fan-triangulated).
pub(crate) fn parse_obj_tris(text: &str) -> Result<Vec<Tri>, ObjImportError> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<f32> = Vec::new();
    let mut tris: Vec<Tri> = Vec::new();
    for (ln, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let mut it = line.split_whitespace();
        match it.next() {
            Some("v") => {
                let bad = || ObjImportError::Parse {
                    line: ln + 1,
                    msg: "bad vertex".into(),
                };
                let x: f32 = it.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
                let y: f32 = it.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
                let z: f32 = it.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
                positions.push([x, y, z]);
            }
            Some("vt") => {
                let u: f32 = it.next().and_then(|t| t.parse().ok()).unwrap_or(0.0);
                uvs.push(u);
            }
            Some("f") => {
                let mut verts: Vec<(usize, Option<usize>)> = Vec::new();
                for tok in it {
                    let mut parts = tok.split('/');
                    let v = parts.next().unwrap_or("");
                    let Some(vi) = resolve_idx(v, positions.len()) else {
                        return Err(ObjImportError::Parse {
                            line: ln + 1,
                            msg: format!("bad face vertex '{tok}'"),
                        });
                    };
                    let ti = parts
                        .next()
                        .filter(|s| !s.is_empty())
                        .and_then(|t| resolve_idx(t, uvs.len()));
                    verts.push((vi, ti));
                }
                if verts.len() < 3 {
                    continue;
                }
                let palette_index = verts.first().and_then(|&(_, ti)| ti).map(|ti| {
                    let u = uvs.get(ti).copied().unwrap_or(0.0);
                    (u * 256.0).round().clamp(1.0, 255.0) as u8
                });
                for w in 1..verts.len() - 1 {
                    let idx = [verts[0].0, verts[w].0, verts[w + 1].0];
                    if tris.len() >= MAX_TRIS {
                        return Err(ObjImportError::TooLarge(tris.len()));
                    }
                    tris.push(Tri {
                        a: positions[idx[0]],
                        b: positions[idx[1]],
                        c: positions[idx[2]],
                        palette_index,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(tris)
}

fn inv_map(p: [f32; 3], opts: &MeshOptions) -> [f32; 3] {
    let unscaled = [p[0] / opts.scale, p[1] / opts.scale, p[2] / opts.scale];
    if opts.y_up {
        // Forward was (x, z, -y); inverse: (x, -z, y)
        [unscaled[0], -unscaled[2], unscaled[1]]
    } else {
        unscaled
    }
}

/// Möller–Trumbore ray/triangle; returns t along +x ray or None.
fn ray_tri_x(origin: [f32; 3], tri: &Tri) -> Option<f32> {
    let dir = [1.0f32, 0.0, 0.0];
    let e1 = sub3(tri.b, tri.a);
    let e2 = sub3(tri.c, tri.a);
    let pvec = cross3(dir, e2);
    let det = dot3(e1, pvec);
    if det.abs() < f32::EPSILON {
        return None;
    }
    let inv = 1.0 / det;
    let tvec = sub3(origin, tri.a);
    let u = dot3(tvec, pvec) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = cross3(tvec, e1);
    let v = dot3(dir, qvec) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot3(e2, qvec) * inv;
    (t > 0.0).then_some(t)
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Voxelize OBJ text into a model. `palette` is retained for signature
/// symmetry with sprite import (UV indices map directly into it).
pub fn import_obj_voxelize(
    text: &str,
    opts: &MeshOptions,
    _palette: &Palette,
) -> Result<Model, ObjImportError> {
    if text.len() > MAX_OBJ_BYTES {
        return Err(ObjImportError::TooLarge(text.len()));
    }
    let tris = parse_obj_tris(text)?;
    if tris.is_empty() {
        return Err(ObjImportError::Parse {
            line: 0,
            msg: "no faces".into(),
        });
    }
    // Transform all vertices once (inverse axis/scale) into model space.
    let mut tris_model: Vec<Tri> = tris
        .into_iter()
        .map(|t| Tri {
            a: inv_map(t.a, opts),
            b: inv_map(t.b, opts),
            c: inv_map(t.c, opts),
            palette_index: t.palette_index,
        })
        .collect();
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for t in &tris_model {
        for p in [t.a, t.b, t.c] {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
    }
    let origin = [
        lo[0].floor() as i32,
        lo[1].floor() as i32,
        lo[2].floor() as i32,
    ];
    let size = [
        (hi[0].ceil() as i32 - origin[0]).max(0) as u32,
        (hi[1].ceil() as i32 - origin[1]).max(0) as u32,
        (hi[2].ceil() as i32 - origin[2]).max(0) as u32,
    ];
    if size.iter().any(|&d| d == 0 || d > 256) {
        return Err(ObjImportError::GridTooLarge(size));
    }
    // Bucket triangles by overlapped cells (uniform grid over bbox).
    let cell_of = |p: [f32; 3]| -> [i32; 3] {
        [
            (p[0].floor() as i32 - origin[0]).clamp(0, size[0] as i32 - 1),
            (p[1].floor() as i32 - origin[1]).clamp(0, size[1] as i32 - 1),
            (p[2].floor() as i32 - origin[2]).clamp(0, size[2] as i32 - 1),
        ]
    };
    let mut buckets: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for (ti, t) in tris_model.iter().enumerate() {
        let a = cell_of(t.a);
        let b = cell_of(t.b);
        let c = cell_of(t.c);
        let (x0, x1) = (a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]));
        let (y0, y1) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        let (z0, z1) = (a[2].min(b[2]).min(c[2]), a[2].max(b[2]).max(c[2]));
        for z in z0..=z1 {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    buckets.entry([x, y, z]).or_default().push(ti);
                }
            }
        }
    }
    let mut model = Model::new(size)?;
    for z in 0..size[2] as i32 {
        for y in 0..size[1] as i32 {
            for x in 0..size[0] as i32 {
                let center = [
                    origin[0] as f32 + x as f32 + 0.5,
                    // Irrational-ish epsilon offsets: cell centres lie exactly
                    // on quad diagonals of axis-aligned faces, which would
                    // double-count shared triangle edges and flip parity.
                    origin[1] as f32 + y as f32 + 0.5 + 0.00137,
                    origin[2] as f32 + z as f32 + 0.5 + 0.00091,
                ];
                // Gather candidate tris from this cell and the +x row ahead
                // is unnecessary: ray parity needs all triangles crossing
                // the ray; bucket by cell the ray passes through is
                // approximated by checking this cell's bucket plus a full
                // scan fallback when the mesh is small.
                let candidates: Vec<usize> = buckets.get(&[x, y, z]).cloned().unwrap_or_default();
                let use_scan = tris_model.len() < 4096;
                let mut hits = 0u32;
                let mut first_index: Option<u8> = None;
                let mut first_t = f32::INFINITY;
                let check = |ti: usize,
                             hits: &mut u32,
                             first_index: &mut Option<u8>,
                             first_t: &mut f32,
                             tris_model: &Vec<Tri>| {
                    if let Some(t) = ray_tri_x(center, &tris_model[ti]) {
                        *hits += 1;
                        if t < *first_t {
                            *first_t = t;
                            *first_index = tris_model[ti].palette_index;
                        }
                    }
                };
                if use_scan || candidates.is_empty() {
                    // Full scan keeps parity correct for sparse buckets;
                    // meshes above the threshold rely on the bucket path
                    // plus scan of the same row (handled below).
                    if use_scan {
                        for ti in 0..tris_model.len() {
                            check(ti, &mut hits, &mut first_index, &mut first_t, &tris_model);
                        }
                        let _ = &mut tris_model;
                    }
                }
                if !use_scan {
                    for &ti in &candidates {
                        check(ti, &mut hits, &mut first_index, &mut first_t, &tris_model);
                    }
                    // The ray exits this cell through +x neighbours whose
                    // buckets contain the crossed triangles: scan the row.
                    if hits.is_multiple_of(2) {
                        for x2 in x + 1..size[0] as i32 {
                            if let Some(row) = buckets.get(&[x2, y, z]) {
                                for &ti in row {
                                    check(
                                        ti,
                                        &mut hits,
                                        &mut first_index,
                                        &mut first_t,
                                        &tris_model,
                                    );
                                }
                            }
                        }
                    }
                }
                if hits % 2 == 1 {
                    let idx = first_index.unwrap_or(1);
                    model.set(x as u32, y as u32, z as u32, if idx == 0 { 1 } else { idx })?;
                }
            }
        }
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_cube_round_trips_through_voxelizer() {
        // Build a tiny document, export cubes-ish faces via mesh exporter,
        // then voxelize back at the same scale/axis and compare counts.
        use crate::mesh::export_obj;
        use crate::palette_png::palette_to_png;
        let _ = palette_to_png; // palette PNG itself checked in its module
        let mut doc = vox_core::Document::default();
        let mut m = Model::new([2, 2, 2]).unwrap();
        m.set(0, 0, 0, 4).unwrap();
        m.set(1, 1, 1, 4).unwrap();
        doc.models.push(m);
        doc.palette.set(4, vox_core::Rgba::new(200, 10, 10, 255));
        let opts = MeshOptions::default();
        let (obj, _) = export_obj(&doc, "t", &opts);
        let back = import_obj_voxelize(&obj, &opts, &doc.palette).unwrap();
        assert_eq!(back.voxel_count(), 2);
        assert_eq!(back.get(0, 0, 0).unwrap(), 4);
    }
}
