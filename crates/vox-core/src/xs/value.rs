//! Runtime values and arithmetic for the XS interpreter.
//!
//! `Int` exists only as a scalar (loop counters, `i_num_color_sels`);
//! vectors are always float (GLSL would have int vecs too, but no shipped
//! shader needs them — documented subset boundary).

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Float(f32),
    Int(i32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
}

impl Value {
    pub fn zero_for(ty: &str) -> Value {
        match ty {
            "int" => Value::Int(0),
            "vec2" => Value::Vec2([0.0; 2]),
            "vec3" => Value::Vec3([0.0; 3]),
            "vec4" => Value::Vec4([0.0; 4]),
            _ => Value::Float(0.0),
        }
    }

    pub fn as_float(self) -> Option<f32> {
        match self {
            Value::Float(f) => Some(f),
            Value::Int(i) => Some(i as f32),
            _ => None,
        }
    }

    pub fn truthy(self) -> bool {
        match self {
            Value::Float(f) => f != 0.0,
            Value::Int(i) => i != 0,
            Value::Vec2(v) => v.iter().any(|x| *x != 0.0),
            Value::Vec3(v) => v.iter().any(|x| *x != 0.0),
            Value::Vec4(v) => v.iter().any(|x| *x != 0.0),
        }
    }

    /// Expand to components for componentwise ops.
    pub fn comps(self) -> Vec<f32> {
        match self {
            Value::Float(f) => vec![f],
            Value::Int(i) => vec![i as f32],
            Value::Vec2(v) => v.to_vec(),
            Value::Vec3(v) => v.to_vec(),
            Value::Vec4(v) => v.to_vec(),
        }
    }

    pub fn from_comps(shape: usize, comps: &[f32]) -> Value {
        match shape {
            1 => Value::Float(comps[0]),
            2 => Value::Vec2([comps[0], comps[1]]),
            3 => Value::Vec3([comps[0], comps[1], comps[2]]),
            _ => Value::Vec4([comps[0], comps[1], comps[2], comps[3]]),
        }
    }

    pub fn shape(self) -> usize {
        match self {
            Value::Float(_) | Value::Int(_) => 1,
            Value::Vec2(_) => 2,
            Value::Vec3(_) => 3,
            Value::Vec4(_) => 4,
        }
    }

    /// Broadcast helper: scalar splats, equal shapes pass, else None.
    pub fn broadcast(a: Value, b: Value) -> Option<(Vec<f32>, Vec<f32>, usize)> {
        let (ca, cb) = (a.comps(), b.comps());
        let shape = ca.len().max(cb.len());
        if ca.len() != 1 && cb.len() != 1 && ca.len() != cb.len() {
            return None;
        }
        let expand = |c: &Vec<f32>| {
            if c.len() == 1 && shape > 1 {
                vec![c[0]; shape]
            } else {
                c.clone()
            }
        };
        Some((expand(&ca), expand(&cb), shape))
    }

    pub fn swizzle(self, fields: &str) -> Option<Value> {
        let comps = self.comps();
        let idx = |c: char| match c {
            'x' | 'r' | 's' => 0,
            'y' | 'g' | 't' => 1,
            'z' | 'b' => 2,
            'w' | 'a' => 3,
            _ => usize::MAX,
        };
        let mut out = Vec::new();
        for c in fields.chars() {
            let i = idx(c);
            if i == usize::MAX || i >= comps.len() {
                return None;
            }
            out.push(comps[i]);
        }
        Some(Value::from_comps(out.len(), &out))
    }

    pub fn with_swizzle(self, fields: &str, replacement: Value) -> Option<Value> {
        let mut comps = self.comps();
        let repl = replacement.comps();
        if repl.len() != fields.len() && !(repl.len() == 1 && fields.len() > 1) {
            return None;
        }
        for (n, c) in fields.chars().enumerate() {
            let i = match c {
                'x' | 'r' | 's' => 0,
                'y' | 'g' | 't' => 1,
                'z' | 'b' => 2,
                'w' | 'a' => 3,
                _ => return None,
            };
            if i >= comps.len() {
                return None;
            }
            comps[i] = if repl.len() == 1 { repl[0] } else { repl[n] };
        }
        Some(Value::from_comps(comps.len(), &comps))
    }

    pub fn ty_name(self) -> &'static str {
        match self {
            Value::Float(_) => "float",
            Value::Int(_) => "int",
            Value::Vec2(_) => "vec2",
            Value::Vec3(_) => "vec3",
            Value::Vec4(_) => "vec4",
        }
    }

    /// Convert to a declared parameter/local type (scalar splat for vecs).
    pub fn coerce(self, ty: &str) -> Option<Value> {
        let comps = self.comps();
        let take = |n: usize| -> Option<Value> {
            if comps.len() == 1 {
                Some(Value::from_comps(n, &vec![comps[0]; n]))
            } else if comps.len() >= n {
                Some(Value::from_comps(n, &comps[..n]))
            } else {
                None
            }
        };
        match ty {
            "float" => self
                .as_float()
                .map(Value::Float)
                .or_else(|| comps.first().map(|f| Value::Float(*f))),
            "int" => self.as_float().map(|f| Value::Int(f as i32)),
            "vec2" => take(2),
            "vec3" => take(3),
            "vec4" => take(4),
            _ => Some(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swizzle_round_trip() {
        let v = Value::Vec3([1.0, 2.0, 3.0]);
        assert_eq!(v.swizzle("xy"), Some(Value::Vec2([1.0, 2.0])));
        assert_eq!(
            v.with_swizzle("z", Value::Float(9.0)),
            Some(Value::Vec3([1.0, 2.0, 9.0]))
        );
    }
}
