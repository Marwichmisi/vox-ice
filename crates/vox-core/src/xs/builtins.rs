//! GLSL-style builtins used by the shipped XS shaders (plus the host
//! functions `voxel`, `palette`, `color_sel`).

use super::value::Value;

#[derive(Debug, thiserror::Error)]
pub enum BuiltinError {
    #[error("builtin {name}: wrong argument count {got}, expected {want}")]
    Arity {
        name: &'static str,
        got: usize,
        want: &'static str,
    },
    #[error("builtin {name}: type mismatch ({msg})")]
    Type { name: &'static str, msg: String },
}

fn f1(name: &'static str, args: &[Value], f: impl Fn(f32) -> f32) -> Result<Value, BuiltinError> {
    if args.len() != 1 {
        return Err(BuiltinError::Arity {
            name,
            got: args.len(),
            want: "1",
        });
    }
    Ok(map_components(args[0], f))
}

fn map_components(v: Value, f: impl Fn(f32) -> f32) -> Value {
    match v {
        Value::Float(x) => Value::Float(f(x)),
        Value::Int(i) => Value::Float(f(i as f32)),
        Value::Vec2(a) => Value::Vec2([f(a[0]), f(a[1])]),
        Value::Vec3(a) => Value::Vec3([f(a[0]), f(a[1]), f(a[2])]),
        Value::Vec4(a) => Value::Vec4([f(a[0]), f(a[1]), f(a[2]), f(a[3])]),
    }
}

fn zip2(
    name: &'static str,
    args: &[Value],
    f: impl Fn(f32, f32) -> f32,
) -> Result<Value, BuiltinError> {
    if args.len() != 2 {
        return Err(BuiltinError::Arity {
            name,
            got: args.len(),
            want: "2",
        });
    }
    let (a, b, shape) = Value::broadcast(args[0], args[1]).ok_or_else(|| BuiltinError::Type {
        name,
        msg: "shape mismatch".into(),
    })?;
    let out: Vec<f32> = a.iter().zip(&b).map(|(x, y)| f(*x, *y)).collect();
    Ok(Value::from_comps(shape, &out))
}

fn zip3(
    name: &'static str,
    args: &[Value],
    f: impl Fn(f32, f32, f32) -> f32,
) -> Result<Value, BuiltinError> {
    if args.len() != 3 {
        return Err(BuiltinError::Arity {
            name,
            got: args.len(),
            want: "3",
        });
    }
    let (a, b, shape) = Value::broadcast(args[0], args[1]).ok_or_else(|| BuiltinError::Type {
        name,
        msg: "shape mismatch".into(),
    })?;
    let (c, _, _) = Value::broadcast(args[0], args[2]).ok_or_else(|| BuiltinError::Type {
        name,
        msg: "shape mismatch".into(),
    })?;
    let out: Vec<f32> = a
        .iter()
        .zip(&b)
        .zip(&c)
        .map(|((x, y), z)| f(*x, *y, *z))
        .collect();
    Ok(Value::from_comps(shape, &out))
}

/// Evaluate a pure (host-independent) builtin. Returns `None` when `name`
/// is not a builtin handled here, so the evaluator can try user functions.
pub fn eval_pure(name: &str, args: &[Value]) -> Option<Result<Value, BuiltinError>> {
    let r = match name {
        "sin" => f1("sin", args, f32::sin),
        "cos" => f1("cos", args, f32::cos),
        "abs" => f1("abs", args, f32::abs),
        "sqrt" => f1("sqrt", args, |x| x.max(0.0).sqrt()),
        "floor" => f1("floor", args, f32::floor),
        "fract" => f1("fract", args, |x| x - x.floor()),
        "exp" => f1("exp", args, f32::exp),
        "log" => f1("log", args, |x| if x > 0.0 { x.ln() } else { 0.0 }),
        "min" => zip2("min", args, f32::min),
        "max" => zip2("max", args, f32::max),
        "pow" => zip2("pow", args, |x, y| x.abs().powf(y)),
        "atan" => {
            if args.len() == 2 {
                zip2("atan", args, f32::atan2)
            } else {
                f1("atan", args, f32::atan)
            }
        }
        "mod" => zip2("mod", args, |x, y| {
            if y == 0.0 {
                0.0
            } else {
                x - y * (x / y).floor()
            }
        }),
        "step" => zip2("step", args, |edge, x| if x >= edge { 1.0 } else { 0.0 }),
        "clamp" => zip3("clamp", args, |x, lo, hi| x.clamp(lo.min(hi), lo.max(hi))),
        "smoothstep" => zip3("smoothstep", args, |e0, e1, x| {
            let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }),
        "mix" => zip3("mix", args, |a, b, t| a + (b - a) * t),
        "length" => {
            if args.len() != 1 {
                Err(BuiltinError::Arity {
                    name: "length",
                    got: args.len(),
                    want: "1",
                })
            } else {
                let l = args[0].comps().iter().map(|x| x * x).sum::<f32>().sqrt();
                Ok(Value::Float(l))
            }
        }
        "dot" => {
            if args.len() != 2 {
                Err(BuiltinError::Arity {
                    name: "dot",
                    got: args.len(),
                    want: "2",
                })
            } else {
                match Value::broadcast(args[0], args[1]) {
                    Some((a, b, _)) => Ok(Value::Float(a.iter().zip(&b).map(|(x, y)| x * y).sum())),
                    None => Err(BuiltinError::Type {
                        name: "dot",
                        msg: "shape mismatch".into(),
                    }),
                }
            }
        }
        "cross" => {
            if args.len() != 2 {
                Err(BuiltinError::Arity {
                    name: "cross",
                    got: args.len(),
                    want: "2",
                })
            } else {
                match (args[0], args[1]) {
                    (Value::Vec3(a), Value::Vec3(b)) => Ok(Value::Vec3([
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                    ])),
                    _ => Err(BuiltinError::Type {
                        name: "cross",
                        msg: "vec3 required".into(),
                    }),
                }
            }
        }
        "normalize" => {
            if args.len() != 1 {
                Err(BuiltinError::Arity {
                    name: "normalize",
                    got: args.len(),
                    want: "1",
                })
            } else {
                let l = args[0].comps().iter().map(|x| x * x).sum::<f32>().sqrt();
                if l == 0.0 {
                    Ok(args[0])
                } else {
                    Ok(map_components(args[0], |x| x / l))
                }
            }
        }
        _ => return None,
    };
    Some(r)
}

pub fn construct(name: &str, args: &[Value]) -> Option<Result<Value, BuiltinError>> {
    let n = match name {
        "vec2" => 2,
        "vec3" => 3,
        "vec4" => 4,
        _ => return None,
    };
    let mut comps: Vec<f32> = Vec::new();
    for a in args {
        comps.extend(a.comps());
    }
    if comps.len() == 1 && !args.is_empty() {
        comps = vec![comps[0]; n];
    }
    if comps.len() < n {
        return Some(Err(BuiltinError::Type {
            name: "constructor",
            msg: format!("{name} needs {n} components, got {}", comps.len()),
        }));
    }
    Some(Ok(Value::from_comps(n, &comps[..n])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_and_smoothstep_semantics() {
        // GLSL step(edge, x): samples rely on step(length, 1.0) == 1 inside.
        assert_eq!(
            eval_pure("step", &[Value::Float(2.0), Value::Float(1.0)])
                .unwrap()
                .unwrap(),
            Value::Float(0.0)
        );
        assert_eq!(
            eval_pure("step", &[Value::Float(0.5), Value::Float(1.0)])
                .unwrap()
                .unwrap(),
            Value::Float(1.0)
        );
        assert_eq!(
            eval_pure("mod", &[Value::Float(5.5), Value::Float(2.0)])
                .unwrap()
                .unwrap(),
            Value::Float(1.5)
        );
    }
}
