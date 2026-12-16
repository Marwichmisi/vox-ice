use super::*;

#[test]
fn rotation_round_trip_and_spec_example() {
    // Spec example: rows (0,1,0),(0,0,-1),(-1,0,0) -> code 0b1101001 = 105? w: (1)|(2<<2)|(0<<4)|(1<<5)|(1<<6) = 1+8+32+64=105
    let m = [[0, 1, 0], [0, 0, -1], [-1, 0, 0]];
    assert_eq!(encode_rotation(&m), Some(105));
    assert_eq!(decode_rotation(105), Some(m));
    // cars.vox node 2 rotation code 17: -90 deg about z (det +1)
    let c = decode_rotation(17).unwrap();
    assert_eq!(c, [[0, -1, 0], [1, 0, 0], [0, 0, 1]]);
    assert_eq!(encode_rotation(&c), Some(17));
    assert_eq!(decode_rotation(0b0000011), None); // colliding indices
}

#[test]
fn node_encode_parse_round_trip() {
    let node = Node::Transform {
        id: 2,
        attrs: vec![("_name".into(), "leaf".into())],
        child_id: 3,
        layer_id: 0,
        frames: vec![Frame {
            attrs: vec![("_r".into(), "17".into()), ("_t".into(), "-28 7 6".into())],
            translation: [-28, 7, 6],
            rotation: [[0, -1, 0], [1, 0, 0], [0, 0, 1]],
            rotation_code: Some(17),
            frame_index: None,
        }],
    };
    let raw = encode_node(&node);
    let graph = parse_scene(std::slice::from_ref(&raw)).unwrap();
    assert_eq!(graph.nodes, vec![node]);
    assert_eq!(graph.root_id(), Some(2));
}
