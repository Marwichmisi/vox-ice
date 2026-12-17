//! CLI `cmd_*` implementations: export group (extracted from
//! main.rs; behaviour unchanged).

use std::path::PathBuf;

use anyhow::{bail, Context, Result};

use super::{ext, load, write_doc};

/// Shared OBJ/PLY mesh-export options (bundled for signature size).
pub(super) struct MeshExportArgs {
    pub(super) scale: Option<f32>,
    pub(super) cw: bool,
    pub(super) local: bool,
    pub(super) axis: Option<String>,
    pub(super) selection: Option<String>,
    pub(super) no_merge_faces: bool,
    pub(super) z_up: bool,
}

impl MeshExportArgs {
    fn options(&self) -> Result<vox_formats::mesh::MeshOptions> {
        let axis = match &self.axis {
            Some(s) => Some(
                vox_formats::mesh::AxisMap::parse(s)
                    .ok_or_else(|| anyhow::anyhow!("invalid axis '{s}' (expected e.g. XZ-Y)"))?,
            ),
            None => None,
        };
        Ok(vox_formats::mesh::MeshOptions {
            scale: self.scale.unwrap_or(0.1),
            y_up: !self.z_up,
            axis,
            cw: self.cw,
            local_space: self.local,
            merge_faces: !self.no_merge_faces,
        })
    }

    /// Restrict the document to the `--selection` model indices.
    fn select<'a>(
        &self,
        doc: &'a vox_core::Document,
    ) -> Result<std::borrow::Cow<'a, vox_core::Document>> {
        let Some(sel) = &self.selection else {
            return Ok(std::borrow::Cow::Borrowed(doc));
        };
        let mut models = Vec::new();
        for part in sel.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let idx: usize = part
                .parse()
                .with_context(|| format!("invalid --selection index '{part}'"))?;
            let model = doc
                .models
                .get(idx)
                .ok_or_else(|| anyhow::anyhow!("--selection index {idx} out of range"))?;
            models.push(model.clone());
        }
        if models.is_empty() {
            bail!("--selection named no models");
        }
        Ok(std::borrow::Cow::Owned(vox_core::Document {
            models,
            palette: doc.palette.clone(),
            materials: doc.materials.clone(),
            ..Default::default()
        }))
    }
}

/// Marching-cubes export options subset.
pub(super) struct McExportArgs {
    pub(super) scale: Option<f32>,
    pub(super) cw: bool,
    pub(super) axis: Option<String>,
}

pub(super) fn cmd_inspect(path: PathBuf) -> Result<()> {
    let (ice, warnings) = load(&path)?;
    let doc = &ice.document;
    println!("file: {}", path.display());
    println!("models: {}", doc.models.len());
    for (i, m) in doc.models.iter().enumerate() {
        let s = m.size();
        println!(
            "  model {i}: {}x{}x{} ({} voxels)",
            s[0],
            s[1],
            s[2],
            m.voxel_count()
        );
    }
    println!("total voxels: {}", doc.voxel_total());
    println!("raw chunks preserved: {}", doc.raw_chunks.len());
    match vox_core::scene::parse_scene(&doc.raw_chunks) {
        Ok(g) => {
            println!(
                "scene: {} nodes, {} layers, root {:?}",
                g.nodes.len(),
                g.layers.len(),
                g.root_id()
            );
            for n in &g.nodes {
                match n {
                    vox_core::scene::Node::Shape { id, models, .. } => {
                        println!("  shape {id}: {} model(s)", models.len());
                    }
                    vox_core::scene::Node::Transform { id, frames, .. } => {
                        println!("  transform {id}: {} frame(s)", frames.len());
                    }
                    vox_core::scene::Node::Group { id, children, .. } => {
                        println!("  group {id}: {} children", children.len());
                    }
                }
            }
        }
        Err(e) => println!("scene parse failed: {e}"),
    }
    println!("revision: {}", doc.revision);
    for w in &warnings {
        println!("warning: {w}");
    }
    Ok(())
}

pub(super) fn cmd_convert(input: PathBuf, output: PathBuf) -> Result<()> {
    let (ice, warnings) = load(&input)?;
    for w in &warnings {
        eprintln!("warning: {w}");
    }
    let out_bytes = match ext(&output).as_str() {
        "ice" => vox_ice::write_ice(&ice),
        "vox" => vox_formats::write_vox(&ice.document),
        other => bail!("unsupported output extension .{other} (expected .vox or .ice)"),
    };
    std::fs::write(&output, &out_bytes).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        out_bytes.len()
    );
    Ok(())
}

pub(super) fn cmd_export_obj(input: PathBuf, prefix: PathBuf, args: MeshExportArgs) -> Result<()> {
    let (ice, _) = load(&input)?;
    let doc = args.select(&ice.document)?;
    let name = prefix
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into());
    let (obj, mtl) = vox_formats::mesh::export_obj(&doc, &name, &args.options()?);
    let png = vox_formats::palette_png::palette_to_png(&ice.document.palette)
        .context("encoding palette PNG")?;
    std::fs::write(prefix.with_extension("obj"), obj).context("writing .obj")?;
    std::fs::write(prefix.with_extension("mtl"), mtl).context("writing .mtl")?;
    std::fs::write(prefix.with_extension("png"), png).context("writing palette .png")?;
    println!("exported {}.obj/.mtl/.png", prefix.display());
    Ok(())
}

pub(super) fn cmd_export_ply(input: PathBuf, output: PathBuf, args: MeshExportArgs) -> Result<()> {
    let (ice, _) = load(&input)?;
    let doc = args.select(&ice.document)?;
    let ply = vox_formats::mesh::export_ply(&doc, &args.options()?);
    std::fs::write(&output, ply).with_context(|| format!("writing {}", output.display()))?;
    println!("{} -> {} ", input.display(), output.display());
    Ok(())
}

pub(super) fn cmd_export_palette(input: PathBuf, output: PathBuf) -> Result<()> {
    let (ice, _) = load(&input)?;
    let bytes: Vec<u8> = match ext(&output).as_str() {
        "png" => vox_formats::palette_png::palette_to_png(&ice.document.palette)
            .context("encoding palette PNG")?,
        "act" => vox_formats::act::palette_to_act(&ice.document.palette).to_vec(),
        other => bail!("unsupported palette extension .{other} (expected .png or .act)"),
    };
    std::fs::write(&output, &bytes).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        bytes.len()
    );
    Ok(())
}

pub(super) fn cmd_import_palette(
    input: PathBuf,
    palette_png: PathBuf,
    output: PathBuf,
) -> Result<()> {
    let (mut ice, _) = load(&input)?;
    let png_bytes = std::fs::read(&palette_png)
        .with_context(|| format!("reading {}", palette_png.display()))?;
    ice.document.palette = match ext(&palette_png).as_str() {
        "act" => vox_formats::act::parse_act(&png_bytes).context("parsing ACT palette")?,
        _ => vox_formats::palette_png::parse_palette_png(&png_bytes)
            .context("parsing palette PNG")?,
    };
    let out_bytes = match ext(&output).as_str() {
        "ice" => vox_ice::write_ice(&ice),
        "vox" => vox_formats::write_vox(&ice.document),
        other => bail!("unsupported output extension .{other} (expected .vox or .ice)"),
    };
    std::fs::write(&output, &out_bytes).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "palette replaced -> {} ({} bytes)",
        output.display(),
        out_bytes.len()
    );
    Ok(())
}

pub(super) fn cmd_export_points(input: PathBuf, output: PathBuf) -> Result<()> {
    let (ice, _) = load(&input)?;
    let ply = vox_formats::volumes::export_points_ply(
        &ice.document,
        &vox_formats::mesh::MeshOptions::default(),
        [0.0; 3],
    );
    std::fs::write(&output, ply).with_context(|| format!("writing {}", output.display()))?;
    println!("{} -> {}", input.display(), output.display());
    Ok(())
}

pub(super) fn cmd_export_cubes(input: PathBuf, prefix: PathBuf) -> Result<()> {
    let (ice, _) = load(&input)?;
    let name = prefix
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into());
    let (obj, mtl) = vox_formats::volumes::export_cubes_obj(
        &ice.document,
        &name,
        0.1,
        &vox_formats::mesh::MeshOptions::default(),
    );
    let png = vox_formats::palette_png::palette_to_png(&ice.document.palette)
        .context("encoding palette PNG")?;
    std::fs::write(prefix.with_extension("obj"), obj).context("writing .obj")?;
    std::fs::write(prefix.with_extension("mtl"), mtl).context("writing .mtl")?;
    std::fs::write(prefix.with_extension("png"), png).context("writing palette .png")?;
    println!("exported {}.obj/.mtl/.png", prefix.display());
    Ok(())
}

pub(super) fn cmd_export_slice(input: PathBuf, output: PathBuf) -> Result<()> {
    let (ice, _) = load(&input)?;
    let png = vox_formats::volumes::export_slice_png(&ice.document).context("slice export")?;
    std::fs::write(&output, &png).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        png.len()
    );
    Ok(())
}

fn load_ref_config(path: &Option<PathBuf>) -> Result<Option<vox_formats::configtxt::RefConfig>> {
    match path {
        Some(p) => {
            let text = std::fs::read_to_string(p)
                .with_context(|| format!("reading config {}", p.display()))?;
            Ok(Some(vox_formats::configtxt::parse_ref_config(&text)))
        }
        None => Ok(None),
    }
}

pub(super) fn cmd_export_sprite2d(
    input: PathBuf,
    output: PathBuf,
    config: Option<PathBuf>,
) -> Result<()> {
    let (ice, _) = load(&input)?;
    let params = load_ref_config(&config)?
        .map(|c| c.sprite2d_params())
        .unwrap_or_default();
    let png = vox_formats::volumes::export_sprite_2d_png(
        &ice.document,
        params.size_px,
        params.shadow,
        params.outline,
    )
    .context("2d sprite export")?;
    std::fs::write(&output, &png).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        png.len()
    );
    Ok(())
}

pub(super) fn cmd_export_iso(
    input: PathBuf,
    output: PathBuf,
    config: Option<PathBuf>,
) -> Result<()> {
    let (ice, _) = load(&input)?;
    let png = match load_ref_config(&config)? {
        Some(cfg) => vox_formats::volumes::export_iso_png_ex(&ice.document, &cfg.iso_params())
            .context("iso export")?,
        None => {
            vox_formats::volumes::export_iso_png(&ice.document, 2, 4, 4).context("iso export")?
        }
    };
    std::fs::write(&output, &png).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        png.len()
    );
    Ok(())
}

pub(super) fn cmd_export_component(input: PathBuf, kind: String, output: PathBuf) -> Result<()> {
    let (ice, _) = load(&input)?;
    let text = vox_formats::textcomp::export_component(&ice.document, &kind)
        .context("exporting component")?;
    std::fs::write(&output, text).with_context(|| format!("writing {}", output.display()))?;
    println!("{} [{}] -> {}", input.display(), kind, output.display());
    Ok(())
}

pub(super) fn cmd_import_component(
    input: PathBuf,
    kind: String,
    component: PathBuf,
    output: PathBuf,
) -> Result<()> {
    let (mut ice, _) = load(&input)?;
    let text = std::fs::read_to_string(&component)
        .with_context(|| format!("reading {}", component.display()))?;
    vox_formats::textcomp::import_component(&mut ice.document, &kind, &text)
        .context("importing component")?;
    write_doc(&ice.document, &output)?;
    println!("{} [{}] -> {}", component.display(), kind, output.display());
    Ok(())
}

pub(super) fn cmd_export_xraw(input: PathBuf, output: PathBuf) -> Result<()> {
    let (ice, _) = load(&input)?;
    let model = ice
        .document
        .models
        .first()
        .ok_or_else(|| anyhow::anyhow!("no models"))?;
    let bytes = vox_formats::xraw::write_xraw(model, &ice.document.palette);
    std::fs::write(&output, &bytes).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes, first model)",
        input.display(),
        output.display(),
        bytes.len()
    );
    Ok(())
}

pub(super) fn cmd_export_qb(input: PathBuf, output: PathBuf) -> Result<()> {
    let (ice, _) = load(&input)?;
    let bytes = vox_formats::qb::write_qb(&ice.document);
    std::fs::write(&output, &bytes).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        bytes.len()
    );
    Ok(())
}

pub(super) fn cmd_export_slab(input: PathBuf, output: PathBuf) -> Result<()> {
    let (ice, _) = load(&input)?;
    let model = ice
        .document
        .models
        .first()
        .ok_or_else(|| anyhow::anyhow!("no models"))?;
    let bytes = vox_formats::slab::write_slab(model, &ice.document.palette);
    std::fs::write(&output, &bytes).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes, first model)",
        input.display(),
        output.display(),
        bytes.len()
    );
    Ok(())
}

pub(super) fn cmd_export_mc(input: PathBuf, output: PathBuf, args: McExportArgs) -> Result<()> {
    let (ice, _) = load(&input)?;
    let model = ice
        .document
        .models
        .first()
        .ok_or_else(|| anyhow::anyhow!("no models"))?;
    let axis = match &args.axis {
        Some(s) => Some(
            vox_formats::mesh::AxisMap::parse(s)
                .ok_or_else(|| anyhow::anyhow!("invalid axis '{s}' (expected e.g. XYZ)"))?,
        ),
        None => None,
    };
    let opts = vox_formats::mesh::MeshOptions {
        scale: args.scale.unwrap_or(0.1),
        y_up: false,
        axis,
        cw: args.cw,
        ..Default::default()
    };
    let ply = vox_formats::mc::export_mc_ply(model, &ice.document.palette, &opts);
    std::fs::write(&output, &ply).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        ply.len()
    );
    Ok(())
}
