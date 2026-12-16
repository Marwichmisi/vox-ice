//! Scene picking: inverse-transform rays per shape model.

/// (transform node id, rotation, translation) keyed by child node id.
type ChildTransform = (i32, [[i32; 3]; 3], [i32; 3]);

/// A world-space pick: which object was hit, and where (model-local).
#[allow(dead_code)] // shape_id kept for callers/diagnostics
pub struct SceneHit {
    pub transform_id: i32,
    pub shape_id: i32,
    pub model_id: usize,
    pub local: vox_render::Hit,
}

/// Pick against every scene shape: inverse-transform the world ray
/// into each model's local space (rotation inverse = transpose for
/// signed permutations) and keep the nearest hit.
pub fn pick_scene(
    doc: &vox_core::Document,
    graph: &vox_core::scene::SceneGraph,
    origin: [f32; 3],
    dir: [f32; 3],
    frame: Option<i32>,
) -> Option<SceneHit> {
    let mut by_child: std::collections::HashMap<i32, ChildTransform> =
        std::collections::HashMap::new();
    for n in &graph.nodes {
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
                    *id,
                    f.map(|f| f.rotation)
                        .unwrap_or([[1, 0, 0], [0, 1, 0], [0, 0, 1]]),
                    f.map(|f| f.translation).unwrap_or([0; 3]),
                ),
            );
        }
    }
    let inv_apply = |rot: &[[i32; 3]; 3], trans: [i32; 3], p: [f32; 3]| -> [f32; 3] {
        let d = [
            p[0] - trans[0] as f32,
            p[1] - trans[1] as f32,
            p[2] - trans[2] as f32,
        ];
        // Transpose multiply (inverse rotation).
        [
            rot[0][0] as f32 * d[0] + rot[1][0] as f32 * d[1] + rot[2][0] as f32 * d[2],
            rot[0][1] as f32 * d[0] + rot[1][1] as f32 * d[1] + rot[2][1] as f32 * d[2],
            rot[0][2] as f32 * d[0] + rot[1][2] as f32 * d[1] + rot[2][2] as f32 * d[2],
        ]
    };
    let inv_dir = |rot: &[[i32; 3]; 3], d: [f32; 3]| -> [f32; 3] {
        [
            rot[0][0] as f32 * d[0] + rot[1][0] as f32 * d[1] + rot[2][0] as f32 * d[2],
            rot[0][1] as f32 * d[0] + rot[1][1] as f32 * d[1] + rot[2][1] as f32 * d[2],
            rot[0][2] as f32 * d[0] + rot[1][2] as f32 * d[1] + rot[2][2] as f32 * d[2],
        ]
    };
    let hidden = vox_core::world::hidden_shape_ids(graph);
    let mut best: Option<(f32, SceneHit)> = None;
    for n in &graph.nodes {
        let vox_core::scene::Node::Shape { id, models, .. } = n else {
            continue;
        };
        if hidden.contains(id) {
            continue;
        }
        let entry = frame
            .and_then(|f| {
                models.iter().find(|(_, attrs)| {
                    vox_core::scene::dict_get(attrs, "_f").and_then(|s| s.parse::<i32>().ok())
                        == Some(f)
                })
            })
            .or_else(|| models.first());
        let Some(&(mid, _)) = entry else { continue };
        let Some(model) = doc.models.get(mid as usize) else {
            continue;
        };
        let (tid, rot, trans) = by_child.get(id).copied().unwrap_or((
            n.id(),
            [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
            [0; 3],
        ));
        let lo = inv_apply(&rot, trans, origin);
        let ld = inv_dir(&rot, dir);
        if let Some(hit) = vox_render::pick_voxel(model, lo, ld) {
            if best.as_ref().map(|(t, _)| hit.t < *t).unwrap_or(true) {
                best = Some((
                    hit.t,
                    SceneHit {
                        transform_id: tid,
                        shape_id: *id,
                        model_id: mid as usize,
                        local: hit,
                    },
                ));
            }
        }
    }
    best.map(|(_, h)| h)
}
