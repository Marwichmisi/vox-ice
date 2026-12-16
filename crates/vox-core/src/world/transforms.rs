//! Transform node manipulation: move/rotate/flip/align a
//! Transform's frames (extracted from world.rs; behaviour
//! unchanged). `set_attr` stays in the parent module.

use crate::scene::{Node, Rotation, SceneGraph};

use super::set_attr;

/// Translate a Transform node (all frames), updating `_t` attrs.
pub fn move_transform(graph: &mut SceneGraph, id: i32, delta: [i32; 3]) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    for f in frames.iter_mut() {
        f.translation = [
            f.translation[0] + delta[0],
            f.translation[1] + delta[1],
            f.translation[2] + delta[2],
        ];
        set_attr(
            &mut f.attrs,
            "_t",
            &format!(
                "{} {} {}",
                f.translation[0], f.translation[1], f.translation[2]
            ),
        );
    }
    true
}

pub fn matmul(a: &Rotation, b: &Rotation) -> Rotation {
    let mut out = [[0i32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

/// Quarter-turn matrices (right-handed, same convention as transform::rot90).
pub fn quarter_turn(axis: usize, dir: i32) -> Rotation {
    // +90 about axis maps basis vectors; columns are images of e_x,e_y,e_z.
    let plus = dir >= 0;
    match (axis, plus) {
        (0, true) => [[1, 0, 0], [0, 0, -1], [0, 1, 0]],
        (0, false) => [[1, 0, 0], [0, 0, 1], [0, -1, 0]],
        (1, true) => [[0, 0, 1], [0, 1, 0], [-1, 0, 0]],
        (1, false) => [[0, 0, -1], [0, 1, 0], [1, 0, 0]],
        (_, true) => [[0, -1, 0], [1, 0, 0], [0, 0, 1]],
        _ => [[0, 1, 0], [-1, 0, 0], [0, 0, 1]],
    }
}

/// Rotate a Transform node by a quarter turn (composes all frames).
pub fn rotate_transform(graph: &mut SceneGraph, id: i32, axis: usize, dir: i32) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let q = quarter_turn(axis, dir);
    for f in frames.iter_mut() {
        f.rotation = matmul(&q, &f.rotation);
        if let Some(code) = crate::scene::encode_rotation(&f.rotation) {
            f.rotation_code = Some(code);
            set_attr(&mut f.attrs, "_r", &code.to_string());
        }
    }
    true
}

/// Rotated bounding box (lo, hi) of a frame's model corners.
fn rotated_bbox(rotation: &Rotation, model_size: [u32; 3]) -> ([i32; 3], [i32; 3]) {
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    for mask in 0..8u32 {
        let corner = [
            if mask & 1 != 0 {
                model_size[0] as i32 - 1
            } else {
                0
            },
            if mask & 2 != 0 {
                model_size[1] as i32 - 1
            } else {
                0
            },
            if mask & 4 != 0 {
                model_size[2] as i32 - 1
            } else {
                0
            },
        ];
        let p = [
            rotation[0][0] * corner[0] + rotation[0][1] * corner[1] + rotation[0][2] * corner[2],
            rotation[1][0] * corner[0] + rotation[1][1] * corner[1] + rotation[1][2] * corner[2],
            rotation[2][0] * corner[0] + rotation[2][1] * corner[1] + rotation[2][2] * corner[2],
        ];
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (lo, hi)
}

/// Align kind for one axis (reference align min/center/max buttons).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignKind {
    Min,
    Center,
    Max,
}

/// Align a transform along one axis so its rotated bounding box is
/// flush-min, centred, or flush-max at the axis origin (world 0).
pub fn align_transform_axis(
    graph: &mut SceneGraph,
    id: i32,
    axis: usize,
    kind: AlignKind,
    model_size: [u32; 3],
) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let Some(f) = frames.first_mut() else {
        return false;
    };
    let (lo, hi) = rotated_bbox(&f.rotation, model_size);
    f.translation[axis] = match kind {
        AlignKind::Min => -lo[axis],
        AlignKind::Center => -(lo[axis] + hi[axis]) / 2,
        AlignKind::Max => -hi[axis],
    };
    set_attr(
        &mut f.attrs,
        "_t",
        &format!(
            "{} {} {}",
            f.translation[0], f.translation[1], f.translation[2]
        ),
    );
    true
}

/// Align a transform so its rotated bounding box rests on z=0
/// (Min) or is centred on x/z=0 (Center) in the target axes.
/// `model_size` is the local size of the bound model.
pub fn align_transform(
    graph: &mut SceneGraph,
    id: i32,
    mode: AlignMode,
    model_size: [u32; 3],
) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let Some(f) = frames.first_mut() else {
        return false;
    };
    let (lo, hi) = rotated_bbox(&f.rotation, model_size);
    match mode {
        AlignMode::Ground => {
            f.translation[2] = -lo[2];
        }
        AlignMode::CenterXZ => {
            f.translation[0] = -(lo[0] + hi[0]) / 2;
            f.translation[1] = -(lo[1] + hi[1]) / 2;
        }
    }
    set_attr(
        &mut f.attrs,
        "_t",
        &format!(
            "{} {} {}",
            f.translation[0], f.translation[1], f.translation[2]
        ),
    );
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignMode {
    Ground,
    CenterXZ,
}

/// Set a Transform node's frame-0 translation absolutely.
pub fn set_transform_translation(graph: &mut SceneGraph, id: i32, t: [i32; 3]) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let Some(f) = frames.first_mut() else {
        return false;
    };
    f.translation = t;
    set_attr(&mut f.attrs, "_t", &format!("{} {} {}", t[0], t[1], t[2]));
    true
}

/// Mirror a Transform node across a world plane (composes a reflection
/// into every frame rotation; the ROTATION byte stores signed
/// permutations, including determinant -1).
pub fn flip_transform(graph: &mut SceneGraph, id: i32, axis: usize) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let mut refl = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
    refl[axis][axis] = -1;
    for f in frames.iter_mut() {
        f.rotation = matmul(&refl, &f.rotation);
        if let Some(code) = crate::scene::encode_rotation(&f.rotation) {
            f.rotation_code = Some(code);
            set_attr(&mut f.attrs, "_r", &code.to_string());
        }
    }
    true
}

/// Replace frame-0 (rotation+translation) of a Transform node.
pub fn set_transform_frame0(
    graph: &mut SceneGraph,
    id: i32,
    rotation: crate::scene::Rotation,
    translation: [i32; 3],
) -> bool {
    let Some(Node::Transform { frames, .. }) = graph.nodes.iter_mut().find(|n| n.id() == id) else {
        return false;
    };
    let Some(f) = frames.first_mut() else {
        return false;
    };
    f.rotation = rotation;
    f.translation = translation;
    set_attr(
        &mut f.attrs,
        "_t",
        &format!("{} {} {}", translation[0], translation[1], translation[2]),
    );
    if let Some(code) = crate::scene::encode_rotation(&rotation) {
        f.rotation_code = Some(code);
        set_attr(&mut f.attrs, "_r", &code.to_string());
    }
    true
}
