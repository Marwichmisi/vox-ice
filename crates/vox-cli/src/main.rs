//! `vox-cli` — headless Vox Ice operations.
//!
//! `inspect` prints a compact document summary (models, sizes, voxel
//! counts, palette usage, warnings). `convert` rewrites a project between
//! `.vox` and `.ice` (direction inferred from extensions), preserving
//! unmodeled chunks verbatim. This binary is also the testable surface a
//! future MCP server will sit on (same `vox-core` commands, no window).

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "vox-cli", version, about = "Vox Ice headless CLI")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Summarize a .vox or .ice project.
    Inspect { path: PathBuf },
    /// Convert between .vox and .ice (by extension).
    Convert { input: PathBuf, output: PathBuf },
    /// Export OBJ (+MTL+palette PNG) next to `prefix` (e.g. `out/model`).
    ExportObj {
        input: PathBuf,
        prefix: PathBuf,
        /// Disable coplanar face merging (default on: reference
        /// io_obj `merge = 1`, REA §5)
        #[arg(long)]
        no_merge_faces: bool,
        /// Y-up (XZ-Y) axis mapping (default on in library opts)
        #[arg(long)]
        z_up: bool,
    },
    /// Export ASCII PLY (voxel cubes with palette vertex colors).
    ExportPly {
        input: PathBuf,
        output: PathBuf,
        /// Disable coplanar face merging (default on, see ExportObj)
        #[arg(long)]
        no_merge_faces: bool,
    },
    /// Export the document palette as a 256x1 PNG.
    ExportPalette { input: PathBuf, output: PathBuf },
    /// Replace the document palette from a 256x1 PNG; writes .vox/.ice.
    ImportPalette {
        input: PathBuf,
        palette_png: PathBuf,
        output: PathBuf,
    },
    /// Export a point-cloud PLY (io_point).
    ExportPoints { input: PathBuf, output: PathBuf },
    /// Export separated-cubes OBJ (+MTL+PNG) next to `prefix` (io_cube).
    ExportCubes { input: PathBuf, prefix: PathBuf },
    /// Export the slice-stack PNG (o slice).
    ExportSlice { input: PathBuf, output: PathBuf },
    /// Export the 2D front sprite PNG (io_2d, 16px voxels).
    ExportSprite2d { input: PathBuf, output: PathBuf },
    /// Export the isometric sprite PNG (io_iso, 4 views).
    ExportIso { input: PathBuf, output: PathBuf },
    /// Import an OBJ mesh by voxelization (palette PNG sidecar if present).
    ImportObj { input: PathBuf, output: PathBuf },
    /// Import a PNG/JPEG sprite as a flat voxel model.
    ImportSprite { input: PathBuf, output: PathBuf },
    /// Export a text component (mtl|render|camera|note|arg) to a file.
    ExportComponent {
        input: PathBuf,
        kind: String,
        output: PathBuf,
    },
    /// Import a text component into a document, writing vox/ice.
    ImportComponent {
        input: PathBuf,
        kind: String,
        component: PathBuf,
        output: PathBuf,
    },
    /// Import an XRAW raw volume as a vox/ice document.
    ImportXraw { input: PathBuf, output: PathBuf },
    /// Export the first model as XRAW.
    ExportXraw { input: PathBuf, output: PathBuf },
    /// Import a Qubicle Binary (.qb) file (models fused into one).
    ImportQb { input: PathBuf, output: PathBuf },
    /// Export the document as uncompressed QB.
    ExportQb { input: PathBuf, output: PathBuf },
    /// Import a Slab6 legacy .vox volume.
    ImportSlab { input: PathBuf, output: PathBuf },
    /// Export the first model as Slab6.
    ExportSlab { input: PathBuf, output: PathBuf },
    /// Export the first model as marching-cubes PLY.
    ExportMc { input: PathBuf, output: PathBuf },
    /// Path-trace the first model to PNG (CPU, deterministic seed).
    RenderPt {
        input: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 256)]
        size: u32,
        #[arg(long, default_value_t = 16)]
        spp: u32,
        /// Radiance .hdr equirect environment for image-based lighting.
        #[arg(long)]
        ibl: Option<PathBuf>,
        /// Thin-lens depth-of-field disc radius in world units (0 = off).
        #[arg(long, default_value_t = 0.0)]
        dof: f32,
        #[arg(long, default_value_t = 0.0)]
        fog: f32,
        #[arg(long, default_value_t = 0.0)]
        bloom: f32,
        #[arg(long)]
        denoise: bool,
        #[arg(long, default_value_t = 0)]
        blades: u32,
        #[arg(long)]
        pixelated: bool,
        #[arg(long)]
        transparent: bool,
        /// perspective | stereographic | panorama
        #[arg(long, default_value = "perspective")]
        proj: String,
    },
    /// Render a deterministic preview of the first model to PNG.
    RenderPreview {
        input: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 512)]
        size: u32,
    },
}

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

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Cmd::Inspect { path } => {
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
        }
        Cmd::Convert { input, output } => {
            let (ice, warnings) = load(&input)?;
            for w in &warnings {
                eprintln!("warning: {w}");
            }
            let out_bytes = match ext(&output).as_str() {
                "ice" => vox_ice::write_ice(&ice),
                "vox" => vox_formats::write_vox(&ice.document),
                other => bail!("unsupported output extension .{other} (expected .vox or .ice)"),
            };
            std::fs::write(&output, &out_bytes)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes)",
                input.display(),
                output.display(),
                out_bytes.len()
            );
        }
        Cmd::ExportObj {
            input,
            prefix,
            no_merge_faces,
            z_up,
        } => {
            let (ice, _) = load(&input)?;
            let name = prefix
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "model".into());
            let (obj, mtl) = vox_formats::mesh::export_obj(
                &ice.document,
                &name,
                &vox_formats::mesh::MeshOptions {
                    merge_faces: !no_merge_faces,
                    y_up: !z_up,
                    ..Default::default()
                },
            );
            let png = vox_formats::palette_png::palette_to_png(&ice.document.palette)
                .context("encoding palette PNG")?;
            std::fs::write(prefix.with_extension("obj"), obj).context("writing .obj")?;
            std::fs::write(prefix.with_extension("mtl"), mtl).context("writing .mtl")?;
            std::fs::write(prefix.with_extension("png"), png).context("writing palette .png")?;
            println!("exported {}.obj/.mtl/.png", prefix.display());
        }
        Cmd::ExportPly {
            input,
            output,
            no_merge_faces,
        } => {
            let (ice, _) = load(&input)?;
            let ply = vox_formats::mesh::export_ply(
                &ice.document,
                &vox_formats::mesh::MeshOptions {
                    merge_faces: !no_merge_faces,
                    ..Default::default()
                },
            );
            std::fs::write(&output, ply)
                .with_context(|| format!("writing {}", output.display()))?;
            println!("{} -> {} ", input.display(), output.display());
        }
        Cmd::ExportPalette { input, output } => {
            let (ice, _) = load(&input)?;
            let bytes: Vec<u8> = match ext(&output).as_str() {
                "png" => vox_formats::palette_png::palette_to_png(&ice.document.palette)
                    .context("encoding palette PNG")?,
                "act" => vox_formats::act::palette_to_act(&ice.document.palette).to_vec(),
                other => bail!("unsupported palette extension .{other} (expected .png or .act)"),
            };
            std::fs::write(&output, &bytes)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes)",
                input.display(),
                output.display(),
                bytes.len()
            );
        }
        Cmd::ImportPalette {
            input,
            palette_png,
            output,
        } => {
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
            std::fs::write(&output, &out_bytes)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "palette replaced -> {} ({} bytes)",
                output.display(),
                out_bytes.len()
            );
        }
        Cmd::ExportPoints { input, output } => {
            let (ice, _) = load(&input)?;
            let ply = vox_formats::volumes::export_points_ply(
                &ice.document,
                &vox_formats::mesh::MeshOptions::default(),
                [0.0; 3],
            );
            std::fs::write(&output, ply)
                .with_context(|| format!("writing {}", output.display()))?;
            println!("{} -> {}", input.display(), output.display());
        }
        Cmd::ExportCubes { input, prefix } => {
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
        }
        Cmd::ExportSlice { input, output } => {
            let (ice, _) = load(&input)?;
            let png =
                vox_formats::volumes::export_slice_png(&ice.document).context("slice export")?;
            std::fs::write(&output, &png)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes)",
                input.display(),
                output.display(),
                png.len()
            );
        }
        Cmd::ExportSprite2d { input, output } => {
            let (ice, _) = load(&input)?;
            let png = vox_formats::volumes::export_sprite_2d_png(&ice.document, 16, true, false)
                .context("2d sprite export")?;
            std::fs::write(&output, &png)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes)",
                input.display(),
                output.display(),
                png.len()
            );
        }
        Cmd::ExportIso { input, output } => {
            let (ice, _) = load(&input)?;
            let png = vox_formats::volumes::export_iso_png(&ice.document, 2, 4, 4)
                .context("iso export")?;
            std::fs::write(&output, &png)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes)",
                input.display(),
                output.display(),
                png.len()
            );
        }
        Cmd::ImportObj { input, output } => {
            let text = std::fs::read_to_string(&input)
                .with_context(|| format!("reading {}", input.display()))?;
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
        }
        Cmd::ImportSprite { input, output } => {
            let bytes =
                std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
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
        }
        Cmd::ExportComponent {
            input,
            kind,
            output,
        } => {
            let (ice, _) = load(&input)?;
            let text = vox_formats::textcomp::export_component(&ice.document, &kind)
                .context("exporting component")?;
            std::fs::write(&output, text)
                .with_context(|| format!("writing {}", output.display()))?;
            println!("{} [{}] -> {}", input.display(), kind, output.display());
        }
        Cmd::ImportComponent {
            input,
            kind,
            component,
            output,
        } => {
            let (mut ice, _) = load(&input)?;
            let text = std::fs::read_to_string(&component)
                .with_context(|| format!("reading {}", component.display()))?;
            vox_formats::textcomp::import_component(&mut ice.document, &kind, &text)
                .context("importing component")?;
            write_doc(&ice.document, &output)?;
            println!("{} [{}] -> {}", component.display(), kind, output.display());
        }
        Cmd::ImportXraw { input, output } => {
            let bytes =
                std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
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
        }
        Cmd::ExportXraw { input, output } => {
            let (ice, _) = load(&input)?;
            let model = ice
                .document
                .models
                .first()
                .ok_or_else(|| anyhow::anyhow!("no models"))?;
            let bytes = vox_formats::xraw::write_xraw(model, &ice.document.palette);
            std::fs::write(&output, &bytes)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes, first model)",
                input.display(),
                output.display(),
                bytes.len()
            );
        }
        Cmd::ImportQb { input, output } => {
            let bytes =
                std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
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
        }
        Cmd::ExportQb { input, output } => {
            let (ice, _) = load(&input)?;
            let bytes = vox_formats::qb::write_qb(&ice.document);
            std::fs::write(&output, &bytes)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes)",
                input.display(),
                output.display(),
                bytes.len()
            );
        }
        Cmd::ImportSlab { input, output } => {
            let bytes =
                std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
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
        }
        Cmd::ExportSlab { input, output } => {
            let (ice, _) = load(&input)?;
            let model = ice
                .document
                .models
                .first()
                .ok_or_else(|| anyhow::anyhow!("no models"))?;
            let bytes = vox_formats::slab::write_slab(model, &ice.document.palette);
            std::fs::write(&output, &bytes)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes, first model)",
                input.display(),
                output.display(),
                bytes.len()
            );
        }
        Cmd::ExportMc { input, output } => {
            let (ice, _) = load(&input)?;
            let model = ice
                .document
                .models
                .first()
                .ok_or_else(|| anyhow::anyhow!("no models"))?;
            let opts = vox_formats::mesh::MeshOptions {
                y_up: false,
                ..Default::default()
            };
            let ply = vox_formats::mc::export_mc_ply(model, &ice.document.palette, &opts);
            std::fs::write(&output, &ply)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "{} -> {} ({} bytes)",
                input.display(),
                output.display(),
                ply.len()
            );
        }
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
        } => {
            let (ice, _) = load(&input)?;
            let model = ice
                .document
                .models
                .first()
                .ok_or_else(|| anyhow::anyhow!("document has no models"))?;
            let cam = vox_render::raycast::frame_camera(model, 45.0, 35.0, 50.0);
            let ibl_map = match &ibl {
                Some(p) => {
                    let bytes =
                        std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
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
        }
        Cmd::RenderPreview {
            input,
            output,
            size,
        } => {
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
        }
    }
    Ok(())
}
