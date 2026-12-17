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
    pub(super) sun_pitch: f32,
    pub(super) sun_yaw: f32,
    pub(super) sun_radius: f32,
    pub(super) no_sun: bool,
    pub(super) sky: String,
    pub(super) bounces: u32,
    pub(super) diffuse_bounces: Option<u32>,
    pub(super) specular_bounces: Option<u32>,
    pub(super) scatter_bounces: Option<u32>,
    pub(super) sparse: bool,
    pub(super) translucent: bool,
    pub(super) no_ground: bool,
    pub(super) no_ground_grid: bool,
    pub(super) expo: f32,
    pub(super) vignette: f32,
    pub(super) aces: bool,
    pub(super) gamma: f32,
    pub(super) focus: Option<f32>,
    pub(super) clamp: f32,
    pub(super) sun_color: Option<String>,
    pub(super) sky_top: Option<String>,
    pub(super) sky_bottom: Option<String>,
    pub(super) horizon: f32,
    pub(super) horizon_color: Option<String>,
    pub(super) atm_ray_d: f32,
    pub(super) atm_mie_d: f32,
    pub(super) atm_o3_d: f32,
    pub(super) atm_mie_g: f32,
    pub(super) denoise_plugin: Option<String>,
}

/// Reference photo size cap (render image task, max 12000 per side).
pub(super) const MAX_PHOTO_SIDE: u32 = 12000;

fn cap_photo(size: u32) -> u32 {
    if size > MAX_PHOTO_SIDE {
        eprintln!("note: size {size} capped to {MAX_PHOTO_SIDE} (photo limit)");
        MAX_PHOTO_SIDE
    } else {
        size.max(1)
    }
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
        sun_pitch,
        sun_yaw,
        sun_radius,
        no_sun,
        sky,
        bounces,
        diffuse_bounces,
        specular_bounces,
        scatter_bounces,
        sparse,
        translucent,
        no_ground,
        no_ground_grid,
        expo,
        vignette,
        aces,
        gamma,
        focus,
        clamp,
        sun_color,
        sky_top,
        sky_bottom,
        horizon,
        horizon_color,
        atm_ray_d,
        atm_mie_d,
        atm_o3_d,
        atm_mie_g,
        denoise_plugin,
    } = args;
    let size = cap_photo(size);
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
    let (el, az) = (sun_pitch.to_radians(), sun_yaw.to_radians());
    let sun_dir = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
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
        sun_dir,
        sun_radius_deg: sun_radius,
        sun_enabled: !no_sun,
        sky_mode: match sky.as_str() {
            "uniform" => vox_render::SkyMode::Uniform,
            "atmosphere" => vox_render::SkyMode::Atmosphere,
            _ => vox_render::SkyMode::Gradient,
        },
        atm_ray_d,
        atm_mie_d,
        atm_o3_d,
        atm_mie_g,
        bounces,
        diffuse_bounces: diffuse_bounces.unwrap_or(u32::MAX),
        specular_bounces: specular_bounces.unwrap_or(u32::MAX),
        scatter_bounces: scatter_bounces.unwrap_or(u32::MAX),
        sparse_volume: sparse,
        translucent_shadow: translucent,
        ground: !no_ground,
        ground_grid: !no_ground_grid,
        expo,
        vignette,
        aces,
        gamma,
        clamp,
        focus_distance: focus,
        sun_color: parse_rgb(&sun_color, [1.2, 1.05, 0.85])?,
        sky_top: parse_rgb(&sky_top, [0.35, 0.55, 0.85])?,
        sky_bottom: parse_rgb(&sky_bottom, [0.75, 0.78, 0.80])?,
        horizon,
        horizon_color: parse_rgb(&horizon_color, [0.85, 0.82, 0.75])?,
        ..Default::default()
    };
    let frame = if let Some(plugin) = &denoise_plugin {
        // OIDN path: HDR accumulation, plugin denoise, then film.
        let mut hdr = vox_render::render_path_hdr(
            model,
            &ice.document.palette,
            &ice.document.materials,
            &cam,
            size,
            size,
            &opts,
        );
        let resolved = if std::path::Path::new(plugin).is_file() {
            Some(std::path::PathBuf::from(plugin))
        } else {
            vox_render::denoise_plugin::resolve_plugin(
                &vox_render::denoise_plugin::plugin_dir(),
                plugin,
            )
        };
        match resolved {
            Some(path) if vox_render::denoise_plugin::denoise_oidn(&mut hdr, size, size, &path) => {
                println!("oidn: denoised via {}", path.display());
            }
            _ => {
                eprintln!("oidn: plugin '{plugin}' unavailable or failed; using HDR as-is");
            }
        }
        vox_render::apply_film(&hdr, size, size, &opts)
    } else {
        vox_render::render_path(
            model,
            &ice.document.palette,
            &ice.document.materials,
            &cam,
            size,
            size,
            &opts,
        )
    };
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
    let size = cap_photo(size);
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

fn parse_rgb(s: &Option<String>, default: [f32; 3]) -> Result<[f32; 3]> {
    let Some(s) = s else { return Ok(default) };
    let parts: Vec<f32> = s
        .split(',')
        .map(|p| p.trim().parse::<f32>())
        .collect::<std::result::Result<_, _>>()
        .with_context(|| format!("invalid RGB triple '{s}' (expected e.g. 1.2,1.05,0.85)"))?;
    if parts.len() != 3 {
        anyhow::bail!("invalid RGB triple '{s}' (expected exactly 3 values)");
    }
    Ok([parts[0], parts[1], parts[2]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_size_capped_at_12000() {
        assert_eq!(cap_photo(256), 256);
        assert_eq!(cap_photo(12000), 12000);
        assert_eq!(cap_photo(20000), 12000);
        assert_eq!(cap_photo(0), 1);
    }
}
