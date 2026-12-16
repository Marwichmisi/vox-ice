//! CLI `cmd_*` implementations: render group (extracted from
//! main.rs; behaviour unchanged).

use std::path::PathBuf;

use anyhow::{Context, Result};

use super::load;

/// `render-pt` options bundled to keep the handler signature small.
pub(super) struct RenderPtArgs {
    pub(super) input: PathBuf,
    pub(super) output: PathBuf,
    pub(super) size: u32,
    pub(super) spp: u32,
    pub(super) ibl: Option<PathBuf>,
    pub(super) dof: f32,
    pub(super) fog: f32,
    pub(super) bloom: f32,
    pub(super) denoise: bool,
    pub(super) blades: u32,
    pub(super) pixelated: bool,
    pub(super) transparent: bool,
    pub(super) proj: String,
}

pub(super) fn cmd_render_pt(args: RenderPtArgs) -> Result<()> {
    let RenderPtArgs {
        input,
        output,
        size,
        spp,
        ibl,
        dof,
        fog,
        bloom,
        denoise,
        blades,
        pixelated,
        transparent,
        proj,
    } = args;
    let (ice, _) = load(&input)?;
    let model = ice
        .document
        .models
        .first()
        .ok_or_else(|| anyhow::anyhow!("document has no models"))?;
    let cam = vox_render::raycast::frame_camera(model, 45.0, 35.0, 50.0);
    let ibl_map = match &ibl {
        Some(p) => {
            let bytes = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
            let img = vox_formats::hdr::parse_hdr(&bytes).context("parsing HDR IBL")?;
            Some(vox_render::IblMap {
                width: img.width,
                height: img.height,
                pixels: img.pixels,
            })
        }
        None => None,
    };
    let opts = vox_render::PtOpts {
        spp,
        ibl: ibl_map,
        dof_radius: dof,
        fog_density: fog,
        bloom_threshold: bloom,
        denoise,
        blades,
        pixelated,
        transparent_bg: transparent,
        projection: match proj.as_str() {
            "stereographic" => vox_render::ProjMode::Stereographic,
            "panorama" => vox_render::ProjMode::Panorama,
            _ => vox_render::ProjMode::Perspective,
        },
        ..Default::default()
    };
    let frame = vox_render::render_path(
        model,
        &ice.document.palette,
        &ice.document.materials,
        &cam,
        size,
        size,
        &opts,
    );
    let img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba)
        .ok_or_else(|| anyhow::anyhow!("frame buffer size mismatch"))?;
    img.save(&output)
        .with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({}x{}, {} spp)",
        input.display(),
        output.display(),
        frame.width,
        frame.height,
        spp
    );
    Ok(())
}

pub(super) fn cmd_render_preview(input: PathBuf, output: PathBuf, size: u32) -> Result<()> {
    let (ice, _) = load(&input)?;
    let model = ice
        .document
        .models
        .first()
        .ok_or_else(|| anyhow::anyhow!("document has no models"))?;
    let cam = vox_render::raycast::frame_camera(model, 45.0, 35.0, 50.0);
    let frame = vox_render::render_model(
        model,
        &ice.document.palette,
        &cam,
        size,
        size,
        &vox_render::raycast::RenderOpts::default(),
    );
    let img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba)
        .ok_or_else(|| anyhow::anyhow!("frame buffer size mismatch"))?;
    img.save(&output)
        .with_context(|| format!("writing {}", output.display()))?;
    println!(
        "{} -> {} ({}x{})",
        input.display(),
        output.display(),
        frame.width,
        frame.height
    );
    Ok(())
}
