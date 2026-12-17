//! Colour-driven subdivision of one marching-cubes polygon group.
//!
//! Exact rules from REA/Ghidra analysis of the reference `io_mc`
//! polygonizer (`0x14009faf0` and the per-size emitters, documented in
//! `docs/reverse/08-rea-iso2d.md` §3): dispatch is purely by vertex
//! count `n` and by equality of the wrapping-sum colour indices
//! (§3.1); there is no colour-distance threshold. Multi-colour
//! polygons fan around an interior apex, splitting every bichromatic
//! edge at its midpoint into two monochromatic triangles; the n=4
//! alternating masks (5/10) split into two monochromatic quads joined
//! along the segment between the midpoints of the two bichromatic
//! edges. Every emitted vertex is soup-duplicated with its triangle's
//! colour; nothing is interpolated in colour.
//!
//! The mono fan helper (`0x1400a0dd0`), n=5/n=6 mono emitters and
//! n=4 alternating endpoint pairings were re-verified at assembly
//! level in `docs/reverse/10-rea-m-confidence.md` (all [H]): the
//! helper rotates its quad iff `argmin(|p3-p2|) <= argmin(|p1-p0|)`
//! (component argmin, ties to the lower index); n=6 selects a
//! cyclic rotation by the 0.001 opposite-sum/z-tests, then calls
//! the helper on `(w0,w1,w2,w3)` and `(w3,w4,w5,w0)`. The n=3
//! degenerate-dot guard (`0.001`) of the multi-colour branch is
//! still omitted: the centroid fan is used unconditionally, which
//! coincides with the reference on all non-degenerate polygons.

/// One polygon vertex: cell-local position (components in {0, ½, 1})
/// and wrapping-sum colour index (§3.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PolyVertex {
    pub pos: [f32; 3],
    pub col: u8,
}

/// One emitted soup triangle: `(position, colour index)` per vertex.
pub(crate) type PolyTri = [([f32; 3], u8); 3];

fn mid(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        (a[0] + b[0]) * 0.5,
        (a[1] + b[1]) * 0.5,
        (a[2] + b[2]) * 0.5,
    ]
}

fn centroid(verts: &[PolyVertex]) -> [f32; 3] {
    let mut s = [0.0f32; 3];
    for v in verts {
        s[0] += v.pos[0];
        s[1] += v.pos[1];
        s[2] += v.pos[2];
    }
    let n = verts.len() as f32;
    [s[0] / n, s[1] / n, s[2] / n]
}

fn pv(pos: [f32; 3], col: u8) -> ([f32; 3], u8) {
    (pos, col)
}

/// Fan one polygon edge around `apex` (§3.2): one monochromatic
/// triangle for a monochromatic edge, two for a bichromatic edge
/// split at the edge midpoint. The apex is re-emitted per triangle
/// with that triangle's colour.
fn fan_edge(out: &mut Vec<PolyTri>, apex: [f32; 3], a: PolyVertex, b: PolyVertex) {
    if a.col == b.col {
        out.push([pv(apex, a.col), pv(a.pos, a.col), pv(b.pos, b.col)]);
    } else {
        let m = mid(a.pos, b.pos);
        out.push([pv(apex, a.col), pv(a.pos, a.col), pv(m, a.col)]);
        out.push([pv(apex, b.col), pv(m, b.col), pv(b.pos, b.col)]);
    }
}

fn fan_around(out: &mut Vec<PolyTri>, verts: &[PolyVertex], apex: [f32; 3]) {
    let n = verts.len();
    for i in 0..n {
        fan_edge(out, apex, verts[i], verts[(i + 1) % n]);
    }
}

/// Quad helper (`0x14009ff00`): fixed diagonal `(q0, q2)`.
fn quad_fixed(out: &mut Vec<PolyTri>, q: [PolyVertex; 4]) {
    out.push([
        pv(q[0].pos, q[0].col),
        pv(q[1].pos, q[1].col),
        pv(q[2].pos, q[2].col),
    ]);
    out.push([
        pv(q[0].pos, q[0].col),
        pv(q[2].pos, q[2].col),
        pv(q[3].pos, q[3].col),
    ]);
}

/// Component argmin with ties to the lower index (REA 10 §2.2:
/// `CMOVBE` chains in `0x1400a0dd0`).
fn argmin3(d: [f32; 3]) -> u32 {
    if d[0] <= d[1] && d[0] <= d[2] {
        0
    } else if d[1] <= d[2] {
        1
    } else {
        2
    }
}

fn abs_diff(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        (a[0] - b[0]).abs(),
        (a[1] - b[1]).abs(),
        (a[2] - b[2]).abs(),
    ]
}

/// Mono fan helper (`0x1400a0dd0`, REA 10 §2.2 [H]): rotates the
/// quad to `(p3,p0,p1,p2)` iff `argmin(|p3-p2|) <= argmin(|p1-p0|)`,
/// then tail-calls the fixed quad helper.
fn mono_fan(out: &mut Vec<PolyTri>, q: [PolyVertex; 4]) {
    let a_edge = abs_diff(q[1].pos, q[0].pos);
    let b_edge = abs_diff(q[3].pos, q[2].pos);
    if argmin3(b_edge) <= argmin3(a_edge) {
        quad_fixed(out, [q[3], q[0], q[1], q[2]]);
    } else {
        quad_fixed(out, q);
    }
}

fn tri(out: &mut Vec<PolyTri>, a: PolyVertex, b: PolyVertex, c: PolyVertex) {
    out.push([pv(a.pos, a.col), pv(b.pos, b.col), pv(c.pos, c.col)]);
}

/// Alternating n=4 masks (5 = `a a b b`, 10 = `a b b a`): split into
/// two monochromatic quads joined along the segment between the
/// midpoints of the two bichromatic (opposite) edges (§3.2).
fn alternating_quad(out: &mut Vec<PolyTri>, v: &[PolyVertex], mask: u32) {
    if mask == 0b0101 {
        // Bichromatic edges: (v1,v2) and (v3,v0).
        let m12 = mid(v[1].pos, v[2].pos);
        let m30 = mid(v[3].pos, v[0].pos);
        quad_fixed(
            out,
            [
                v[0],
                v[1],
                PolyVertex {
                    pos: m12,
                    col: v[0].col,
                },
                PolyVertex {
                    pos: m30,
                    col: v[0].col,
                },
            ],
        );
        quad_fixed(
            out,
            [
                v[2],
                v[3],
                PolyVertex {
                    pos: m30,
                    col: v[2].col,
                },
                PolyVertex {
                    pos: m12,
                    col: v[2].col,
                },
            ],
        );
    } else {
        // mask == 0b1010: bichromatic edges (v0,v1) and (v2,v3).
        let m01 = mid(v[0].pos, v[1].pos);
        let m23 = mid(v[2].pos, v[3].pos);
        quad_fixed(
            out,
            [
                v[1],
                v[2],
                PolyVertex {
                    pos: m23,
                    col: v[1].col,
                },
                PolyVertex {
                    pos: m01,
                    col: v[1].col,
                },
            ],
        );
        quad_fixed(
            out,
            [
                v[3],
                v[0],
                PolyVertex {
                    pos: m01,
                    col: v[3].col,
                },
                PolyVertex {
                    pos: m23,
                    col: v[3].col,
                },
            ],
        );
    }
}

/// Subdivide one polygon group (table order, `n` in 3..=6) into
/// monochromatic soup triangles per §3.2/§3.3.
pub(crate) fn subdivide(verts: &[PolyVertex]) -> Vec<PolyTri> {
    let mut out = Vec::new();
    let n = verts.len();
    if n < 3 {
        return out;
    }
    // Monochromatic: single colour, fan shapes per size (§3.2).
    if verts.iter().all(|v| v.col == verts[0].col) {
        match n {
            3 => tri(&mut out, verts[0], verts[1], verts[2]),
            4 => quad_fixed(&mut out, [verts[0], verts[1], verts[2], verts[3]]),
            5 => {
                tri(&mut out, verts[0], verts[1], verts[4]);
                mono_fan(&mut out, [verts[1], verts[2], verts[3], verts[4]]);
            }
            6 => {
                // REA 10 §2.4 [H]: opposite-sum test, then cyclic
                // rotation by the z-tests, then two helper calls.
                let v: [PolyVertex; 6] =
                    [verts[0], verts[1], verts[2], verts[3], verts[4], verts[5]];
                let s1 = [
                    v[1].pos[0] + v[4].pos[0],
                    v[1].pos[1] + v[4].pos[1],
                    v[1].pos[2] + v[4].pos[2],
                ];
                let s0 = [
                    v[0].pos[0] + v[3].pos[0],
                    v[0].pos[1] + v[3].pos[1],
                    v[0].pos[2] + v[3].pos[2],
                ];
                let w: [PolyVertex; 6] = if s0.iter().zip(&s1).any(|(a, b)| (a - b).abs() > 0.001) {
                    v
                } else if (v[2].pos[2] - v[1].pos[2]).abs() >= 0.001 {
                    if (v[3].pos[2] - v[2].pos[2]).abs() >= 0.001 {
                        [v[5], v[0], v[1], v[2], v[3], v[4]]
                    } else {
                        [v[1], v[2], v[3], v[4], v[5], v[0]]
                    }
                } else {
                    v
                };
                mono_fan(&mut out, [w[0], w[1], w[2], w[3]]);
                mono_fan(&mut out, [w[3], w[4], w[5], w[0]]);
            }
            _ => {
                // n > 6 does not occur in the MC table; fan from v0.
                for i in 1..n - 1 {
                    tri(&mut out, verts[0], verts[i], verts[i + 1]);
                }
            }
        }
        return out;
    }
    // Multi-colour: equality mask, LSB-first (§3.2).
    let mut mask: u32 = 0;
    for i in 0..n {
        if verts[i].col == verts[(i + 1) % n].col {
            mask |= 1 << i;
        }
    }
    match n {
        4 if mask == 0b0101 || mask == 0b1010 => alternating_quad(&mut out, verts, mask),
        5 => {
            // Ear at v0 fans around mid(v1,v4); the chain v1..v4
            // around the cell centre (§3.3). The reference `1e-06`
            // guard only selects the case mid(v1,v4) == centre,
            // where both apexes coincide in exact arithmetic.
            let ear = mid(verts[1].pos, verts[4].pos);
            let centre = [0.5f32; 3];
            for i in 0..n {
                let apex = if i == 0 || i == 4 { ear } else { centre };
                fan_edge(&mut out, apex, verts[i], verts[(i + 1) % n]);
            }
        }
        6 => fan_around(&mut out, verts, [0.5f32; 3]),
        3 => {
            // REA n=3 emitter (0x1400a0010, decompiled in Evidence
            // ev_a64c3aed…): centroid fan iff |(v1-v0).(v2-v0)| >=
            // 0.001; otherwise a midpoint fan around mid(v1,v2)
            // dispatched on the colour equalities (see below).
            let (v0, v1, v2) = (verts[0], verts[1], verts[2]);
            let dot = (v1.pos[0] - v0.pos[0]) * (v2.pos[0] - v0.pos[0])
                + (v1.pos[1] - v0.pos[1]) * (v2.pos[1] - v0.pos[1])
                + (v1.pos[2] - v0.pos[2]) * (v2.pos[2] - v0.pos[2]);
            if dot.abs() >= 0.001 {
                fan_around(&mut out, verts, centroid(verts));
            } else {
                let u = mid(v1.pos, v2.pos);
                let m01 = mid(v0.pos, v1.pos);
                let m20 = mid(v2.pos, v0.pos);
                let (c0, c1, c2) = (v0.col, v1.col, v2.col);
                if c0 != c1 {
                    out.push([pv(u, c0), pv(v0.pos, c0), pv(m01, c0)]);
                    out.push([pv(u, c1), pv(m01, c1), pv(v1.pos, c1)]);
                } else {
                    out.push([pv(u, c0), pv(v0.pos, c0), pv(v1.pos, c0)]);
                }
                if c0 != c2 {
                    out.push([pv(u, c2), pv(v2.pos, c2), pv(m20, c2)]);
                    out.push([pv(u, c0), pv(m20, c0), pv(v0.pos, c0)]);
                } else {
                    out.push([pv(u, c2), pv(v2.pos, c2), pv(v0.pos, c2)]);
                }
            }
        }
        // n=4 (non-alternating): polygon centroid fan.
        _ => fan_around(&mut out, verts, centroid(verts)),
    }
    out
}

#[cfg(test)]
mod tests;
