//! Tree-walking evaluator with a deterministic step budget.
//!
//! There is no wall-clock timeout (that would be non-deterministic):
//! execution is bounded by `steps_left`, decremented on every statement
//! and expression node. A shader that loops forever fails with
//! [`EvalError::BudgetExceeded`] and leaves the caller's model untouched.

use std::collections::{HashMap, HashSet};

use crate::{Model, Palette};

use super::ast::*;
use super::builtins::BuiltinError;
use super::value::Value;

#[derive(Debug, thiserror::Error)]
pub enum EvalError {
    #[error("unknown identifier '{0}' (not a uniform, arg, local or builtin)")]
    UnknownIdentifier(String),
    #[error("unknown function '{0}'")]
    UnknownFunction(String),
    #[error("type error: {0}")]
    Type(String),
    #[error("step budget exceeded (possible infinite loop in shader)")]
    BudgetExceeded,
    #[error("call depth exceeded")]
    DepthExceeded,
    #[error("builtin error: {0}")]
    Builtin(#[from] BuiltinError),
}

/// Host environment visible to builtins.
pub struct XsEnv<'a> {
    pub model: &'a Model,
    pub palette: &'a Palette,
    pub color_index: f32,
    pub num_color_sels: i32,
    pub sels: &'a [u8],
    pub args16: [f32; 16],
    /// Normalized RGBA for all 256 palette entries (`i_color_sels`).
    pub color_sels: Vec<[f32; 4]>,
    pub frame: f32,
    pub num_frames: f32,
    pub iter: f32,
}

pub(super) enum Flow {
    Normal,
    Return(Value),
}

pub struct Executor<'p, 'e> {
    pub(super) prog: &'p Program,
    pub(super) env: &'e XsEnv<'e>,
    pub(super) globals: HashMap<String, Value>,
    pub(super) consts: HashSet<String>,
    pub(super) scopes: Vec<HashMap<String, Value>>,
    pub(super) steps_left: u64,
    pub(super) depth: usize,
}

impl<'p, 'e> Executor<'p, 'e> {
    pub fn new(
        prog: &'p Program,
        env: &'e XsEnv<'e>,
        globals: HashMap<String, Value>,
        budget: u64,
    ) -> Self {
        Self {
            prog,
            env,
            globals,
            consts: HashSet::new(),
            scopes: vec![HashMap::new()],
            steps_left: budget,
            depth: 0,
        }
    }

    /// Replenish the per-voxel step budget (called by the volume driver).
    pub fn reset_budget(&mut self, budget: u64) {
        self.steps_left = budget;
    }

    pub(super) fn tick(&mut self) -> Result<(), EvalError> {
        self.steps_left = self
            .steps_left
            .checked_sub(1)
            .ok_or(EvalError::BudgetExceeded)?;
        Ok(())
    }

    /// Entry point: call `map(vec3)` and return its float result.
    pub fn run_map(&mut self, v: [f32; 3]) -> Result<f32, EvalError> {
        let out = self.call("map", &[Value::Vec3(v)])?;
        out.as_float()
            .ok_or_else(|| EvalError::Type("map() must return float".into()))
    }

    pub(super) fn lookup(&self, name: &str) -> Option<Value> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(*v);
            }
        }
        self.globals.get(name).copied()
    }

    fn assign_var(&mut self, name: &str, value: Value) -> Result<(), EvalError> {
        if self.consts.contains(name) {
            return Err(EvalError::Type(format!("cannot assign to const '{name}'")));
        }
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_string(), value);
                return Ok(());
            }
        }
        if self.globals.contains_key(name) {
            self.globals.insert(name.to_string(), value);
            return Ok(());
        }
        Err(EvalError::UnknownIdentifier(name.to_string()))
    }

    pub(super) fn exec_block(&mut self, stmts: &[Stmt]) -> Result<Flow, EvalError> {
        for s in stmts {
            match self.exec(s)? {
                Flow::Normal => {}
                r => return Ok(r),
            }
        }
        Ok(Flow::Normal)
    }

    fn exec(&mut self, stmt: &Stmt) -> Result<Flow, EvalError> {
        self.tick()?;
        match stmt {
            Stmt::Decl {
                ty,
                name,
                init,
                is_const,
            } => {
                let v = match init {
                    Some(e) => self
                        .eval(e)?
                        .coerce(ty)
                        .ok_or_else(|| EvalError::Type(format!("cannot initialize {name}:{ty}")))?,
                    None => Value::zero_for(ty),
                };
                if *is_const {
                    self.consts.insert(name.clone());
                }
                self.scopes.last_mut().unwrap().insert(name.clone(), v);
                Ok(Flow::Normal)
            }
            Stmt::Assign { target, op, value } => {
                self.assign(target, op, value)?;
                Ok(Flow::Normal)
            }
            Stmt::ExprStmt(e) => {
                self.eval(e)?;
                Ok(Flow::Normal)
            }
            Stmt::Return(e) => Ok(Flow::Return(self.eval(e)?)),
            Stmt::If {
                cond,
                then,
                otherwise,
            } => {
                if self.eval(cond)?.truthy() {
                    self.exec_block(then)
                } else {
                    self.exec_block(otherwise)
                }
            }
            Stmt::For {
                init,
                cond,
                step,
                body,
            } => {
                if let Some(i) = init {
                    self.exec(i)?;
                }
                loop {
                    self.tick()?;
                    if let Some(c) = cond {
                        if !self.eval(c)?.truthy() {
                            break;
                        }
                    }
                    match self.exec_block(body)? {
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        Flow::Normal => {}
                    }
                    if let Some(s) = step {
                        self.exec(s)?;
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Block(stmts) => {
                self.scopes.push(HashMap::new());
                let r = self.exec_block(stmts);
                self.scopes.pop();
                r
            }
        }
    }

    fn assign(&mut self, target: &Expr, op: &str, value_src: &Expr) -> Result<(), EvalError> {
        let rhs = self.eval(value_src)?;
        let apply_op =
            |cur: Value, rhs: Value, op: &str, ex: &mut Self| -> Result<Value, EvalError> {
                match op {
                    "=" => Ok(rhs),
                    "+=" => ex.arith(BinOp::Add, cur, rhs),
                    "-=" => ex.arith(BinOp::Sub, cur, rhs),
                    "*=" => ex.arith(BinOp::Mul, cur, rhs),
                    "/=" => ex.arith(BinOp::Div, cur, rhs),
                    _ => Err(EvalError::Type(format!("unknown assign op {op}"))),
                }
            };
        match target {
            Expr::Var(name) => {
                let cur = self
                    .lookup(name)
                    .ok_or_else(|| EvalError::UnknownIdentifier(name.clone()))?;
                let new = apply_op(cur, rhs, op, self)?;
                self.assign_var(name, new)
            }
            Expr::Swizzle(base, fields) => {
                if let Expr::Var(name) = &**base {
                    let cur = self
                        .lookup(name)
                        .ok_or_else(|| EvalError::UnknownIdentifier(name.clone()))?;
                    let cur_field = cur
                        .swizzle(fields)
                        .ok_or_else(|| EvalError::Type(format!("bad swizzle .{fields}")))?;
                    let new_field = apply_op(cur_field, rhs, op, self)?;
                    let merged = cur
                        .with_swizzle(fields, new_field)
                        .ok_or_else(|| EvalError::Type(format!("bad swizzle write .{fields}")))?;
                    self.assign_var(name, merged)
                } else {
                    Err(EvalError::Type(
                        "swizzle assignment needs a variable".into(),
                    ))
                }
            }
            _ => Err(EvalError::Type("invalid assignment target".into())),
        }
    }

    fn arith(&mut self, op: BinOp, a: Value, b: Value) -> Result<Value, EvalError> {
        self.tick()?;
        if let (Value::Int(x), Value::Int(y)) = (a, b) {
            let r = match op {
                BinOp::Add => x.wrapping_add(y),
                BinOp::Sub => x.wrapping_sub(y),
                BinOp::Mul => x.wrapping_mul(y),
                BinOp::Div => {
                    if y == 0 {
                        0
                    } else {
                        x / y
                    }
                }
                BinOp::Mod => {
                    if y == 0 {
                        0
                    } else {
                        x % y
                    }
                }
                _ => return Err(EvalError::Type("bad int op".into())),
            };
            return Ok(Value::Int(r));
        }
        let (ca, cb, shape) = Value::broadcast(a, b)
            .ok_or_else(|| EvalError::Type("shape mismatch in arithmetic".into()))?;
        let f = |x: f32, y: f32| match op {
            BinOp::Add => x + y,
            BinOp::Sub => x - y,
            BinOp::Mul => x * y,
            BinOp::Div => x / y,
            BinOp::Mod => {
                if y == 0.0 {
                    0.0
                } else {
                    x - y * (x / y).floor()
                }
            }
            _ => 0.0,
        };
        let out: Vec<f32> = ca.iter().zip(&cb).map(|(x, y)| f(*x, *y)).collect();
        Ok(Value::from_comps(shape, &out))
    }

    fn compare(&self, op: BinOp, a: Value, b: Value) -> Result<Value, EvalError> {
        let (x, y) = match (a.as_float(), b.as_float()) {
            (Some(x), Some(y)) => (x, y),
            _ => return Err(EvalError::Type("comparison needs scalars".into())),
        };
        let r = match op {
            BinOp::Eq => x == y,
            BinOp::Ne => x != y,
            BinOp::Lt => x < y,
            BinOp::Le => x <= y,
            BinOp::Gt => x > y,
            BinOp::Ge => x >= y,
            _ => return Err(EvalError::Type("bad comparison op".into())),
        };
        Ok(Value::Int(if r { 1 } else { 0 }))
    }

    fn eval(&mut self, expr: &Expr) -> Result<Value, EvalError> {
        self.tick()?;
        match expr {
            Expr::Num(v, is_float) => Ok(if *is_float {
                Value::Float(*v)
            } else {
                Value::Int(*v as i32)
            }),
            Expr::Var(name) => {
                if name == "i_args" {
                    return Err(EvalError::Type(
                        "i_args needs an index, e.g. i_args[0]".into(),
                    ));
                }
                if name == "i_color_sels" {
                    return Err(EvalError::Type(
                        "i_color_sels needs an index, e.g. i_color_sels[0]".into(),
                    ));
                }
                self.lookup(name)
                    .ok_or_else(|| EvalError::UnknownIdentifier(name.clone()))
            }
            Expr::Index(base, idx) => {
                if let Expr::Var(name) = &**base {
                    if name == "i_args" {
                        let i = self.eval(idx)?.as_float().unwrap_or(-1.0).floor() as i64;
                        if !(0..16).contains(&i) {
                            return Err(EvalError::Type(format!(
                                "i_args index {i} out of range 0..16"
                            )));
                        }
                        return Ok(Value::Float(self.env.args16[i as usize]));
                    }
                    if name == "i_color_sels" {
                        let i = self.eval(idx)?.as_float().unwrap_or(-1.0).floor() as i64;
                        if !(0..256).contains(&i) {
                            return Err(EvalError::Type(format!(
                                "i_color_sels index {i} out of range 0..256"
                            )));
                        }
                        return Ok(Value::Vec4(self.env.color_sels[i as usize]));
                    }
                }
                Err(EvalError::Type(
                    "only i_args[...]/i_color_sels[...] indexing is supported".into(),
                ))
            }
            Expr::Call(name, args) => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.eval(a)?);
                }
                self.call(name, &vals)
            }
            Expr::Unary(op, e) => {
                let v = self.eval(e)?;
                Ok(match (*op, v) {
                    (UnOp::Neg, Value::Int(i)) => Value::Int(-i),
                    (UnOp::Neg, other) => {
                        let c: Vec<f32> = other.comps().iter().map(|x| -x).collect();
                        Value::from_comps(other.shape(), &c)
                    }
                    (UnOp::Not, other) => Value::Int(if other.truthy() { 0 } else { 1 }),
                })
            }
            Expr::Binary(op, l, r) => match op {
                BinOp::And => {
                    let a = self.eval(l)?;
                    if !a.truthy() {
                        return Ok(Value::Int(0));
                    }
                    Ok(Value::Int(if self.eval(r)?.truthy() { 1 } else { 0 }))
                }
                BinOp::Or => {
                    let a = self.eval(l)?;
                    if a.truthy() {
                        return Ok(Value::Int(1));
                    }
                    Ok(Value::Int(if self.eval(r)?.truthy() { 1 } else { 0 }))
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let (a, b) = (self.eval(l)?, self.eval(r)?);
                    self.compare(*op, a, b)
                }
                _ => {
                    let (a, b) = (self.eval(l)?, self.eval(r)?);
                    self.arith(*op, a, b)
                }
            },
            Expr::Ternary(c, a, b) => {
                if self.eval(c)?.truthy() {
                    self.eval(a)
                } else {
                    self.eval(b)
                }
            }
            Expr::Swizzle(base, fields) => {
                let v = self.eval(base)?;
                v.swizzle(fields).ok_or_else(|| {
                    EvalError::Type(format!("bad swizzle .{fields} on {}", v.ty_name()))
                })
            }
        }
    }
}
