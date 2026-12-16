//! CLI `cmd_*` implementations: import group (extracted from
//! main.rs; behaviour unchanged).

use std::path::PathBuf;

use anyhow::{bail, Context, Result};

use super::{ext, write_doc};

pub(super) fn cmd_import_obj(input: PathBuf, output: PathBuf) -> Result<()> {
    let text =
        std::fs::read_to_string(&input).with_context(|| format!("reading {}", input.display()))?;
    let mut palette = vox_core::Palette::default();
    let sidecar = input.with_extension("png");
    if let Ok(png) = std::fs::read(&sidecar) {
        if let Ok(p) = vox_formats::palette_png::parse_palette_png(&png) {
            palette = p;
            eprintln!("warning: using palette sidecar {}", sidecar.display());
        }
    }
    let model = vox_formats::obj_import::import_obj_voxelize(
        &text,
        &vox_formats::mesh::MeshOptions::default(),
        &palette,
    )
    .context("voxelizing OBJ")?;
    let doc = vox_core::Document {
        palette,
        models: vec![model],
        ..Default::default()
    };
    write_doc(&doc, &output)?;
    println!(
        "{} -> {} ({} voxels)",
        input.display(),
        output.display(),
        doc.voxel_total()
    );
    Ok(())
}

pub(super) fn cmd_import_sprite(input: PathBuf, output: PathBuf) -> Result<()> {
    let bytes = std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
    let format = match ext(&input).as_str() {
        "png" => image::ImageFormat::Png,
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        other => bail!("unsupported sprite extension .{other} (expected .png/.jpg)"),
    };
    let mut palette = vox_core::Palette::default();
    let model = vox_formats::sprite::parse_sprite(&bytes, format, &mut palette)
        .context("importing sprite")?;
    let doc = vox_core::Document {
        palette,
        models: vec![model],
        ..Default::default()
    };
    write_doc(&doc, &output)?;
    println!(
        "{} -> {} ({} voxels)",
        input.display(),
        output.display(),
        doc.voxel_total()
    );
    Ok(())
}

pub(super) fn cmd_import_xraw(input: PathBuf, output: PathBuf) -> Result<()> {
    let bytes = std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
    let img = vox_formats::xraw::parse_xraw(&bytes).context("parsing XRAW")?;
    for w in &img.warnings {
        eprintln!("warning: {w}");
    }
    let doc = vox_core::Document {
        palette: img.palette,
        models: vec![img.model],
        ..Default::default()
    };
    write_doc(&doc, &output)?;
    println!(
        "{} -> {} ({} voxels)",
        input.display(),
        output.display(),
        doc.voxel_total()
    );
    Ok(())
}

pub(super) fn cmd_import_qb(input: PathBuf, output: PathBuf) -> Result<()> {
    let bytes = std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
    let img = vox_formats::qb::parse_qb(&bytes).context("parsing QB")?;
    let doc = vox_core::Document {
        palette: img.palette,
        models: vec![img.model],
        ..Default::default()
    };
    write_doc(&doc, &output)?;
    println!(
        "{} -> {} ({} voxels)",
        input.display(),
        output.display(),
        doc.voxel_total()
    );
    Ok(())
}

pub(super) fn cmd_import_slab(input: PathBuf, output: PathBuf) -> Result<()> {
    let bytes = std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
    let img = vox_formats::slab::parse_slab(&bytes).context("parsing Slab6")?;
    let doc = vox_core::Document {
        palette: img.palette,
        models: vec![img.model],
        ..Default::default()
    };
    write_doc(&doc, &output)?;
    println!(
        "{} -> {} ({} voxels)",
        input.display(),
        output.display(),
        doc.voxel_total()
    );
    Ok(())
}
