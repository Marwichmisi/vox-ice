use super::*;

#[test]
fn box_counts_and_clipping() {
    assert_eq!(box_edits([0, 0, 0], [1, 1, 1], 5, [4, 4, 4]).len(), 8);
    assert_eq!(box_edits([3, 3, 3], [9, 9, 9], 5, [4, 4, 4]).len(), 1);
    assert!(box_edits([2, 0, 0], [1, 0, 0], 5, [4, 4, 4]).is_empty());
}

#[test]
fn sphere_is_deterministic_and_centered() {
    let a = sphere_edits([4.0, 4.0, 4.0], 2.0, 7, [8, 8, 8]);
    let b = sphere_edits([4.0, 4.0, 4.0], 2.0, 7, [8, 8, 8]);
    assert_eq!(a, b);
    assert!(a.len() >= 27);
    assert!(a.iter().all(|v| v.index == 7));
}

#[test]
fn line_disc_flood_extrude() {
    let line = line_edits([0, 0, 0], [3, 0, 0], 5, [4, 4, 4]);
    assert_eq!(line.len(), 4);
    let diag = line_edits([0, 0, 0], [2, 2, 0], 5, [4, 4, 4]);
    assert!(diag.len() >= 3);
    let disc = disc_edits([4, 4, 4], 2, 1, false, 9, [9, 9, 9]);
    assert_eq!(disc.len(), 5); // centre + 4 neighbours in plane
    let square = disc_edits([4, 4, 4], 2, 1, true, 9, [9, 9, 9]);
    assert_eq!(square.len(), 9);

    let mut m = crate::Model::new([4, 4, 2]).unwrap();
    m.set(1, 1, 0, 7).unwrap();
    m.set(2, 1, 0, 7).unwrap();
    m.set(2, 2, 0, 8).unwrap();
    let region = flood_region(&m, [1, 1, 0], true);
    assert_eq!(region.len(), 2);
    let geo = flood_region(&m, [1, 1, 0], false);
    assert_eq!(geo.len(), 3);
    let ext = extrude_face(&m, [1, 1, 0], [0, 0, 1], 1, 3, true, [4, 4, 2]);
    assert_eq!(ext.len(), 2);
    assert!(ext.iter().all(|v| v.z == 1 && v.index == 3));
}

#[test]
fn pattern_stamp_rotates_and_clips() {
    let mut p = crate::Model::new([1, 1, 1]).unwrap();
    p.set(0, 0, 0, 4).unwrap();
    let one = pattern_stamp(&p, [1, 2, 0], 0, false, [4, 4, 4]);
    assert_eq!(
        one,
        vec![VoxelEdit {
            x: 1,
            y: 2,
            z: 0,
            index: 4
        }]
    );
    let erased = pattern_stamp(&p, [1, 2, 0], 0, true, [4, 4, 4]);
    assert_eq!(erased[0].index, 0);
    // 2x1 pattern rotated 90deg about z becomes 1x2 footprint.
    let mut p2 = crate::Model::new([2, 1, 1]).unwrap();
    p2.set(1, 0, 0, 9).unwrap();
    let rot = pattern_stamp(&p2, [0, 0, 0], 1, false, [4, 4, 4]);
    assert_eq!(
        rot,
        vec![VoxelEdit {
            x: 0,
            y: 1,
            z: 0,
            index: 9
        }]
    );
    assert!(pattern_stamp(&p, [-1, 0, 0], 0, false, [4, 4, 4]).is_empty());
}

#[test]
fn primitives_maze_noise_mask() {
    let elli = ellipsoid_edits([4.0, 4.0, 4.0], [2.0, 1.0, 1.0], 5, [9, 9, 9]);
    assert!(elli.len() >= 7);
    let cyl = cylinder_edits([4.0, 4.0, 4.0], 2, 1.0, 5, [9, 9, 9]);
    // Cylinder along z: every layer; centre (4,4) sits between voxel
    // centres, so the radius-1 disc holds 4 cells per layer.
    assert_eq!(cyl.len(), 36);
    assert!(cyl
        .iter()
        .all(|v| (v.x as f32 + 0.5 - 4.0).powi(2) + (v.y as f32 + 0.5 - 4.0).powi(2) <= 1.0));
    let pyr = pyramid_edits([4.0, 4.0], 0.0, 3.0, 4.0, 5, [9, 9, 9]);
    assert!(pyr.len() > 10);
    let cone = cone_edits([4.0, 4.0], 0.0, 3.0, 4.0, 5, [9, 9, 9]);
    assert!(cone.len() > 5 && cone.len() < pyr.len());

    let mz = maze_model([9, 9, 2], 42, 3).unwrap();
    assert!(mz.voxel_count() > 20);
    let mz2 = maze_model([9, 9, 2], 42, 3).unwrap();
    assert_eq!(mz, mz2, "maze must be deterministic for a seed");

    let mut m = crate::Model::new([6, 6, 1]).unwrap();
    let noisy = noise_edits(&m, 7, 2.0, 0.6, 9);
    assert!(!noisy.is_empty() && noisy.len() < 36);
    for e in &noisy {
        m.set(e.x as u32, e.y as u32, e.z as u32, e.index).unwrap();
    }
    let mut pat = crate::Model::new([2, 2, 1]).unwrap();
    pat.set(0, 0, 0, 8).unwrap();
    let masked = mask_with_pattern(&m, &pat);
    assert!(!masked.is_empty());
    let texed = tex_with_pattern(&m, &pat);
    assert!(texed.iter().all(|e| e.index == 8));
}

#[test]
fn square_outline_perimeter() {
    let e = square_outline_edits([1, 1, 1], [3, 3, 5], 9, [6, 6, 6]);
    assert_eq!(e.len(), 8, "3x3 perimeter");
    assert!(e.iter().all(|v| v.z == 1 && v.index == 9));
    let one = square_outline_edits([2, 2, 2], [2, 2, 2], 9, [6, 6, 6]);
    assert_eq!(one.len(), 1);
}

#[test]
fn flood_region_ex_color_geo_and_neighbours() {
    let mut m = crate::Model::new([4, 4, 2]).unwrap();
    m.set(1, 1, 0, 7).unwrap();
    m.set(2, 1, 0, 7).unwrap();
    m.set(2, 2, 0, 8).unwrap();
    assert_eq!(
        flood_region_ex(&m, [1, 1, 0], true, false, false).len(),
        2,
        "same color"
    );
    assert_eq!(
        flood_region_ex(&m, [1, 1, 0], true, true, false).len(),
        3,
        "geo crosses colors"
    );
    let mut d = crate::Model::new([3, 3, 1]).unwrap();
    d.set(0, 0, 0, 5).unwrap();
    d.set(1, 1, 0, 5).unwrap();
    assert_eq!(
        flood_region_ex(&d, [0, 0, 0], true, false, false).len(),
        1,
        "diagonal needs 26-neighbour"
    );
    assert_eq!(flood_region_ex(&d, [0, 0, 0], true, false, true).len(), 2);
}

#[test]
fn fractal_is_deterministic_and_nonempty() {
    let mut pat = crate::Model::new([2, 2, 1]).unwrap();
    pat.set(0, 0, 0, 8).unwrap();
    pat.set(1, 1, 0, 9).unwrap();
    let a = fractal_edits(&pat, [16, 16, 4]);
    let b = fractal_edits(&pat, [16, 16, 4]);
    assert_eq!(a, b);
    assert!(!a.is_empty());
    assert!(a
        .iter()
        .all(|e| (e.x as u32) < 16 && (e.y as u32) < 16 && (e.z as u32) < 4));
}

#[test]
fn flood_fill_interior_fills_enclosed_cavity_only() {
    // Hollow 5x5x5 shell (surface voxels), empty 3x3x3 cavity inside.
    let mut m = crate::Model::new([5, 5, 5]).unwrap();
    for z in 0..5u32 {
        for y in 0..5u32 {
            for x in 0..5u32 {
                if x == 0 || y == 0 || z == 0 || x == 4 || y == 4 || z == 4 {
                    m.set(x, y, z, 4).unwrap();
                }
            }
        }
    }
    let edits = flood_fill_interior(&m, 9);
    assert_eq!(edits.len(), 27, "3x3x3 cavity");
    assert!(edits.iter().all(|e| e.index == 9));
    // Open box (missing top face center) leaks: cavity connects to border.
    m.set(2, 2, 4, 0).unwrap();
    let leaked = flood_fill_interior(&m, 9);
    assert_eq!(
        leaked.len(),
        0,
        "channel connects the whole cavity to the border"
    );
}
