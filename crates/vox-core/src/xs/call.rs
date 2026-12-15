//! Function-call dispatch for the XS evaluator (host builtins, pure
//! builtins, constructors, then user functions). Split from `eval.rs`
//! to keep files within the project's size budget.

use std::collections::HashMap;

use super::builtins;
use super::eval::{EvalError, Executor, Flow};
use super::value::Value;

impl<'p, 'e> Executor<'p, 'e> {
    pub(super) fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, EvalError> {
        self.tick()?;
        // Host builtins first.
        match name {
            "voxel" => {
                if args.len() != 1 {
                    return Err(EvalError::Type("voxel() takes 1 argument".into()));
                }
                let c = args[0].comps();
                if c.len() < 3 {
                    return Err(EvalError::Type("voxel() needs a vec3".into()));
                }
                let (x, y, z) = (
                    c[0].floor() as i32,
                    c[1].floor() as i32,
                    c[2].floor() as i32,
                );
                let size = self.env.model.size();
                if x < 0
                    || y < 0
                    || z < 0
                    || x as u32 >= size[0]
                    || y as u32 >= size[1]
                    || z as u32 >= size[2]
                {
                    return Ok(Value::Float(0.0));
                }
                let idx = self
                    .env
                    .model
                    .get(x as u32, y as u32, z as u32)
                    .unwrap_or(0);
                return Ok(Value::Float(idx as f32));
            }
            "palette" => {
                if args.len() != 1 {
                    return Err(EvalError::Type("palette() takes 1 argument".into()));
                }
                let i = args[0].as_float().unwrap_or(0.0).round().clamp(0.0, 255.0) as usize;
                let c = self.env.palette.get(i as u8);
                return Ok(Value::Vec4([
                    c.r as f32 / 255.0,
                    c.g as f32 / 255.0,
                    c.b as f32 / 255.0,
                    c.a as f32 / 255.0,
                ]));
            }
            "color_sel" => {
                if args.len() != 1 {
                    return Err(EvalError::Type("color_sel() takes 1 argument".into()));
                }
                if self.env.sels.is_empty() {
                    return Ok(Value::Float(self.env.color_index));
                }
                let k = args[0].as_float().unwrap_or(0.0).floor();
                let i = (k as i64).clamp(0, self.env.sels.len() as i64 - 1) as usize;
                return Ok(Value::Float(self.env.sels[i] as f32));
            }
            "float" => {
                return args
                    .first()
                    .and_then(|a| a.as_float())
                    .map(Value::Float)
                    .ok_or_else(|| EvalError::Type("float() conversion failed".into()));
            }
            "int" => {
                return args
                    .first()
                    .and_then(|a| a.as_float())
                    .map(|f| Value::Int(f as i32))
                    .ok_or_else(|| EvalError::Type("int() conversion failed".into()));
            }
            _ => {}
        }
        if let Some(r) = builtins::construct(name, args) {
            return r.map_err(EvalError::from);
        }
        if let Some(r) = builtins::eval_pure(name, args) {
            return r.map_err(EvalError::from);
        }
        let f = self
            .prog
            .find(name)
            .ok_or_else(|| EvalError::UnknownFunction(name.to_string()))?
            .clone();
        if self.depth >= 64 {
            return Err(EvalError::DepthExceeded);
        }
        if args.len() != f.params.len() {
            return Err(EvalError::Type(format!(
                "{name}() expects {} args, got {}",
                f.params.len(),
                args.len()
            )));
        }
        self.depth += 1;
        self.scopes.push(HashMap::new());
        let mut bind_err = None;
        for ((ty, pname), arg) in f.params.iter().zip(args) {
            match arg.coerce(ty) {
                Some(v) => {
                    self.scopes.last_mut().unwrap().insert(pname.clone(), v);
                }
                None => {
                    bind_err = Some(EvalError::Type(format!(
                        "arg {pname} cannot coerce to {ty}"
                    )));
                    break;
                }
            }
        }
        let result = if let Some(e) = bind_err {
            Err(e)
        } else {
            match self.exec_block(&f.body) {
                Ok(Flow::Return(v)) => v
                    .coerce(&f.ret_ty)
                    .ok_or_else(|| EvalError::Type(format!("{name}() return type mismatch"))),
                Ok(Flow::Normal) => Ok(Value::zero_for(&f.ret_ty)),
                Err(e) => Err(e),
            }
        };
        self.scopes.pop();
        self.depth -= 1;
        result
    }
}
