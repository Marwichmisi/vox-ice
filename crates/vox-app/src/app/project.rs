//! Project open/save, native dialogs, snap capture (extracted
//! from app.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    pub(super) fn load_from(&mut self, path: &std::path::Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("open failed: {e}");
                return;
            }
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let result: Result<Document, String> = match ext.as_str() {
            "vox" => vox_formats::parse_vox(&bytes)
                .map(|r| r.document)
                .map_err(|e| e.to_string()),
            "ice" => vox_ice::read_ice(&bytes)
                .map(|r| r.document)
                .map_err(|e| e.to_string()),
            _ => Err("unsupported extension (expected .vox or .ice)".into()),
        };
        match result {
            Ok(doc) => {
                self.last_saved_revision = doc.revision;
                self.doc = doc;
                self.journal = Journal::default();
                self.current_path = Some(path.to_path_buf());
                self.path_text = path.display().to_string();
                self.render_tex = None;
                self.status = format!(
                    "opened {} ({} voxels)",
                    path.display(),
                    self.doc.voxel_total()
                );
            }
            Err(e) => self.status = format!("parse failed: {e}"),
        }
    }

    pub(super) fn doc_bytes_for(&self, path: &std::path::Path) -> Option<Vec<u8>> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        match ext.as_str() {
            "vox" => Some(vox_formats::write_vox(&self.doc)),
            "ice" => {
                let ice = vox_ice::IceDocument {
                    document: self.doc.clone(),
                    extra_sections: vec![],
                    warnings: vec![],
                };
                Some(vox_ice::write_ice(&ice))
            }
            _ => None,
        }
    }

    pub(super) fn save_to_path(&mut self, path: &std::path::Path) {
        let Some(bytes) = self.doc_bytes_for(path) else {
            self.status = "save failed: extension must be .vox or .ice".into();
            return;
        };
        match std::fs::write(path, &bytes) {
            Ok(()) => {
                // A successful save supersedes any autosave.
                let mut stale = vec![PathBuf::from("autosave.vox")];
                if let Some(parent) = path.parent() {
                    stale.push(parent.join("autosave.vox"));
                }
                clear_autosaves(&stale);
                self.current_path = Some(path.to_path_buf());
                self.path_text = path.display().to_string();
                self.last_saved_revision = self.doc.revision;
                self.status = format!("saved {} ({} bytes)", path.display(), bytes.len());
            }
            Err(e) => self.status = format!("save failed: {e}"),
        }
    }

    /// Native open dialog (Ctrl+O / Open button) via rfd (verified
    /// via Context7; XDG Portal backend by default on Linux).
    pub(super) fn open_dialog(&mut self) {
        let dir = self
            .current_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let picked = rfd::FileDialog::new()
            .add_filter("Voxel project", &["vox", "ice"])
            .set_directory(&dir)
            .pick_file();
        if let Some(p) = picked {
            self.load_from(&p);
        }
    }

    /// Native save-as dialog (Ctrl+Shift+S). Extension-less picks
    /// default to `.vox` (the reference project extension).
    pub(super) fn save_as_dialog(&mut self) {
        let stem = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "model.vox".into());
        let dir = self
            .current_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let picked = rfd::FileDialog::new()
            .add_filter("Voxel project", &["vox", "ice"])
            .set_directory(&dir)
            .set_file_name(&stem)
            .save_file();
        if let Some(mut p) = picked {
            if p.extension().is_none() {
                p.set_extension("vox");
            }
            self.save_to_path(&p);
        }
    }

    /// Startup recovery probe list (P-05): cwd first, then the
    /// workspace and export dirs.
    pub(super) fn autosave_candidates(workspace_dir: &str, export_dir: &str) -> Vec<PathBuf> {
        vec![
            PathBuf::from("autosave.vox"),
            PathBuf::from(workspace_dir).join("autosave.vox"),
            PathBuf::from(export_dir).join("autosave.vox"),
        ]
    }

    /// Autosave target: beside the open project, else the cwd.
    /// Recovery at startup probes this location plus the
    /// workspace/export dirs, so paths can never diverge again.
    pub(super) fn autosave_path(&self) -> PathBuf {
        self.current_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.join("autosave.vox")))
            .unwrap_or_else(|| PathBuf::from("autosave.vox"))
    }

    /// Ctrl+P `new`: fresh document, autosave discarded.
    pub(super) fn new_project(&mut self) {
        let _ = std::fs::remove_file("autosave.vox");
        let _ = std::fs::remove_file(self.autosave_path());
        *self = Self::default();
        self.status = "new document".into();
    }

    /// Ctrl+Shift+P `dup`: write `{stem}-copy.{ext}` beside the
    /// current file and open the copy.
    pub(super) fn duplicate_project(&mut self) {
        let src = self
            .current_path
            .clone()
            .unwrap_or_else(|| PathBuf::from(&self.path_text));
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into());
        let ext = src
            .extension()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "vox".into());
        let copy = src.with_file_name(format!("{stem}-copy.{ext}"));
        match self.doc_bytes_for(&copy) {
            Some(bytes) => match std::fs::write(&copy, &bytes) {
                Ok(()) => {
                    self.status = format!("duplicated -> {}", copy.display());
                    self.load_from(&copy);
                }
                Err(e) => self.status = format!("duplicate failed: {e}"),
            },
            None => self.status = "duplicate: set a .vox/.ice path first".into(),
        }
    }

    /// `snap scene` (key 6): raycast PNG of the whole scene
    /// (composite of every visible leaf at its world frame),
    /// falling back to the first model without a scene graph.
    pub(super) fn snap_scene_png(&mut self) {
        let m = composite_scene_model(&self.doc).or_else(|| self.doc.models.first().cloned());
        if let Some(m) = m {
            let size = self.render_size.min(self.prefs.render_buffer.max(64));
            let f = self.render_current_frame(&m, size, 0);
            self.save_frame_png(
                &f,
                std::path::Path::new(&self.prefs.export_dir)
                    .join("snap.png")
                    .as_path(),
                "snap",
            );
        } else {
            self.status = "snap: no model".into();
        }
    }

    /// `snap` (Ctrl+6): screenshot of the whole window (egui).
    pub(super) fn snap_window(&mut self, ctx: &egui::Context) {
        let slot = self.snap_pending.clone();
        ctx.request_screenshot(move |img: std::sync::Arc<egui::ColorImage>| {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((*img).clone());
            }
        });
        self.status = "snap window: capturing…".into();
    }

    /// Arm the screen pipette: capture the window, sample the
    /// next click's pixel into the picker (reference
    /// "Pick Screen Color [ALT]" / "Pick Color from Screen [Drag]").
    pub(super) fn arm_screen_pick(&mut self, ctx: &egui::Context) {
        let slot = self.screen_shot.clone();
        ctx.request_screenshot(move |img: std::sync::Arc<egui::ColorImage>| {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((*img).clone());
            }
        });
        self.screen_pick_armed = true;
        self.status = "pick screen: click a color…".into();
    }

    /// Complete an armed screen pick on the next primary click.
    pub(super) fn drain_screen_pick(&mut self, ctx: &egui::Context) {
        if !self.screen_pick_armed {
            return;
        }
        let img = self
            .screen_shot
            .lock()
            .ok()
            .and_then(|g| g.as_ref().cloned());
        let Some(img) = img else { return };
        let (clicked, pos) = ctx.input(|i| {
            let clicked = i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    }
                )
            });
            (clicked, i.pointer.interact_pos())
        });
        if !clicked {
            return;
        }
        let Some(pos) = pos else { return };
        self.screen_pick_armed = false;
        if let Ok(mut g) = self.screen_shot.lock() {
            *g = None;
        }
        match sample_screen_pixel(&img, pos, ctx.pixels_per_point()) {
            Some(c) => {
                self.picker_color = c;
                self.commit_picker();
                self.status = format!("screen pick: #{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
            }
            None => self.status = "screen pick: no pixel at cursor".into(),
        }
    }

    /// Drain a completed window screenshot into `export/window.png`.
    pub(super) fn drain_window_snap(&mut self) {
        let img = self.snap_pending.lock().ok().and_then(|mut g| g.take());
        let Some(img) = img else { return };
        let [w, h] = img.size;
        let mut rgba = Vec::with_capacity(w * h * 4);
        for p in &img.pixels {
            rgba.extend_from_slice(&p.to_srgba_unmultiplied());
        }
        if let Some(raw) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
            let dir = std::path::PathBuf::from(&self.prefs.export_dir);
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("window.png");
            match raw.save(&path) {
                Ok(()) => self.status = format!("snap window: wrote {}", path.display()),
                Err(e) => self.status = format!("snap window failed: {e}"),
            }
        }
    }
}

/// Sample a window-screenshot pixel at logical pointer `pos`
/// (scaled by `ppp`, clamped to the image). Pure helper for tests.
pub(super) fn sample_screen_pixel(
    img: &egui::ColorImage,
    pos: egui::Pos2,
    ppp: f32,
) -> Option<egui::Color32> {
    let [w, h] = img.size;
    if w == 0 || h == 0 {
        return None;
    }
    let x = ((pos.x * ppp) as i32).clamp(0, w as i32 - 1) as usize;
    let y = ((pos.y * ppp) as i32).clamp(0, h as i32 - 1) as usize;
    img.pixels.get(y * w + x).copied()
}

/// Newest existing autosave candidate by injected mtime (P-05
/// startup recovery). Pure helper so tests can fake timestamps;
/// production passes real filesystem mtimes. Ties keep the first
/// candidate in list order (cwd wins).
pub(super) fn newest_autosave(
    candidates: &[PathBuf],
    mtime: impl Fn(&PathBuf) -> std::time::SystemTime,
) -> Option<&PathBuf> {
    candidates
        .iter()
        .filter(|p| p.exists())
        .fold(None, |best, p| match best {
            None => Some(p),
            Some(b) if mtime(p) > mtime(b) => Some(p),
            other => other,
        })
}

/// Write an autosave beside the project and mirror it to
/// `./autosave.vox` so startup recovery finds it regardless of
/// the project folder (P-05). Returns true when the primary
/// target was written.
pub(super) fn write_autosave(bytes: &[u8], target: &std::path::Path) -> bool {
    if std::fs::write(target, bytes).is_err() {
        return false;
    }
    let cwd_copy = PathBuf::from("autosave.vox");
    if target != cwd_copy {
        let _ = std::fs::write(&cwd_copy, bytes);
    }
    true
}

/// Delete every existing autosave at the given paths (successful
/// save / new project supersede recovery copies).
pub(super) fn clear_autosaves(paths: &[PathBuf]) {
    for p in paths {
        let _ = std::fs::remove_file(p);
    }
}

/// Composite every visible scene leaf into one model at world
/// positions (frame-0, ancestor-composed via `world_frame_of`),
/// shifted so the union bounding box starts at the origin and
/// clipped to the 256-per-axis canvas. Later leaves win overlaps
/// in graph order. Returns None without a scene or visible voxels.
pub(super) fn composite_scene_model(doc: &vox_core::Document) -> Option<Model> {
    let graph = vox_core::scene::parse_scene(&doc.raw_chunks).ok()?;
    if graph.nodes.is_empty() {
        return None;
    }
    let hidden = vox_core::world::hidden_shape_ids(&graph);
    // shape id -> parent transform id
    let mut placed: Vec<([i32; 3], u8)> = Vec::new();
    for n in &graph.nodes {
        let vox_core::scene::Node::Shape { id, models, .. } = n else {
            continue;
        };
        if hidden.contains(id) {
            continue;
        }
        let Some(&(mid, _)) = models.first() else {
            continue;
        };
        let Some(model) = doc.models.get(mid as usize) else {
            continue;
        };
        let parent_tid = graph.nodes.iter().find_map(|m| match m {
            vox_core::scene::Node::Transform {
                id: tid, child_id, ..
            } if child_id == id => Some(*tid),
            _ => None,
        });
        let (rot, trans) = parent_tid
            .map(|tid| super::world_ops::world_frame_of(&graph, tid))
            .unwrap_or(([[1, 0, 0], [0, 1, 0], [0, 0, 1]], [0; 3]));
        for v in model.voxels() {
            let p = [v.x as i32, v.y as i32, v.z as i32];
            let w = [
                rot[0][0] * p[0] + rot[0][1] * p[1] + rot[0][2] * p[2] + trans[0],
                rot[1][0] * p[0] + rot[1][1] * p[1] + rot[1][2] * p[2] + trans[1],
                rot[2][0] * p[0] + rot[2][1] * p[1] + rot[2][2] * p[2] + trans[2],
            ];
            placed.push((w, v.index));
        }
    }
    if placed.is_empty() {
        return None;
    }
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    for (p, _) in &placed {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let size = [
        (hi[0] - lo[0] + 1) as u32,
        (hi[1] - lo[1] + 1) as u32,
        (hi[2] - lo[2] + 1) as u32,
    ];
    if size.iter().any(|&d| d == 0 || d > 256) {
        return None;
    }
    let mut out = Model::new(size).ok()?;
    for (p, idx) in &placed {
        let c = [
            (p[0] - lo[0]) as u32,
            (p[1] - lo[1]) as u32,
            (p[2] - lo[2]) as u32,
        ];
        let _ = out.set(c[0], c[1], c[2], *idx);
    }
    Some(out)
}
