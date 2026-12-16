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
    /// Persisted camera slots 0-9 (saved with slot 7 key / prefs save).
    #[serde(default)]
    pub cam_slots: [Option<crate::camera::OrbitCamera>; 10],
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

pub fn load() -> Prefs {
    let path = config_path();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Prefs::default();
    };
    toml::from_str(&text).unwrap_or_default()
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
