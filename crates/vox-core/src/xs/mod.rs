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
    /// Mirror flags per axis, exposed as `i_mirror`/`i_axis` vec3 uniforms
    /// (1.0 = mirrored on that axis) if the shader mirrors coordinates.
    pub mirror: [bool; 3],
    /// Interpreter steps allowed per voxel evaluation.
    pub step_budget_per_voxel: u64,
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
        let mirror_v = value::Value::Vec3([
            if params.mirror[0] { 1.0 } else { 0.0 },
            if params.mirror[1] { 1.0 } else { 0.0 },
            if params.mirror[2] { 1.0 } else { 0.0 },
        ]);
        globals.insert("i_mirror".into(), mirror_v);
        globals.insert("i_axis".into(), mirror_v);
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
mod tests {
    use super::*;

    fn vol(palette: &Palette) -> Model {
        let _ = palette;
        Model::new([8, 8, 8]).unwrap()
    }

    #[test]
    fn metadata_parsed() {
        let src = "// xs_begin\n// arg : { var = 'm_radius' name = 'Radius' value = '5' range = '0 64' }\n// xs_end\nfloat map(vec3 v){ return 0.0; }";
        let m = parse_metadata(src);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].var, "m_radius");
        assert_eq!(m[0].default, 5.0);
        assert_eq!(m[0].range, (0.0, 64.0));
    }

    #[test]
    fn sphere_shader_fills_inside_only() {
        let src = "float map(vec3 v){ v = (v - i_volume_size * 0.5) / (i_volume_size * 0.5); return i_color_index * step(length(v), 1.0); }";
        let pal = Palette::default();
        let out = apply_xs(&vol(&pal), &pal, src, &XsParams::default()).unwrap();
        assert!(out.voxel_count() > 100 && out.voxel_count() < 512);
        assert_eq!(out.get(4, 4, 4).unwrap(), 1);
        assert_eq!(out.get(0, 0, 0).unwrap(), 0);
    }

    #[test]
    fn budgets_and_unknowns_fail_cleanly() {
        let pal = Palette::default();
        let loop_src = "float map(vec3 v){ float a = 0.0; for(int i=0; i<999999; i++){ a += 1.0; } return a; }";
        let p = XsParams {
            step_budget_per_voxel: 1_000,
            ..Default::default()
        };
        assert!(matches!(
            apply_xs(&vol(&pal), &pal, loop_src, &p),
            Err(XsError::Eval(EvalError::BudgetExceeded))
        ));
        let bad = "float map(vec3 v){ return nope; }";
        assert!(apply_xs(&vol(&pal), &pal, bad, &XsParams::default()).is_err());
    }

    #[test]
    fn shipped_shaders_run() {
        // Sources are read from the reference folder when present:
        // $VOX_FIXTURES_DIR/shader, else the audit workspace path.
        // Skipped only in clean checkouts without any reference folder.
        let env_base = std::env::var("VOX_FIXTURES_DIR").ok();
        let base = match &env_base {
            Some(d) => {
                let dir = std::path::PathBuf::from(d);
                [dir.join("shader"), dir.join("../shader"), dir.clone()]
                    .into_iter()
                    .find(|p| p.join("sphere.txt").exists())
                    .unwrap_or_else(|| dir.join("shader"))
            }
            None => std::path::PathBuf::from(
                "/media/marwane/70C22D9422EFD8893/REA/vox/MagicaVoxel-0.99.7.1-win64/shader",
            ),
        };
        let pal = Palette::default();
        let mut counts = Vec::new();
        for name in [
            "sphere",
            "round",
            "torus",
            "gear",
            "poly",
            "mandelbulb",
            "stair",
        ] {
            let Ok(src) = std::fs::read_to_string(base.join(format!("{name}.txt"))) else {
                if env_base.is_some() {
                    panic!("VOX_FIXTURES_DIR set but shader {name}.txt missing in {base:?}");
                }
                continue;
            };
            let p = XsParams {
                sels: vec![7, 8, 9],
                args: [("m_radius".into(), 3.0), ("m_gear".into(), 6.0)]
                    .into_iter()
                    .collect(),
                ..Default::default()
            };
            let out = apply_xs(&vol(&pal), &pal, &src, &p)
                .unwrap_or_else(|e| panic!("shader {name} failed: {e}"));
            let n = out.voxel_count();
            assert!(n > 0, "shader {name} produced an empty volume");
            eprintln!("shader {name}: {n} voxels");
            counts.push(n);
        }
        if std::env::var("VOX_FIXTURES_DIR").is_ok() {
            assert_eq!(counts.len(), 7, "all 7 shipped shaders must run");
            // Distinct shaders must not collapse to identical volumes
            // on the same 8^3 input (count signature sanity).
            let mut uniq = counts.clone();
            uniq.sort_unstable();
            uniq.dedup();
            assert!(uniq.len() >= 5, "shader outputs too uniform: {counts:?}");
        }
    }
}
