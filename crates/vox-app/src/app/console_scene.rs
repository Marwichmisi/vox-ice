//! Console scene/export commands (`o <fmt>` exporter, extracted
//! from console.rs; behaviour unchanged).

use super::*;

impl VoxIceApp {
    pub(super) fn console_export(&mut self, fmt: Option<&str>) {
        let Some(fmt) = fmt else {
            self.status = "o needs a format (obj|obj-sel|ply|mc|xraw|slab|qb|vox|ice)".into();
            return;
        };
        let model = self.doc.models.first().cloned();
        let Some(model) = model else {
            self.status = "o: no model".into();
            return;
        };
        let dir = std::path::Path::new(&self.prefs.export_dir);
        if let Err(e) = std::fs::create_dir_all(dir) {
            self.status = format!("o: cannot create export/: {e}");
            return;
        }
        let base = dir.join("model");
        let result: Result<String, String> = (|| match fmt {
            "obj" => {
                let (obj, mtl) = vox_formats::mesh::export_obj(
                    &self.doc,
                    "model",
                    &vox_formats::mesh::MeshOptions {
                        scale: self.prefs.mesh_scale,
                        merge_faces: self.prefs.merge_faces,
                        ..Default::default()
                    },
                );
                std::fs::write(base.with_extension("obj"), obj).map_err(|e| e.to_string())?;
                std::fs::write(base.with_extension("mtl"), mtl).map_err(|e| e.to_string())?;
                Ok("export/model.obj (+mtl)".into())
            }
            "obj-sel" => {
                // Selection-only OBJ: restrict the active model to the
                // current voxel selection, then export normally.
                if self.selection.is_empty() {
                    return Err("obj-sel: empty selection".into());
                }
                let mut subdoc = self.doc.clone();
                let midx = self.selection_model.min(subdoc.models.len() - 1);
                subdoc.models[midx] = vox_formats::mesh::selection_model(&model, &self.selection);
                subdoc.raw_chunks.clear();
                let (obj, mtl) = vox_formats::mesh::export_obj(
                    &subdoc,
                    "model",
                    &vox_formats::mesh::MeshOptions {
                        scale: self.prefs.mesh_scale,
                        merge_faces: self.prefs.merge_faces,
                        ..Default::default()
                    },
                );
                std::fs::write(base.with_extension("obj"), obj).map_err(|e| e.to_string())?;
                std::fs::write(base.with_extension("mtl"), mtl).map_err(|e| e.to_string())?;
                Ok("export/model.obj (selection)".into())
            }
            "ply" => {
                let ply = vox_formats::mesh::export_ply(
                    &self.doc,
                    &vox_formats::mesh::MeshOptions {
                        scale: self.prefs.mesh_scale,
                        merge_faces: self.prefs.merge_faces,
                        ..Default::default()
                    },
                );
                std::fs::write(base.with_extension("ply"), ply).map_err(|e| e.to_string())?;
                Ok("export/model.ply".into())
            }
            "mc" => {
                let opts = vox_formats::mesh::MeshOptions {
                    y_up: false,
                    ..Default::default()
                };
                let ply = vox_formats::mc::export_mc_ply(&model, &self.doc.palette, &opts);
                std::fs::write(base.with_extension("ply"), ply).map_err(|e| e.to_string())?;
                Ok("export/model.ply (marching cubes)".into())
            }
            "xraw" => {
                std::fs::write(
                    base.with_extension("xraw"),
                    vox_formats::xraw::write_xraw(&model, &self.doc.palette),
                )
                .map_err(|e| e.to_string())?;
                Ok("export/model.xraw".into())
            }
            "slab" => {
                std::fs::write(
                    base.with_extension("slab"),
                    vox_formats::slab::write_slab(&model, &self.doc.palette),
                )
                .map_err(|e| e.to_string())?;
                Ok("export/model.slab".into())
            }
            "qb" => {
                std::fs::write(
                    base.with_extension("qb"),
                    vox_formats::qb::write_qb(&self.doc),
                )
                .map_err(|e| e.to_string())?;
                Ok("export/model.qb".into())
            }
            "vox" => {
                std::fs::write(
                    base.with_extension("vox"),
                    vox_formats::write_vox(&self.doc),
                )
                .map_err(|e| e.to_string())?;
                Ok("export/model.vox".into())
            }
            "ice" => {
                let ice = vox_ice::IceDocument {
                    document: self.doc.clone(),
                    extra_sections: vec![],
                    warnings: vec![],
                };
                std::fs::write(base.with_extension("ice"), vox_ice::write_ice(&ice))
                    .map_err(|e| e.to_string())?;
                Ok("export/model.ice".into())
            }
            other => Err(format!("unsupported export format '{other}'")),
        })();
        self.status = match result {
            Ok(s) => format!("o: wrote {s}"),
            Err(e) => format!("o refused: {e}"),
        };
    }
    /// `pal mask|sort` console commands (moved from the model
    /// dispatch; always handled).
    pub(super) fn exec_pal_cmd(&mut self, parts: &[&str]) -> bool {
        let arg = |i: usize| parts.get(i).copied();
        match arg(1) {
            Some("mask") => {
                let mut used = [false; 256];
                for m in &self.doc.models {
                    for v in m.voxels() {
                        used[v.index as usize] = true;
                    }
                }
                let entries: Vec<[u8; 4]> = self
                    .doc
                    .palette
                    .entries()
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        if i > 0 && !used[i] {
                            [0, 0, 0, 0]
                        } else {
                            [c.r, c.g, c.b, c.a]
                        }
                    })
                    .collect();
                self.apply_palette_entries(entries, "pal mask");
            }
            Some("sort") => {
                let hue = |e: &[u8; 4]| -> f32 {
                    let (r, g, b) = (
                        e[0] as f32 / 255.0,
                        e[1] as f32 / 255.0,
                        e[2] as f32 / 255.0,
                    );
                    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
                    if mx == mn || e[3] == 0 {
                        return 999.0;
                    }
                    let d = mx - mn;
                    if mx == r {
                        (60.0 * ((g - b) / d) % 360.0 + 360.0) % 360.0
                    } else if mx == g {
                        60.0 * ((b - r) / d) + 120.0
                    } else {
                        60.0 * ((r - g) / d) + 240.0
                    }
                };
                let mut rest: Vec<[u8; 4]> = self
                    .doc
                    .palette
                    .entries()
                    .iter()
                    .skip(1)
                    .map(|c| [c.r, c.g, c.b, c.a])
                    .collect();
                rest.sort_by(|a, b| {
                    hue(a)
                        .partial_cmp(&hue(b))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let mut full = vec![[0u8; 4]];
                full.extend(rest);
                self.apply_palette_entries(full, "pal sort");
            }
            _ => self.status = "pal: expected mask|sort".into(),
        }
        true
    }
}
