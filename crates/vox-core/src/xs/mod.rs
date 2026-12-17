//! XS voxel shaders — a sandboxed, deterministic interpreter subset.
//!
//! Reference XS is GLSL executed on the editor GPU with no visible
//! sandbox. Vox Ice (ADR-0001, double-track decision) instead interprets
//! a restricted subset in pure Rust:
//!
//! - functions returning/accepting `float|vec2|vec3|vec4|int`, locals,
//!   `const`, assignments (incl. compound and swizzle writes), `if`,
//!   `for`, `return`, ternary, short-circuit `&&`/`||`;
//! - builtins: `sin cos atan atan2 pow sqrt abs floor fract mod step
//!   smoothstep clamp mix min max length dot cross normalize`, vec
//!   constructors and `float()`/`int()` casts;
//! - host functions `voxel(vec3)`, `palette(float)`, `color_sel(float)`;
//! - host uniforms `i_volume_size`, `i_color_index`, `i_num_color_sels`,
//!   `i_frame`, `i_num_frames`, `i_iter`, `i_args[16]`, plus every
//!   `// arg` declared in the `xs_begin..xs_end` metadata block.
//!
//! Safety: no file/network/clock access exists in this language, call
//! depth is capped, and every voxel evaluation runs under a step budget
//! (see `eval::EvalError::BudgetExceeded`). Non-finite results become
//! empty voxels. Applying a shader builds a fresh model: any error
//! leaves the caller's model untouched.
//!
//! The seven shaders shipped with the reference (`sphere`, `round`,
//! `torus`, `gear`, `poly`, `mandelbulb`, `stair`) are covered by tests
//! in this module's test suite (sources read in the audit workspace).

pub mod ast;
pub mod builtins;
pub mod call;
pub mod eval;
pub mod lexer;
pub mod parser;
pub mod value;

use std::collections::HashMap;

use crate::{Model, Palette};

pub use ast::ArgMeta;
pub use eval::{EvalError, XsEnv};
pub use parser::ParseError;

#[derive(Debug, thiserror::Error)]
pub enum XsError {
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error(transparent)]
    Eval(#[from] EvalError),
    #[error("shader has no map(vec3) function")]
    NoMap,
    #[error(transparent)]
    Model(#[from] crate::model::ModelError),
}

/// Parameters for one shader application over a whole model.
#[derive(Clone, Debug)]
pub struct XsParams {
    /// Named `m_*` args (override metadata defaults).
    pub args: HashMap<String, f32>,
    /// `i_args[0..16]` positional args.
    pub args16: [f32; 16],
    /// Selected colors for `color_sel()` (empty = fall back to `color_index`).
    pub sels: Vec<u8>,
    pub color_index: u8,
    /// How many times to run map() (each pass reads the previous result
    /// through `voxel()`); `i_iter` exposes the pass index.
    pub iterations: u32,
    pub frame: f32,
    pub num_frames: f32,
    /// Mirror flags per axis (`b_mirror_x/y/z` settings), exposed as
    /// the `i_mirror` vec3 uniform (1.0 = mirrored on that axis).
    /// Independent of `axis` (REA `docs/reverse/09-rea-xs-globals.md`).
    pub mirror: [bool; 3],
    /// Axis flags per axis (`b_axis_x/y/z` settings), exposed as the
    /// `i_axis` vec3 uniform, independent of `mirror`.
    pub axis: [bool; 3],
    /// `i_rand` vec4 for this evaluation (B path: advance an
    /// [`XS_RAND_SEED`] xorshift128 state once per apply via
    /// [`xs_rand_step`]; A/single-pass path: `[0.0; 4]`).
    pub rand: [f32; 4],
    /// Interpreter steps allowed per voxel evaluation.
    pub step_budget_per_voxel: u64,
}

/// Constructor seed of the reference `MV_CMD_VoxelShader` RNG state
/// (REA `09-rea-xs-globals.md` §5, ctor `0x1400bbf20`).
pub const XS_RAND_SEED: [u32; 4] = [17, 59, 103, 157];

/// One xorshift128-style step of the reference XS RNG
/// (`FUN_140002410`): advances `state` in place and returns the
/// `i_rand` vec4 in `[0, 1)` with components in reversed order
/// (`f(n3), f(n2), f(n1), f(n0)`, `f(x) = (x & 0x7FFFFF) * 2^-23`).
pub fn xs_rand_step(state: &mut [u32; 4]) -> [f32; 4] {
    let t = |x: u32| x ^ (x << 11);
    let (t0, t1, t2, t3) = (t(state[0]), t(state[1]), t(state[2]), t(state[3]));
    let n0 = ((state[3] >> 11) ^ t0) >> 8 ^ state[3] ^ t0;
    let n1 = ((n0 >> 11) ^ t1) >> 8 ^ n0 ^ t1;
    let n2 = ((n1 >> 11) ^ t2) >> 8 ^ n1 ^ t2;
    let n3 = ((n2 >> 11) ^ t3) >> 8 ^ n2 ^ t3;
    *state = [n0, n1, n2, n3];
    let f = |x: u32| ((x & 0x7f_ffff) as f64 * (1.0 / 8_388_608.0)) as f32;
    [f(n3), f(n2), f(n1), f(n0)]
}

impl Default for XsParams {
    fn default() -> Self {
        Self {
            args: HashMap::new(),
            args16: [0.0; 16],
            sels: Vec::new(),
            color_index: 1,
            iterations: 1,
            frame: 0.0,
            num_frames: 1.0,
            mirror: [false; 3],
            axis: [false; 3],
            rand: [0.0; 4],
            step_budget_per_voxel: 100_000,
        }
    }
}

fn quoted_after(line: &str, key: &str) -> Option<String> {
    let pos = line.find(key)?;
    let rest = &line[pos + key.len()..];
    let start = rest.find('\'')? + 1;
    let end = rest[start..].find('\'')? + start;
    Some(rest[start..end].to_string())
}

/// Extract `// arg : { var = 'm_x' name = 'X' value = '1' range = '0 10' ... }`
/// entries from the `xs_begin..xs_end` block. Malformed lines yield
/// defaults (0.0) rather than failing the whole shader load — matching
/// the reference's forgiving metadata handling, but never silently:
/// callers can inspect the returned metadata.
pub fn parse_metadata(src: &str) -> Vec<ArgMeta> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in src.lines() {
        if line.contains("xs_begin") {
            in_block = true;
            continue;
        }
        if line.contains("xs_end") {
            in_block = false;
            continue;
        }
        if !in_block || !line.contains("arg") {
            continue;
        }
        let Some(var) = quoted_after(line, "var") else {
            continue;
        };
        let name = quoted_after(line, "name").unwrap_or_default();
        let default = quoted_after(line, "value")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0.0);
        let range = quoted_after(line, "range")
            .and_then(|r| {
                let mut it = r.split_whitespace();
                Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
            })
            .unwrap_or((0.0, 0.0));
        out.push(ArgMeta {
            var,
            name,
            default,
            range,
        });
    }
    out
}

/// Apply an XS shader to a whole model, returning a new model.
/// `map()` runs once per voxel centre `(x+.5, y+.5, z+.5)`.
pub fn apply_xs(
    model: &Model,
    palette: &Palette,
    src: &str,
    params: &XsParams,
) -> Result<Model, XsError> {
    let prog = parser::parse(src)?;
    if prog.find("map").is_none() {
        return Err(XsError::NoMap);
    }
    let metadata = parse_metadata(src);
    let size = model.size();
    let mut current = model.clone();
    let passes = params.iterations.max(1);
    for iter in 0..passes {
        let mut globals: HashMap<String, value::Value> = HashMap::new();
        globals.insert(
            "i_volume_size".into(),
            value::Value::Vec3([size[0] as f32, size[1] as f32, size[2] as f32]),
        );
        globals.insert(
            "i_color_index".into(),
            value::Value::Float(params.color_index as f32),
        );
        globals.insert(
            "i_num_color_sels".into(),
            value::Value::Int(params.sels.len().max(1) as i32),
        );
        globals.insert("i_frame".into(), value::Value::Float(params.frame));
        globals.insert(
            "i_num_frames".into(),
            value::Value::Float(params.num_frames),
        );
        globals.insert("i_iter".into(), value::Value::Float(iter as f32));
        // camelCase aliases (REA 09 §1).
        globals.insert("iIter".into(), value::Value::Float(iter as f32));
        globals.insert("iFrame".into(), value::Value::Float(params.frame));
        let mirror_v = value::Value::Vec3([
            if params.mirror[0] { 1.0 } else { 0.0 },
            if params.mirror[1] { 1.0 } else { 0.0 },
            if params.mirror[2] { 1.0 } else { 0.0 },
        ]);
        globals.insert("i_mirror".into(), mirror_v);
        // i_axis is an independent setting (b_axis_x/y/z), NOT the
        // mirror flags (REA 09 §3) - uploaded verbatim as 0.0/1.0.
        let axis_v = value::Value::Vec3([
            if params.axis[0] { 1.0 } else { 0.0 },
            if params.axis[1] { 1.0 } else { 0.0 },
            if params.axis[2] { 1.0 } else { 0.0 },
        ]);
        globals.insert("i_axis".into(), axis_v);
        // i_rand: constant for every iteration/voxel of this apply
        // (B path advances the RNG once per apply, before the loop).
        globals.insert("i_rand".into(), value::Value::Vec4(params.rand));
        globals.insert("iRand".into(), value::Value::Vec4(params.rand));
        globals.insert("iMirror".into(), mirror_v);
        globals.insert("iAxis".into(), axis_v);
        for meta in &metadata {
            let v = params.args.get(&meta.var).copied().unwrap_or(meta.default);
            globals.insert(meta.var.clone(), value::Value::Float(v));
        }
        for (k, v) in &params.args {
            globals.entry(k.clone()).or_insert(value::Value::Float(*v));
        }
        let env = XsEnv {
            model: &current,
            palette,
            color_index: params.color_index as f32,
            num_color_sels: params.sels.len().max(1) as i32,
            sels: &params.sels,
            args16: params.args16,
            color_sels: (0..256)
                .map(|i| {
                    let c = palette.get(i as u8);
                    [
                        c.r as f32 / 255.0,
                        c.g as f32 / 255.0,
                        c.b as f32 / 255.0,
                        c.a as f32 / 255.0,
                    ]
                })
                .collect(),
            frame: params.frame,
            num_frames: params.num_frames,
            iter: iter as f32,
        };
        let mut exec = eval::Executor::new(&prog, &env, globals, params.step_budget_per_voxel);
        let mut out = Model::new(size)?;
        for z in 0..size[2] {
            for y in 0..size[1] {
                for x in 0..size[0] {
                    exec.reset_budget(params.step_budget_per_voxel);
                    let v = exec.run_map([x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5])?;
                    let idx = if v.is_finite() {
                        v.round().clamp(0.0, 255.0) as u8
                    } else {
                        0
                    };
                    if idx != 0 {
                        out.set(x, y, z, idx)?;
                    }
                }
            }
        }
        current = out;
    }
    Ok(current)
}

#[cfg(test)]
mod tests;
