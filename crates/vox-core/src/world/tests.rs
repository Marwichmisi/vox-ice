use super::*;
use crate::scene::dict_get;
use crate::Model;

#[test]
fn pack_animation_structure() {
    let g = pack_animation(4, [0, 0, 13]);
    assert_eq!(g.root_id(), Some(0));
    assert_eq!(g.layers.len(), 32);
    assert_eq!(animation_models(&g), vec![(0, 0), (1, 1), (2, 2), (3, 3)]);
    if let Node::Transform { frames, .. } = &g.nodes[2] {
        assert_eq!(frames[0].translation, [0, 0, 13]);
    } else {
        panic!("leaf must be transform");
    }
}

#[test]
fn frame_index_wrap_and_clamp() {
    assert_eq!(frame_index_at(5.7, 4, true), 1);
    assert_eq!(frame_index_at(-1.2, 4, true), 2); // floor(-1.2) = -2, wraps to 2
    assert_eq!(frame_index_at(99.0, 4, false), 3);
    assert_eq!(frame_index_at(0.0, 0, true), 0);
}

#[test]
fn object_lifecycle() {
    let mut g = pack_animation(2, [0, 0, 0]);
    let tid = add_object(&mut g, 7, 0, [10, 0, 0]);
    assert!(g.node(tid).is_some());
    assert!(move_transform(&mut g, tid, [0, 5, 0]));
    if let Some(Node::Transform { frames, .. }) = g.node(tid) {
        assert_eq!(frames[0].translation, [10, 5, 0]);
    }
    assert!(rotate_transform(&mut g, tid, 2, 1));
    if let Some(Node::Transform { frames, .. }) = g.node(tid) {
        assert_eq!(frames[0].rotation, [[0, -1, 0], [1, 0, 0], [0, 0, 1]]);
        assert_eq!(frames[0].rotation_code, Some(17));
    }
    let gid = group_nodes(&mut g, &[tid], "grp");
    assert!(ungroup(&mut g, gid));
    delete_nodes(&mut g, &[tid]);
    assert!(g.node(tid).is_none());
}

#[test]
fn boolean_ops() {
    let mut a = Model::new([2, 2, 2]).unwrap();
    a.set(0, 0, 0, 3).unwrap();
    let mut b = Model::new([2, 2, 2]).unwrap();
    b.set(0, 0, 0, 9).unwrap();
    let u = boolean_models(&a, &b, [1, 0, 0], BoolOp::Union).unwrap();
    assert_eq!(u.voxel_count(), 2);
    let i = boolean_models(&a, &b, [0, 0, 0], BoolOp::Intersect).unwrap();
    assert_eq!(i.voxel_count(), 1);
    assert_eq!(i.get(0, 0, 0).unwrap(), 3);
    let s = boolean_models(&a, &b, [0, 0, 0], BoolOp::Subtract).unwrap();
    assert_eq!(s.voxel_count(), 0);
    let r = boolean_models(&a, &b, [0, 0, 0], BoolOp::Replace).unwrap();
    assert_eq!(r.get(0, 0, 0).unwrap(), 9);
    // Negative offset: result origin shifts to lo = offset so the
    // caller places the transform at ta + lo (world-space boolean
    // in the app relies on this convention).
    let neg = boolean_models(&a, &b, [-1, 0, 0], BoolOp::Union).unwrap();
    assert_eq!(neg.size(), [3, 2, 2]);
    assert_eq!(neg.get(0, 0, 0).unwrap(), 9, "B at shifted origin");
    assert_eq!(neg.get(1, 0, 0).unwrap(), 3, "A at -lo");
}

#[test]
fn duplicate_align_reorder() {
    let mut g = pack_animation(1, [0, 0, 5]);
    let dup = duplicate_object(&mut g, 2, 7, [10, 0, 0]).expect("duplicate");
    assert!(g.node(dup).is_some());
    if let Some(Node::Transform { frames, .. }) = g.node(dup) {
        assert_eq!(frames[0].translation, [10, 0, 5]);
    }
    assert!(align_transform(&mut g, dup, AlignMode::Ground, [4, 4, 4]));
    if let Some(Node::Transform { frames, .. }) = g.node(dup) {
        assert_eq!(frames[0].translation[2], 0);
    }
    assert!(align_transform(&mut g, dup, AlignMode::CenterXZ, [4, 4, 4]));
    if let Some(Node::Transform { frames, .. }) = g.node(dup) {
        assert_eq!(frames[0].translation[0], -1); // -(0+3)/2 truncates to -1
    }
    assert!(reorder_object(&mut g, dup, true));
    // Pair moved to front as [shape, transform] (stored order).
    assert_eq!(g.nodes[0].id(), dup + 1);
    assert_eq!(g.nodes[1].id(), dup);
}

#[test]
fn step_and_align_axis() {
    // Two leaf transforms under one group; stepping swaps siblings.
    let leaf = |id: i32, child: i32| Node::Transform {
        id,
        attrs: vec![],
        child_id: child,
        layer_id: 0,
        frames: vec![Frame::new([0, 0, 0])],
    };
    let shape = |id: i32, mid: i32| Node::Shape {
        id,
        attrs: vec![],
        models: vec![(mid, vec![])],
    };
    let mut g = SceneGraph {
        nodes: vec![
            Node::Group {
                id: 1,
                attrs: vec![],
                children: vec![2, 4],
            },
            leaf(2, 3),
            shape(3, 0),
            leaf(4, 5),
            shape(5, 1),
        ],
        layers: vec![],
    };
    let group_children = |g: &SceneGraph| match g.node(1) {
        Some(Node::Group { children, .. }) => children.clone(),
        _ => panic!("node 1 must be the group"),
    };
    let before = group_children(&g);
    assert!(step_object(&mut g, 4, true), "leaf1 steps forward");
    let after = group_children(&g);
    assert_eq!(after[0], before[1]);
    assert_eq!(after[1], before[0]);
    assert!(step_object(&mut g, 4, false), "and back");
    assert_eq!(group_children(&g), before);
    assert!(!step_object(&mut g, 2, true), "already first");
    // Align axis: model 4^3 at identity rotation, translation set
    // far away; Min on X -> 0, Max on X -> -3, Center Z -> -1.
    let mut g2 = pack_animation(1, [100, 100, 100]);
    assert!(align_transform_axis(
        &mut g2,
        2,
        0,
        AlignKind::Min,
        [4, 4, 4]
    ));
    assert!(align_transform_axis(
        &mut g2,
        2,
        0,
        AlignKind::Max,
        [4, 4, 4]
    ));
    if let Some(Node::Transform { frames, .. }) = g2.node(2) {
        assert_eq!(frames[0].translation[0], -3);
    }
    assert!(align_transform_axis(
        &mut g2,
        2,
        2,
        AlignKind::Center,
        [4, 4, 4]
    ));
    if let Some(Node::Transform { frames, .. }) = g2.node(2) {
        assert_eq!(frames[0].translation[2], -1);
    }
}

#[test]
fn anim_unpack_swap_loop_and_layers() {
    let mut g = pack_animation(3, [0, 0, 0]);
    assert_eq!(animation_models(&g), vec![(0, 0), (1, 1), (2, 2)]);
    // Swap frame indices 0 <-> 2 (move frame semantics).
    assert!(swap_frame_indices(&mut g, 0, 2));
    assert_eq!(animation_models(&g), vec![(0, 2), (1, 1), (2, 0)]);
    assert!(!swap_frame_indices(&mut g, 0, 9));
    // Loop toggle writes/removes _loop on the animation shape.
    assert!(set_animation_loop(&mut g, false));
    let loop_on = g.nodes.iter().any(|n| match n {
        Node::Shape { attrs, .. } => dict_get(attrs, "_loop").is_some(),
        _ => false,
    });
    assert!(!loop_on);
    assert!(set_animation_loop(&mut g, true));
    // Unpack: one leaf per model, no _f left, layers preserved.
    let u = unpack_animation(&g);
    assert!(animation_models(&u).is_empty());
    assert_eq!(u.layers.len(), 32);
    let shape_mids: Vec<i32> = u
        .nodes
        .iter()
        .filter_map(|n| match n {
            Node::Shape { models, .. } => models.first().map(|m| m.0),
            _ => None,
        })
        .collect();
    assert_eq!(shape_mids.len(), 3);
    assert!(shape_mids.contains(&0) && shape_mids.contains(&2));
    // Layers: colour round-trip, ensure-32, sort by name, select.
    let mut g2 = pack_animation(1, [0, 0, 0]);
    g2.layers.retain(|l| l.id < 2);
    ensure_layers(&mut g2, 32);
    assert_eq!(g2.layers.len(), 32);
    assert!(set_layer_color(&mut g2, 1, [10, 20, 30]));
    assert_eq!(
        g2.layers.iter().find(|l| l.id == 1).unwrap().color(),
        Some([10, 20, 30])
    );
    assert!(rename_layer(&mut g2, 0, "zeta"));
    assert!(rename_layer(&mut g2, 1, "alpha"));
    sort_layers_by_name(&mut g2);
    let pos = |n: &str| g2.layers.iter().position(|l| l.name() == Some(n)).unwrap();
    assert!(pos("alpha") < pos("zeta"));
    assert_eq!(transforms_on_layer(&g2, 0), vec![2]);
}

#[test]
fn hidden_shape_ids_cover_ancestors_and_layers() {
    // Structure: root T0 -> G1 -> leaf T2 -> S3 (hidden via T2),
    // plus a free pair T4 -> S5 on hidden layer 3.
    let mut g = pack_animation(1, [0, 0, 0]);
    assert!(hidden_shape_ids(&g).is_empty());
    set_node_hidden(&mut g, 2, true);
    assert_eq!(
        hidden_shape_ids(&g),
        [3].into_iter().collect::<std::collections::HashSet<_>>()
    );
    set_node_hidden(&mut g, 2, false);
    assert!(hidden_shape_ids(&g).is_empty());
    // Hidden layer hides its shapes.
    let t4 = add_object(&mut g, 0, 3, [40, 0, 0]);
    let shape4 = match g.node(t4) {
        Some(Node::Transform { child_id, .. }) => *child_id,
        _ => panic!("leaf must be transform"),
    };
    assert!(!hidden_shape_ids(&g).contains(&shape4));
    assert!(set_layer_hidden(&mut g, 3, true));
    assert!(hidden_shape_ids(&g).contains(&shape4));
    assert!(!hidden_shape_ids(&g).contains(&3));
    // Hidden group hides everything below it.
    assert!(set_layer_hidden(&mut g, 3, false));
    set_node_hidden(&mut g, 1, true);
    let hidden = hidden_shape_ids(&g);
    assert!(hidden.contains(&3) && hidden.contains(&shape4));
}

#[test]
fn flip_rotate_axes_and_reset() {
    let mut g = pack_animation(1, [3, 4, 5]);
    // Rotate X +90 (axis 0) and Y -90 (axis 1) apply without error
    // and keep a valid rotation (det +1, orthonormal columns).
    assert!(rotate_transform(&mut g, 2, 0, 1));
    assert!(rotate_transform(&mut g, 2, 1, -1));
    let det_ok = |g: &SceneGraph| match g.node(2) {
        Some(Node::Transform { frames, .. }) => {
            let r = &frames[0].rotation;
            // columns are a signed permutation: each row/col has one |1|
            r.iter()
                .all(|row| row.iter().map(|v| v.abs()).sum::<i32>() == 1)
                && (0..3).all(|c| (0..3).map(|r2| r[r2][c].abs()).sum::<i32>() == 1)
        }
        _ => false,
    };
    assert!(det_ok(&g));
    // Flip on each axis keeps translation, stays a signed permutation.
    for axis in 0..3 {
        assert!(flip_transform(&mut g, 2, axis));
        assert!(det_ok(&g));
    }
    if let Some(Node::Transform { frames, .. }) = g.node(2) {
        assert_eq!(frames[0].translation, [3, 4, 5]);
    }
    // Reset rotation to identity keeps translation.
    assert!(set_transform_frame0(
        &mut g,
        2,
        [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
        [3, 4, 5]
    ));
    if let Some(Node::Transform { frames, .. }) = g.node(2) {
        assert_eq!(frames[0].rotation, [[1, 0, 0], [0, 1, 0], [0, 0, 1]]);
    }
}

#[test]
fn rename_node_roundtrip() {
    let mut g = pack_animation(1, [0, 0, 0]);
    assert!(rename_node(&mut g, 2, "hero"));
    assert_eq!(g.node(2).and_then(|n| n.name()), Some("hero"));
    assert!(!rename_node(&mut g, 99, "ghost"));
}

#[test]
fn animation_add_remove_reverse() {
    let mut g = pack_animation(2, [0, 0, 0]);
    assert!(add_animation_frame(&mut g, 7));
    assert_eq!(animation_models(&g), vec![(0, 0), (1, 1), (2, 7)]);
    assert!(remove_animation_frame(&mut g, 1, 1));
    // Model ids above the removed one shift down (the app removes
    // the model from the document first, renumbering the rest).
    assert_eq!(
        animation_models(&g),
        vec![(0, 0), (1, 6)],
        "renumbered after removal"
    );
    assert!(reverse_animation(&mut g));
    let rev = animation_models(&g);
    assert_eq!(rev[0].0, 0);
    assert_eq!(rev[1].0, 1);
    assert_ne!(rev[0].1, 0, "entries actually reversed");
}

#[test]
fn animation_upsert_replaces_and_sorts() {
    let mut g = pack_animation(2, [0, 0, 0]);
    assert_eq!(animation_models(&g).len(), 2);
    // Overwrite existing frame id 1 (REA aadd upsert semantics).
    assert!(upsert_animation_frame(&mut g, 1, 7));
    let anims = animation_models(&g);
    assert_eq!(anims.len(), 2, "upsert must not grow the frame list");
    assert_eq!(anims[1], (1, 7));
    // Frame 0 exists: upsert replaces its model, list stays sorted.
    assert!(upsert_animation_frame(&mut g, 0, 9));
    assert!(upsert_animation_frame(&mut g, 5, 8));
    let anims = animation_models(&g);
    let fs: Vec<i32> = anims.iter().map(|(f, _)| *f).collect();
    assert_eq!(
        fs,
        vec![0, 1, 5],
        "frames sorted by id after upserts: {fs:?}"
    );
    assert_eq!(anims[0], (0, 9));
    // add_animation_frame now delegates to upsert at max+1.
    assert!(add_animation_frame(&mut g, 3));
    let anims = animation_models(&g);
    assert_eq!(anims.last().map(|&(f, m)| (f, m)), Some((6, 3)));
}

#[test]
fn unpack_preserves_leaf_frame_layer_and_attrs() {
    let mut g = pack_animation(2, [5, 6, 7]);
    // Dirty the packed graph: leaf layer 3, shape _name, entry _foo.
    for n in &mut g.nodes {
        match n {
            Node::Transform {
                id: 2, layer_id, ..
            } => *layer_id = 3,
            Node::Shape { attrs, models, .. } => {
                attrs.push(("_name".into(), "hero".into()));
                for (_, a) in models.iter_mut() {
                    a.push(("_foo".into(), "bar".into()));
                }
            }
            _ => {}
        }
    }
    let un = unpack_animation(&g);
    let shapes: Vec<&Node> = un
        .nodes
        .iter()
        .filter(|n| matches!(n, Node::Shape { .. }))
        .collect();
    assert_eq!(shapes.len(), 2, "one leaf shape per frame");
    for s in &shapes {
        assert_eq!(
            dict_get(
                match s {
                    Node::Shape { attrs, .. } => attrs,
                    _ => unreachable!(),
                },
                "_name"
            ),
            Some("hero")
        );
        assert_eq!(
            dict_get(
                match s {
                    Node::Shape { attrs, .. } => attrs,
                    _ => unreachable!(),
                },
                "_loop"
            ),
            None,
            "_loop dropped by design"
        );
        match s {
            Node::Shape { models, .. } => {
                assert_eq!(models.len(), 1);
                assert!(dict_get(&models[0].1, "_f").is_none(), "_f dropped");
                assert_eq!(
                    dict_get(&models[0].1, "_foo"),
                    Some("bar"),
                    "entry attrs preserved"
                );
            }
            _ => unreachable!(),
        }
    }
    let leaves: Vec<&Node> = un
        .nodes
        .iter()
        .filter(|n| matches!(n, Node::Transform { id, .. } if *id >= 2))
        .collect();
    assert_eq!(leaves.len(), 2);
    for l in &leaves {
        match l {
            Node::Transform {
                frames, layer_id, ..
            } => {
                assert_eq!(*layer_id, 3, "leaf layer preserved (not hardcoded 0)");
                assert_eq!(frames[0].translation, [5, 6, 7], "leaf frame preserved");
            }
            _ => unreachable!(),
        }
    }
    assert_eq!(un.layers.len(), 32, "layer table kept");
}
