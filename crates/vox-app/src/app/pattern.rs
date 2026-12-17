//! Pattern creation/loading/palette matching (extracted from
//! edit.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    pub(super) fn create_pattern_from_selection(&mut self) {
        if self.selection.is_empty() {
            self.status = "pattern: selection is empty".into();
            return;
        }
        let midx = self.selection_model;
        let Some(src) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let mut lo = [u8::MAX; 3];
        let mut hi = [0u8; 3];
        for &(x, y, z) in &self.selection {
            lo[0] = lo[0].min(x);
            lo[1] = lo[1].min(y);
            lo[2] = lo[2].min(z);
            hi[0] = hi[0].max(x);
            hi[1] = hi[1].max(y);
            hi[2] = hi[2].max(z);
        }
        let size = [
            (hi[0] - lo[0] + 1) as u32,
            (hi[1] - lo[1] + 1) as u32,
            (hi[2] - lo[2] + 1) as u32,
        ];
        let edits: Vec<VoxelEdit> = self
            .selection
            .iter()
            .filter_map(|&(x, y, z)| {
                src.get(x as u32, y as u32, z as u32)
                    .ok()
                    .filter(|&i| i != 0)
                    .map(|index| VoxelEdit {
                        x: x - lo[0],
                        y: y - lo[1],
                        z: z - lo[2],
                        index,
                    })
            })
            .collect();
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::AddModel { size },
        );
        let new_id = self.doc.models.len() - 1;
        let _ = vox_core::apply(
            &mut self.doc,
            &mut self.journal,
            &Command::ReplaceModel {
                model: new_id,
                size,
                voxels: edits,
            },
        );
        self.pattern_model = new_id;
        self.status = format!("pattern created from selection (model {new_id})");
    }

    /// Local size of the model bound to transform `tid` (for align ops).
    pub(super) fn load_pattern_file(&mut self) {
        let path = std::path::PathBuf::from(&self.pattern_path);
        self.load_pattern_file_from(&path);
    }

    pub(super) fn load_pattern_file_from(&mut self, path: &std::path::Path) {
        let path = path.to_path_buf();
        let Ok(bytes) = std::fs::read(&path) else {
            self.status = format!("pattern: cannot read {}", path.display());
            return;
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let loaded: Result<(Model, Option<vox_core::Palette>), String> = match ext.as_str() {
            "vox" => vox_formats::parse_vox(&bytes)
                .map(|r| {
                    let pal = r.document.palette.clone();
                    (
                        r.document
                            .models
                            .into_iter()
                            .next()
                            .unwrap_or_else(|| Model::new([1, 1, 1]).unwrap()),
                        Some(pal),
                    )
                })
                .map_err(|e| e.to_string()),
            "obj" => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                vox_formats::obj_import::import_obj_voxelize(
                    &text,
                    &vox_formats::mesh::MeshOptions::default(),
                    &self.doc.palette,
                )
                // OBJ indices already address the document palette
                // (voxelized against it), so snapshot it as the
                // pattern source palette: match then remaps to the
                // nearest *current* doc colour instead of refusing.
                .map(|m| (m, Some(self.doc.palette.clone())))
                .map_err(|e| e.to_string())
            }
            "png" | "jpg" | "jpeg" => {
                let mut pal = self.doc.palette.clone();
                let fmt = if ext == "png" {
                    image::ImageFormat::Png
                } else {
                    image::ImageFormat::Jpeg
                };
                vox_formats::sprite::parse_sprite(&bytes, fmt, &mut pal)
                    .map(|m| (m, Some(pal)))
                    .map_err(|e| e.to_string())
            }
            "ice" => vox_ice::read_ice(&bytes)
                .map(|r| {
                    let pal = r.document.palette.clone();
                    (
                        r.document
                            .models
                            .into_iter()
                            .next()
                            .unwrap_or_else(|| Model::new([1, 1, 1]).unwrap()),
                        Some(pal),
                    )
                })
                .map_err(|e| e.to_string()),
            "qb" => vox_formats::qb::parse_qb(&bytes)
                .map(|img| (img.model, Some(img.palette)))
                .map_err(|e| e.to_string()),
            "xraw" => vox_formats::xraw::parse_xraw(&bytes)
                .map(|img| (img.model, Some(img.palette)))
                .map_err(|e| e.to_string()),
            "slab" => vox_formats::slab::parse_slab(&bytes)
                .map(|img| (img.model, Some(img.palette)))
                .map_err(|e| e.to_string()),
            _ => Err(format!("unsupported pattern extension .{ext}")),
        };
        match loaded {
            Ok((model, pal)) => {
                let size = model.size();
                let voxels: Vec<VoxelEdit> = model
                    .voxels()
                    .map(|v| VoxelEdit {
                        x: v.x,
                        y: v.y,
                        z: v.z,
                        index: v.index,
                    })
                    .collect();
                let _ = vox_core::apply(
                    &mut self.doc,
                    &mut self.journal,
                    &Command::AddModel { size },
                );
                let new_id = self.doc.models.len() - 1;
                let _ = vox_core::apply(
                    &mut self.doc,
                    &mut self.journal,
                    &Command::ReplaceModel {
                        model: new_id,
                        size,
                        voxels,
                    },
                );
                if let Some(p) = pal {
                    if ext == "png" || ext == "jpg" || ext == "jpeg" {
                        // Sprite import appended colors into the cloned
                        // palette: adopt it so indices stay valid.
                        let entries: Vec<[u8; 4]> =
                            p.entries().iter().map(|c| [c.r, c.g, c.b, c.a]).collect();
                        self.apply_palette_entries(entries, "sprite palette");
                    } else {
                        self.pattern_palette = Some(p);
                    }
                }
                self.pattern_model = new_id;
                self.status = format!("pattern loaded from {} (model {new_id})", path.display());
            }
            Err(e) => self.status = format!("pattern load failed: {e}"),
        }
    }

    /// Remap pattern model indices to nearest colors in the doc palette.
    pub(super) fn match_pattern_palette(&mut self) {
        let Some(src_pal) = self.pattern_palette.clone() else {
            self.status = "match: no source palette stored (load a .vox pattern first)".into();
            return;
        };
        let midx = self.pattern_model;
        let Some(m) = self.doc.models.get(midx).cloned() else {
            return;
        };
        let mut edits = Vec::new();
        for v in m.voxels() {
            let sc = src_pal.get(v.index);
            let mut best = 1u8;
            let mut best_d = u32::MAX;
            for i in 1..=255u16 {
                let c = self.doc.palette.get(i as u8);
                if c.a == 0 {
                    continue;
                }
                let d = (c.r as i32 - sc.r as i32).pow(2)
                    + (c.g as i32 - sc.g as i32).pow(2)
                    + (c.b as i32 - sc.b as i32).pow(2);
                if (d as u32) < best_d {
                    best_d = d as u32;
                    best = i as u8;
                }
            }
            if best != v.index {
                edits.push(VoxelEdit {
                    x: v.x,
                    y: v.y,
                    z: v.z,
                    index: best,
                });
            }
        }
        self.apply_edit(midx, edits);
        self.status = "pattern palette matched".into();
    }
}
