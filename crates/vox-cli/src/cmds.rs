//! CLI command dispatch: thin match delegating to per-group
//! implementations (extracted from main.rs).

use std::path::Path;

use anyhow::{bail, Context, Result};

use super::Cmd;

mod export;
mod import;
mod render;

fn ext(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn load(path: &Path) -> Result<(vox_ice::IceDocument, Vec<String>)> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    match ext(path).as_str() {
        "vox" => {
            let report = vox_formats::parse_vox(&bytes).context("parsing .vox")?;
            Ok((
                vox_ice::IceDocument {
                    document: report.document,
                    extra_sections: vec![],
                    warnings: vec![],
                },
                report.warnings,
            ))
        }
        "ice" => {
            let ice = vox_ice::read_ice(&bytes).context("parsing .ice")?;
            Ok((ice.clone_without(), ice.warnings.clone()))
        }
        other => bail!("unsupported input extension .{other} (expected .vox or .ice)"),
    }
}

/// Small helper trait to move the document out of an `IceDocument` clone.
trait CloneWithout {
    fn clone_without(&self) -> Self;
}
impl CloneWithout for vox_ice::IceDocument {
    fn clone_without(&self) -> Self {
        vox_ice::IceDocument {
            document: self.document.clone(),
            extra_sections: self.extra_sections.clone(),
            warnings: Vec::new(),
        }
    }
}

fn write_doc(doc: &vox_core::Document, output: &Path) -> Result<()> {
    let bytes = match ext(output).as_str() {
        "ice" => vox_ice::write_ice(&vox_ice::IceDocument {
            document: doc.clone(),
            extra_sections: vec![],
            warnings: vec![],
        }),
        "vox" => vox_formats::write_vox(doc),
        other => bail!("unsupported output extension .{other} (expected .vox or .ice)"),
    };
    std::fs::write(output, &bytes).with_context(|| format!("writing {}", output.display()))
}

pub(super) fn run(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Inspect { path } => export::cmd_inspect(path),
        Cmd::Convert { input, output } => export::cmd_convert(input, output),
        Cmd::ExportObj {
            input,
            prefix,
            no_merge_faces,
            z_up,
            scale,
            cw,
            local,
            axis,
            selection,
        } => export::cmd_export_obj(
            input,
            prefix,
            export::MeshExportArgs {
                scale,
                cw,
                local,
                axis,
                selection,
                no_merge_faces,
                z_up,
            },
        ),
        Cmd::ExportPly {
            input,
            output,
            no_merge_faces,
            scale,
            cw,
            local,
            axis,
            selection,
        } => export::cmd_export_ply(
            input,
            output,
            export::MeshExportArgs {
                scale,
                cw,
                local,
                axis,
                selection,
                no_merge_faces,
                z_up: false,
            },
        ),
        Cmd::ExportPalette { input, output } => export::cmd_export_palette(input, output),
        Cmd::ImportPalette {
            input,
            palette_png,
            output,
        } => export::cmd_import_palette(input, palette_png, output),
        Cmd::ExportPoints { input, output } => export::cmd_export_points(input, output),
        Cmd::ExportCubes { input, prefix } => export::cmd_export_cubes(input, prefix),
        Cmd::ExportSlice { input, output } => export::cmd_export_slice(input, output),
        Cmd::ExportSprite2d {
            input,
            output,
            config,
        } => export::cmd_export_sprite2d(input, output, config),
        Cmd::ExportIso {
            input,
            output,
            config,
        } => export::cmd_export_iso(input, output, config),
        Cmd::ImportObj { input, output } => import::cmd_import_obj(input, output),
        Cmd::ImportSprite { input, output } => import::cmd_import_sprite(input, output),
        Cmd::ExportComponent {
            input,
            kind,
            output,
        } => export::cmd_export_component(input, kind, output),
        Cmd::ImportComponent {
            input,
            kind,
            component,
            output,
        } => export::cmd_import_component(input, kind, component, output),
        Cmd::ImportXraw { input, output } => import::cmd_import_xraw(input, output),
        Cmd::ExportXraw { input, output } => export::cmd_export_xraw(input, output),
        Cmd::ImportQb { input, output } => import::cmd_import_qb(input, output),
        Cmd::ExportQb { input, output } => export::cmd_export_qb(input, output),
        Cmd::ImportSlab { input, output } => import::cmd_import_slab(input, output),
        Cmd::ExportSlab { input, output } => export::cmd_export_slab(input, output),
        Cmd::ExportMc {
            input,
            output,
            scale,
            cw,
            axis,
        } => export::cmd_export_mc(input, output, export::McExportArgs { scale, cw, axis }),
        Cmd::RenderPt {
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
        } => render::cmd_render_pt(render::RenderPtArgs {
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
        }),
        Cmd::RenderPreview {
            input,
            output,
            size,
        } => render::cmd_render_preview(input, output, size),
    }
}
