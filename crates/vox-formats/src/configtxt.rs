//! Reference `config.txt` settings (`io_*`, `view`, `render`,
//! `workspace` blocks). The shipped file uses a small block syntax:
//!
//! ```text
//! io_iso :
//! {
//!     size : '2' // voxel size : [1, 8]
//!     top  : '1.17 1.15 1.25'
//! }
//! ```
//!
//! Parsing is tolerant: `//` comments are stripped (outside quoted
//! values), values may be single-quoted (`'...'`) or bracketed
//! (`[[...]]`), and unknown blocks/keys are preserved verbatim in
//! [`RefConfig::blocks`] instead of being dropped.

use std::collections::HashMap;

use crate::iso::IsoParams;

/// `io_2d` sprite parameters (shipped defaults: 16px, shadow on,
/// outline off).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite2dParams {
    pub size_px: u32,
    pub shadow: bool,
    pub outline: bool,
}

impl Default for Sprite2dParams {
    fn default() -> Self {
        Self {
            size_px: 16,
            shadow: true,
            outline: false,
        }
    }
}

/// Parsed reference configuration: block name -> key -> raw value
/// (quotes/brackets stripped).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefConfig {
    pub blocks: HashMap<String, HashMap<String, String>>,
}

fn strip_comment(line: &str) -> &str {
    // `//` starts a comment unless inside a single-quoted value.
    let mut in_quote = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        match bytes[i] {
            b'\'' => in_quote = !in_quote,
            b'/' if !in_quote && bytes[i + 1] == b'/' => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if let Some(inner) = v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        inner.to_string()
    } else if let Some(inner) = v.strip_prefix("[[").and_then(|s| s.strip_suffix("]]")) {
        inner.to_string()
    } else {
        v.to_string()
    }
}

/// Parse reference `config.txt` text (never panics on garbage;
/// unrecognized lines are skipped).
pub fn parse_ref_config(text: &str) -> RefConfig {
    let mut cfg = RefConfig::default();
    let mut current: Option<String> = None;
    for raw in text.lines() {
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line == "{" || line == "}" {
            if line == "}" {
                current = None;
            }
            continue;
        }
        if let Some(name) = line.strip_suffix(':') {
            let name = name.trim();
            if !name.contains(char::is_whitespace) && !name.is_empty() {
                current = Some(name.to_string());
                continue;
            }
        }
        if let Some(block) = &current {
            if let Some((key, value)) = line.split_once(':') {
                let key = key.trim();
                if !key.is_empty() {
                    cfg.blocks
                        .entry(block.clone())
                        .or_default()
                        .insert(key.to_string(), unquote(value.trim()));
                }
            }
        }
    }
    cfg
}

impl RefConfig {
    /// Raw value for `block.key`, if present.
    pub fn get(&self, block: &str, key: &str) -> Option<&str> {
        self.blocks
            .get(block)
            .and_then(|b| b.get(key))
            .map(String::as_str)
    }

    fn get_f32(&self, block: &str, key: &str) -> Option<f32> {
        self.get(block, key).and_then(|v| v.trim().parse().ok())
    }

    fn get_bool(&self, block: &str, key: &str) -> Option<bool> {
        self.get(block, key).and_then(|v| match v.trim() {
            "1" | "true" | "True" | "TRUE" => Some(true),
            "0" | "false" | "False" | "FALSE" => Some(false),
            _ => v.trim().parse::<f32>().ok().map(|f| f != 0.0),
        })
    }

    fn get_vec3(&self, block: &str, key: &str) -> Option<[f32; 3]> {
        let v = self.get(block, key)?;
        let parts: Vec<f32> = v
            .split_whitespace()
            .filter_map(|p| p.parse().ok())
            .collect();
        if parts.len() == 3 {
            Some([parts[0], parts[1], parts[2]])
        } else {
            None
        }
    }

    /// `io_iso` parameters (shipped `config.txt` values as the
    /// fallback for any missing key, via [`IsoParams::default`]).
    pub fn iso_params(&self) -> IsoParams {
        let mut p = IsoParams::default();
        if let Some(v) = self.get_f32("io_iso", "size") {
            p.a = (v.round() as i32).clamp(1, 8);
            p.b = 2 * p.a;
        }
        if let Some(v) = self.get_f32("io_iso", "height") {
            p.c = (v.round() as i32).clamp(1, 24);
        }
        if let Some(v) = self.get_f32("io_iso", "view") {
            p.views = (v.round() as u32).clamp(1, 4);
        }
        if let Some(b) = self.get_bool("io_iso", "outline") {
            p.outline = b;
        }
        for (key, slot) in [
            ("top", &mut p.top),
            ("left", &mut p.left),
            ("right", &mut p.right),
            ("bevel", &mut p.bevel),
        ] {
            if let Some(v) = self.get_vec3("io_iso", key) {
                *slot = v;
            }
        }
        p
    }

    /// `io_2d` parameters.
    pub fn sprite2d_params(&self) -> Sprite2dParams {
        let mut p = Sprite2dParams::default();
        if let Some(v) = self.get_f32("io_2d", "size") {
            p.size_px = (v.round() as u32).clamp(1, 32);
        }
        if let Some(b) = self.get_bool("io_2d", "shadow") {
            p.shadow = b;
        }
        if let Some(b) = self.get_bool("io_2d", "outline") {
            p.outline = b;
        }
        p
    }

    /// `io_cube` gap margin (shipped default 0.1).
    pub fn cube_margin(&self) -> f32 {
        self.get_f32("io_cube", "margin")
            .unwrap_or(0.1)
            .clamp(0.0, 0.9)
    }

    /// Mesh export scale for an `io_obj`/`io_ply`/`io_mc`/`io_cube`/
    /// `io_point` block (shipped default 0.1, `io_point` 1.0).
    pub fn mesh_scale(&self, block: &str) -> f32 {
        let default = if block == "io_point" { 1.0 } else { 0.1 };
        self.get_f32(block, "scale").unwrap_or(default)
    }

    /// Axis key (`XYZ`/`XZ-Y`) for a mesh block, if configured.
    pub fn mesh_axis(&self, block: &str) -> Option<String> {
        self.get(block, "axis").map(|v| v.trim().to_string())
    }

    /// `view.ui_scale` (shipped default 1.125).
    pub fn ui_scale(&self) -> f32 {
        self.get_f32("view", "ui_scale").unwrap_or(1.125)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
workspace :
{
    dir_model : [[$/vox]]
    dir_export : [[$/export]]
}
io_iso :
{
    size : '3' // voxel size : [1, 8]
    height : '6'
    view : '2'
    outline : '0'
    top : '1.0 0.5 0.25'
}
io_2d :
{
    size : '8'
    shadow : '0'
    outline : '1'
}
io_obj :
{
    scale : '0.25'
    axis : 'XYZ'
    cw : '1'
    merge : '0'
}
io_cube :
{
    margin : '0.3'
}
";

    #[test]
    fn parses_blocks_and_typed_views() {
        let cfg = parse_ref_config(SAMPLE);
        assert_eq!(cfg.get("workspace", "dir_model"), Some("$/vox"));
        let iso = cfg.iso_params();
        assert_eq!(iso.a, 3);
        assert_eq!(iso.b, 6);
        assert_eq!(iso.c, 6);
        assert_eq!(iso.views, 2);
        assert!(!iso.outline);
        assert_eq!(iso.top, [1.0, 0.5, 0.25]);
        // Unconfigured light factors keep shipped defaults.
        assert_eq!(iso.left, IsoParams::default().left);
        let s2d = cfg.sprite2d_params();
        assert_eq!(s2d.size_px, 8);
        assert!(!s2d.shadow);
        assert!(s2d.outline);
        assert_eq!(cfg.mesh_scale("io_obj"), 0.25);
        assert_eq!(cfg.mesh_axis("io_obj").as_deref(), Some("XYZ"));
        assert_eq!(cfg.mesh_scale("io_point"), 1.0);
        assert!((cfg.cube_margin() - 0.3).abs() < 1e-6);
    }

    #[test]
    fn garbage_and_empty_yield_defaults() {
        for text in ["", "not a config at all {{{", "io_iso :\n{\n size : 'x'\n}"] {
            let cfg = parse_ref_config(text);
            assert_eq!(cfg.iso_params(), IsoParams::default());
            assert_eq!(cfg.sprite2d_params(), Sprite2dParams::default());
        }
    }
}
