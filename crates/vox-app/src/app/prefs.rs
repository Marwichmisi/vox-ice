//! User preferences persisted as TOML (XDG config dir).
//!
//! `~/.config/vox-ice/config.toml` (or `$XDG_CONFIG_HOME/vox-ice/`).
//! Loaded at startup, saved explicitly from the Preferences panel.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Prefs {
    /// Mesh export scale (reference `io_obj`/`io_mc` scale, default 0.1).
    pub mesh_scale: f32,
    /// Directory for console/render exports.
    pub export_dir: String,
    /// egui zoom factor applied at startup.
    pub ui_scale: f32,
    /// i18n dictionary path (`"key"="value"` lines, reference format).
    pub dict_path: String,
    /// Merge coplanar faces on OBJ/PLY mesh export (io option).
    pub merge_faces: bool,
    /// Ambient light level for the realtime raycaster (0..=1).
    pub ambient: f32,
    /// Render framebuffer cap in pixels per side (reference buffer pref).
    pub render_buffer: u32,
    /// Workspace directory holding project/pattern `.vox` files
    /// (reference `$/vox` file-list root).
    #[serde(default = "default_workspace_dir")]
    pub workspace_dir: String,
    /// Mesh export winding inversion (`io_*` cw option).
    #[serde(default)]
    pub io_cw: bool,
    /// Mesh export axis map for OBJ/PLY (reference `io_obj`/`io_ply`
    /// axis keys; shipped default `XZ-Y`).
    #[serde(default = "default_io_axis")]
    pub io_axis: String,
    /// Axis map for marching-cubes/cube exports (reference `io_mc`/
    /// `io_cube` axis keys; shipped defaults `XYZ`, distinct from
    /// `io_obj`).
    #[serde(default = "default_io_mc_axis")]
    pub io_mc_axis: String,
    /// Sprite voxel size for `io_2d` export (shipped default 16).
    #[serde(default = "default_io_2d_size")]
    pub io_2d_size: u32,
    /// Shadow pass toggle for `io_2d` export (shipped default on).
    #[serde(default = "default_true")]
    pub io_2d_shadow: bool,
    /// Outline pass toggle for `io_2d` export (shipped default off).
    #[serde(default)]
    pub io_2d_outline: bool,
    /// Bevel/outline pass toggle for `io_iso` export (shipped on).
    #[serde(default = "default_true")]
    pub io_iso_outline: bool,
    /// Gap margin for `io_cube` export (shipped default 0.1).
    #[serde(default = "default_io_cube_margin")]
    pub io_cube_margin: f32,
    /// Camera control speeds (reference camera panel): pan /
    /// rotate / zoom multipliers, default 1.0.
    #[serde(default = "default_one")]
    pub cam_pan_speed: f32,
    #[serde(default = "default_one")]
    pub cam_rotate_speed: f32,
    #[serde(default = "default_one")]
    pub cam_zoom_speed: f32,
    /// Persisted camera slots 0-9 (saved with slot 7 key / prefs save).
    /// Serialized as a map of occupied indices (TOML has no null).
    #[serde(
        default = "default_cam_slots",
        serialize_with = "serialize_cam_slots",
        deserialize_with = "deserialize_cam_slots"
    )]
    pub cam_slots: [Option<crate::camera::OrbitCamera>; 10],
}

fn default_one() -> f32 {
    1.0
}

fn default_cam_slots() -> [Option<crate::camera::OrbitCamera>; 10] {
    [None; 10]
}

fn serialize_cam_slots<S>(
    slots: &[Option<crate::camera::OrbitCamera>; 10],
    ser: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::ser::SerializeMap;
    let count = slots.iter().filter(|s| s.is_some()).count();
    let mut map = ser.serialize_map(Some(count))?;
    for (i, slot) in slots.iter().enumerate() {
        if let Some(cam) = slot {
            map.serialize_entry(&i.to_string(), cam)?;
        }
    }
    map.end()
}

fn deserialize_cam_slots<'de, D>(
    de: D,
) -> Result<[Option<crate::camera::OrbitCamera>; 10], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let map = std::collections::HashMap::<String, crate::camera::OrbitCamera>::deserialize(de)?;
    let mut out = [None; 10];
    for (k, v) in map {
        if let Ok(i) = k.parse::<usize>() {
            if i < 10 {
                out[i] = Some(v);
            }
        }
    }
    Ok(out)
}

fn default_io_axis() -> String {
    "XZ-Y".into()
}

fn default_io_mc_axis() -> String {
    "XYZ".into()
}

fn default_io_2d_size() -> u32 {
    16
}

fn default_true() -> bool {
    true
}

fn default_io_cube_margin() -> f32 {
    0.1
}

fn default_workspace_dir() -> String {
    "vox".into()
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            mesh_scale: 0.1,
            export_dir: "export".into(),
            ui_scale: 1.0,
            dict_path: "config/dict.txt".into(),
            // Reference ctor + shipped io_obj config: merge = 1 (§5).
            merge_faces: true,
            ambient: 0.35,
            render_buffer: 2048,
            workspace_dir: default_workspace_dir(),
            io_cw: false,
            io_axis: default_io_axis(),
            io_mc_axis: default_io_mc_axis(),
            io_2d_size: default_io_2d_size(),
            io_2d_shadow: true,
            io_2d_outline: false,
            io_iso_outline: true,
            io_cube_margin: default_io_cube_margin(),
            cam_pan_speed: 1.0,
            cam_rotate_speed: 1.0,
            cam_zoom_speed: 1.0,
            cam_slots: [None; 10],
        }
    }
}

pub fn hotkeys_path() -> PathBuf {
    config_path().with_file_name("hotkeys.toml")
}

pub fn load_hotkeys() -> std::collections::HashMap<String, String> {
    let Ok(text) = std::fs::read_to_string(hotkeys_path()) else {
        return std::collections::HashMap::new();
    };
    toml::from_str(&text).unwrap_or_default()
}

pub fn save_hotkeys(map: &std::collections::HashMap<String, String>) -> std::io::Result<()> {
    let path = hotkeys_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = toml::to_string(map).map_err(std::io::Error::other)?;
    std::fs::write(&path, text)
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("vox-ice").join("config.toml")
}

/// Apply a parsed reference `config.txt` (F-07) over these prefs:
/// `io_obj`/`io_mc` axis+scale, `io_cube` margin, `io_2d` sprite
/// parameters, `io_iso` outline, `view.ui_scale`, and the
/// workspace/export directory keys (`$/vox` -> relative `vox`).
pub fn apply_ref_config(p: &mut Prefs, cfg: &vox_formats::configtxt::RefConfig) {
    if let Some(axis) = cfg.mesh_axis("io_obj") {
        p.io_axis = axis;
    }
    if let Some(axis) = cfg.mesh_axis("io_mc") {
        p.io_mc_axis = axis;
    }
    p.mesh_scale = cfg.mesh_scale("io_obj");
    p.io_cube_margin = cfg.cube_margin();
    let s2d = cfg.sprite2d_params();
    p.io_2d_size = s2d.size_px;
    p.io_2d_shadow = s2d.shadow;
    p.io_2d_outline = s2d.outline;
    p.io_iso_outline = cfg.iso_params().outline;
    p.ui_scale = cfg.ui_scale();
    let strip_root = |v: &str| v.strip_prefix("$/").unwrap_or(v).to_string();
    if let Some(d) = cfg.get("workspace", "dir_model") {
        p.workspace_dir = strip_root(d);
    }
    if let Some(d) = cfg.get("workspace", "dir_export") {
        p.export_dir = strip_root(d);
    }
}

/// Probe the shipped-layout `config.txt` locations (cwd `config/`,
/// next to the executable's `config/`, dict sibling) and apply the
/// first that parses. Returns true when a config was applied.
pub fn apply_shipped_config(p: &mut Prefs) -> bool {
    let mut candidates = vec![PathBuf::from("config/config.txt")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("config/config.txt"));
        }
    }
    if let Some(parent) = PathBuf::from(&p.dict_path).parent() {
        candidates.push(parent.join("config.txt"));
    }
    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(&path) {
            apply_ref_config(p, &vox_formats::configtxt::parse_ref_config(&text));
            return true;
        }
    }
    false
}

pub fn load() -> Prefs {
    let path = config_path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut prefs: Prefs = toml::from_str(&text).unwrap_or_default();
    // Reference `config.txt` (shipped layout) seeds io_*/view
    // settings; keys the user's TOML sets explicitly win over it.
    let toml_keys: Vec<String> = toml::from_str::<toml::Value>(&text)
        .ok()
        .and_then(|v| v.as_table().map(|t| t.keys().cloned().collect()))
        .unwrap_or_default();
    if apply_shipped_config(&mut prefs) {
        let from_toml: Prefs = toml::from_str(&text).unwrap_or_default();
        if toml_keys.iter().any(|k| k == "io_axis") {
            prefs.io_axis = from_toml.io_axis;
        }
        if toml_keys.iter().any(|k| k == "io_mc_axis") {
            prefs.io_mc_axis = from_toml.io_mc_axis;
        }
        if toml_keys.iter().any(|k| k == "mesh_scale") {
            prefs.mesh_scale = from_toml.mesh_scale;
        }
        if toml_keys.iter().any(|k| k == "io_cube_margin") {
            prefs.io_cube_margin = from_toml.io_cube_margin;
        }
        if toml_keys.iter().any(|k| k == "ui_scale") {
            prefs.ui_scale = from_toml.ui_scale;
        }
    }
    prefs
}

pub fn save(prefs: &Prefs) -> std::io::Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = toml::to_string(prefs).map_err(std::io::Error::other)?;
    std::fs::write(&path, text)
}

/// Parse a reference-style i18n dictionary: `"key"="value"` per line.
pub fn load_dict(path: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return map;
    };
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('"') {
            continue;
        }
        let mut parts = line.split('"');
        let _ = parts.next();
        let Some(k) = parts.next() else { continue };
        let Some(v) = parts.nth(1) else { continue };
        if !v.is_empty() {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    #[test]
    fn prefs_roundtrip_preserves_fields_and_slots() {
        let mut p = Prefs::default();
        p.workspace_dir = "custom/ws".into();
        p.io_axis = "XYZ".into();
        p.io_mc_axis = "XZ-Y".into();
        p.io_2d_size = 8;
        p.io_cube_margin = 0.25;
        p.io_cw = true;
        p.merge_faces = false;
        p.cam_slots[3] = Some(crate::camera::OrbitCamera::default());
        let text = toml::to_string(&p).unwrap();
        let back: Prefs = toml::from_str(&text).unwrap();
        assert_eq!(back.workspace_dir, "custom/ws");
        assert_eq!(back.io_axis, "XYZ");
        assert_eq!(back.io_mc_axis, "XZ-Y");
        assert_eq!(back.io_2d_size, 8);
        assert!((back.io_cube_margin - 0.25).abs() < 1e-6);
        assert!(back.io_cw);
        assert!(!back.merge_faces);
        assert!(back.cam_slots[3].is_some());
        assert!(back.cam_slots[0].is_none());
    }

    #[test]
    fn shipped_config_txt_seeds_io_prefs() {
        // F-07: reference config.txt blocks map onto prefs fields.
        let text = "workspace :\n{\n dir_model : [[$/vox]]\n dir_export : [[$/export]]\n}\n\
            io_obj :\n{\n scale : '0.25'\n axis : 'XYZ'\n}\n\
            io_mc :\n{\n axis : 'XZ-Y'\n}\n\
            io_cube :\n{\n margin : '0.3'\n}\n\
            io_2d :\n{\n size : '8'\n shadow : '0'\n outline : '1'\n}\n\
            io_iso :\n{\n outline : '0'\n}\n\
            view :\n{\n ui_scale : '1.5'\n}\n";
        let cfg = vox_formats::configtxt::parse_ref_config(text);
        let mut p = Prefs::default();
        apply_ref_config(&mut p, &cfg);
        assert_eq!(p.io_axis, "XYZ");
        assert_eq!(p.io_mc_axis, "XZ-Y");
        assert!((p.mesh_scale - 0.25).abs() < 1e-6);
        assert!((p.io_cube_margin - 0.3).abs() < 1e-6);
        assert_eq!(p.io_2d_size, 8);
        assert!(!p.io_2d_shadow && p.io_2d_outline);
        assert!(!p.io_iso_outline);
        assert!((p.ui_scale - 1.5).abs() < 1e-6);
        assert_eq!(p.workspace_dir, "vox");
        assert_eq!(p.export_dir, "export");
    }
}
