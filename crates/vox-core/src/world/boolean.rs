//! Voxel-set boolean ops between two models.

/// Voxel-set boolean between model `a` and model `b` placed at `offset`
/// (b's origin relative to a's). Returns a fresh model over the union
/// bounding box. Colors: a wins on Union/Intersect, b wins on Replace
/// inside b's bounds.
pub fn boolean_models(
    a: &crate::Model,
    b: &crate::Model,
    offset: [i32; 3],
    op: BoolOp,
) -> Result<crate::Model, crate::model::ModelError> {
    use std::collections::HashMap as Map;
    let mut av: Map<(i32, i32, i32), u8> = Map::new();
    for v in a.voxels() {
        av.insert((v.x as i32, v.y as i32, v.z as i32), v.index);
    }
    let mut bv: Map<(i32, i32, i32), u8> = Map::new();
    for v in b.voxels() {
        bv.insert(
            (
                v.x as i32 + offset[0],
                v.y as i32 + offset[1],
                v.z as i32 + offset[2],
            ),
            v.index,
        );
    }
    let bs = b.size();
    let in_b_bounds = |p: (i32, i32, i32)| {
        p.0 >= offset[0]
            && p.1 >= offset[1]
            && p.2 >= offset[2]
            && p.0 < offset[0] + bs[0] as i32
            && p.1 < offset[1] + bs[1] as i32
            && p.2 < offset[2] + bs[2] as i32
    };
    let mut lo = [0i32; 3];
    let mut hi = [0i32; 3];
    for a in 0..3 {
        lo[a] = lo[a].min(offset[a]);
        hi[a] = hi[a].max(offset[a] + [bs[0] as i32, bs[1] as i32, bs[2] as i32][a] - 1);
    }
    let sa = a.size();
    for a in 0..3 {
        hi[a] = hi[a].max(sa[a] as i32 - 1);
    }
    let size = [
        (hi[0] - lo[0] + 1) as u32,
        (hi[1] - lo[1] + 1) as u32,
        (hi[2] - lo[2] + 1) as u32,
    ];
    let mut out = crate::Model::new(size)?;
    let mut place = |p: (i32, i32, i32), idx: u8| -> Result<(), crate::model::ModelError> {
        out.set(
            (p.0 - lo[0]) as u32,
            (p.1 - lo[1]) as u32,
            (p.2 - lo[2]) as u32,
            idx,
        )
    };
    match op {
        BoolOp::Union => {
            for (p, idx) in &bv {
                place(*p, *idx)?;
            }
            for (p, idx) in &av {
                place(*p, *idx)?;
            }
        }
        BoolOp::Intersect => {
            for (p, idx) in &av {
                if bv.contains_key(p) {
                    place(*p, *idx)?;
                }
            }
        }
        BoolOp::Subtract => {
            for (p, idx) in &av {
                if !bv.contains_key(p) {
                    place(*p, *idx)?;
                }
            }
        }
        BoolOp::Replace => {
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        let p = (x, y, z);
                        if in_b_bounds(p) {
                            if let Some(idx) = bv.get(&p) {
                                place(p, *idx)?;
                            }
                        } else if let Some(idx) = av.get(&p) {
                            place(p, *idx)?;
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Intersect,
    Subtract,
    Replace,
}
