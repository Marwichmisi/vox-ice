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
    // (Non-right triangle: dot = 0.5 >= 0.001 takes the centroid fan.)
    let tri3 = vec![
        v(0.0, 0.0, 0.0, 1),
        v(1.0, 0.2, 0.0, 2),
        v(0.3, 1.0, 0.0, 2),
    ];
    let out = subdivide(&tri3);
    assert_eq!(out.len(), 5);
    assert!(all_mono(&out));
    assert!(
        (area_z(&out) - 0.47).abs() < 1e-6,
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

#[test]
fn n3_degenerate_dot_takes_midpoint_fallback() {
    // Right angle at v0: (v1-v0).(v2-v0) = 0 < 0.001 -> REA
    // fallback around mid(v1,v2) (Evidence ev_a64c3aed…).
    let tri3 = vec![
        v(0.5, 0.5, 0.0, 1),
        v(0.0, 0.5, 0.0, 2),
        v(0.5, 0.0, 0.0, 3),
    ];
    let out = subdivide(&tri3);
    assert_eq!(out.len(), 4, "all-distinct colours -> 2+2 fallback tris");
    assert!(all_mono(&out));
    // First triangle: (mid(v1,v2) c1, v0 c1, mid(v0,v1) c1).
    assert_eq!(out[0][0].0, [0.25, 0.25, 0.0]);
    assert_eq!(out[0][0].1, 1);
    assert_eq!(out[0][1].0, [0.5, 0.5, 0.0]);
    assert_eq!(out[0][2].0, [0.25, 0.5, 0.0]);
    // Second: (U c2, mid01 c2, v1 c2).
    assert_eq!(out[1][0].1, 2);
    assert_eq!(out[1][2].0, [0.0, 0.5, 0.0]);
    // Degenerate fan still tiles the same right triangle (area .125).
    assert!((area_z(&out) - 0.125).abs() < 1e-6, "area {}", area_z(&out));
}
