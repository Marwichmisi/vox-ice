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
        // n=3 and n=4 (non-alternating): polygon centroid fan.
        _ => fan_around(&mut out, verts, centroid(verts)),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32, z: f32, col: u8) -> PolyVertex {
        PolyVertex {
            pos: [x, y, z],
            col,
        }
    }

    fn square(cols: [u8; 4]) -> Vec<PolyVertex> {
        vec![
            v(0.0, 0.0, 0.0, cols[0]),
            v(1.0, 0.0, 0.0, cols[1]),
            v(1.0, 1.0, 0.0, cols[2]),
            v(0.0, 1.0, 0.0, cols[3]),
        ]
    }

    fn area_z(tris: &[PolyTri]) -> f32 {
        tris.iter()
            .map(|t| {
                let (a, b, c) = (t[0].0, t[1].0, t[2].0);
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() * 0.5
            })
            .sum()
    }

    fn all_mono(tris: &[PolyTri]) -> bool {
        tris.iter().all(|t| t[0].1 == t[1].1 && t[1].1 == t[2].1)
    }

    #[test]
    fn mono_fan_shapes() {
        let t3 = subdivide(&[
            v(0.0, 0.0, 0.0, 7),
            v(1.0, 0.0, 0.0, 7),
            v(0.0, 1.0, 0.0, 7),
        ]);
        assert_eq!(t3.len(), 1);
        let t4 = subdivide(&square([7, 7, 7, 7]));
        assert_eq!(t4.len(), 2);
        assert!((area_z(&t4) - 1.0).abs() < 1e-6);
        let penta = vec![
            v(0.0, 0.0, 0.0, 7),
            v(1.0, 0.0, 0.0, 7),
            v(1.0, 1.0, 0.0, 7),
            v(0.5, 1.0, 0.5, 7),
            v(0.0, 1.0, 0.0, 7),
        ];
        assert_eq!(subdivide(&penta).len(), 3, "n=5 mono: ear + quad");
        let hexa: Vec<_> = (0..6).map(|i| v(i as f32 * 0.1, 0.0, 0.0, 7)).collect();
        assert_eq!(subdivide(&hexa).len(), 4, "n=6 mono: two helper quads");
    }

    #[test]
    fn multi_centroid_fan_splits_bichromatic_edges() {
        // n=3, colours a b b: 2 bichromatic edges -> 2+1+2 tris.
        let tri3 = vec![
            v(0.0, 0.0, 0.0, 1),
            v(1.0, 0.0, 0.0, 2),
            v(0.0, 1.0, 0.0, 2),
        ];
        let out = subdivide(&tri3);
        assert_eq!(out.len(), 5);
        assert!(all_mono(&out));
        assert!(
            (area_z(&out) - 0.5).abs() < 1e-6,
            "centroid fan tiles the triangle"
        );
        // n=4 non-alternating a a b c: 1 mono + 3 bichromatic -> 7 tris.
        let out4 = subdivide(&square([1, 1, 2, 3]));
        assert_eq!(out4.len(), 7);
        assert!(all_mono(&out4));
        assert!((area_z(&out4) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn alternating_masks_split_into_two_quads() {
        // mask 0b0101 (a a b b) and 0b1010 (a b b a): 2 quads = 4 tris,
        // each triangle monochromatic and the square fully covered.
        for cols in [[1u8, 1, 2, 2], [1, 2, 2, 1]] {
            let out = subdivide(&square(cols));
            assert_eq!(out.len(), 4, "cols {cols:?}");
            assert!(all_mono(&out), "cols {cols:?}");
            assert!((area_z(&out) - 1.0).abs() < 1e-6, "cols {cols:?}");
            let colours: Vec<u8> = out.iter().map(|t| t[0].1).collect();
            assert!(
                colours.contains(&1) && colours.contains(&2),
                "cols {cols:?}"
            );
        }
    }

    #[test]
    fn n5_ear_and_n6_centre_fans() {
        // n=5 all-distinct colours: 5 bichromatic edges -> 10 tris.
        let penta = vec![
            v(0.5, 0.0, 0.0, 1),
            v(1.0, 0.5, 0.0, 2),
            v(1.0, 0.5, 1.0, 3),
            v(0.5, 0.0, 1.0, 4),
            v(0.0, 0.5, 0.5, 5),
        ];
        let out5 = subdivide(&penta);
        assert_eq!(out5.len(), 10);
        assert!(all_mono(&out5));
        // Ear apex mid(v1,v4) appears on the v0 edges: first fan edge
        // (v0->v1) apex must be that midpoint (possibly both tris).
        let ear = mid(penta[1].pos, penta[4].pos);
        assert_eq!(out5[0][0].0, ear);
        // n=6 all-distinct: centre (½,½,½) fan -> 12 tris.
        let hexa: Vec<_> = (0..6)
            .map(|i| v(i as f32 * 0.15, (i % 2) as f32 * 0.5, 0.0, i as u8 + 1))
            .collect();
        let out6 = subdivide(&hexa);
        assert_eq!(out6.len(), 12);
        assert!(out6.iter().all(|t| t[0].0 == [0.5, 0.5, 0.5]));
    }

    #[test]
    fn mono_fan_argmin_rotation_rule() {
        // REA 10 §2.2 [H]: rotate iff argmin(|p3-p2|) <= argmin(|p1-p0|).
        assert_eq!(argmin3([0.1, 0.1, 0.2]), 0, "tie -> lower index");
        assert_eq!(argmin3([0.3, 0.1, 0.1]), 1);
        assert_eq!(argmin3([0.3, 0.2, 0.1]), 2);
        // Default branch (iA=0 < iB=2): (p0,p1,p2),(p0,p2,p3).
        let q = [
            v(0.0, 0.0, 0.0, 7),
            v(0.1, 1.0, 1.0, 7),
            v(1.0, 0.0, 0.0, 7),
            v(2.0, 1.0, 0.1, 7),
        ];
        let mut out = Vec::new();
        mono_fan(&mut out, q);
        assert_eq!(out[0][0].0, q[0].pos);
        assert_eq!(out[0][2].0, q[2].pos);
        assert_eq!(out[1][2].0, q[3].pos);
        // Rotated branch (iB=1 <= iA=1): (p3,p0,p1),(p3,p1,p2).
        let q = [
            v(0.0, 0.0, 0.0, 7),
            v(1.0, 0.1, 0.0, 7),
            v(1.0, 1.0, 0.0, 7),
            v(0.9, 1.0, 0.0, 7),
        ];
        let mut out = Vec::new();
        mono_fan(&mut out, q);
        assert_eq!(out[0][0].0, q[3].pos, "rotated quad starts at p3");
        assert_eq!(out[0][1].0, q[0].pos);
        assert_eq!(out[0][2].0, q[1].pos);
        assert_eq!(out[1][0].0, q[3].pos);
        assert_eq!(out[1][2].0, q[2].pos);
    }

    #[test]
    fn n6_mono_hexagon_identity_and_shift() {
        // Regular hexagon, opposite sums equal, z flat -> identity
        // rotation; two helper quads tile the hexagon (area 3*sqrt(3)/2).
        let hex = |zs: [f32; 6]| -> Vec<PolyVertex> {
            (0..6)
                .map(|i| {
                    let a = std::f32::consts::PI / 3.0 * i as f32;
                    v(a.cos(), a.sin(), zs[i], 7)
                })
                .collect()
        };
        let out = subdivide(&hex([0.0; 6]));
        assert_eq!(out.len(), 4);
        assert!(all_mono(&out));
        let expect = 3.0 * 3.0f32.sqrt() / 2.0;
        assert!(
            (area_z(&out) - expect).abs() < 1e-4,
            "area {} vs {expect}",
            area_z(&out)
        );
        // Shift +1 case: |v2z-v1z| >= 0.001, |v3z-v2z| < 0.001, sums equal.
        let out2 = subdivide(&hex([0.0, 0.0, 0.01, 0.01, 0.01, 0.0]));
        assert_eq!(out2.len(), 4);
        assert!(all_mono(&out2));
        assert!(
            (area_z(&out2) - expect).abs() < 1e-4,
            "shifted area {}",
            area_z(&out2)
        );
    }
}
