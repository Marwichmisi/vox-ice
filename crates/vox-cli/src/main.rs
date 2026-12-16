//! `vox-cli` — headless Vox Ice operations.
//!
//! `inspect` prints a compact document summary (models, sizes, voxel
//! counts, palette usage, warnings). `convert` rewrites a project between
//! `.vox` and `.ice` (direction inferred from extensions), preserving
//! unmodeled chunks verbatim. This binary is also the testable surface a
//! future MCP server will sit on (same `vox-core` commands, no window).

use std::path::PathBuf;

use anyhow::Result;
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

mod cmds;

fn main() -> Result<()> {
    let cli = Cli::parse();
    cmds::run(cli.command)
}
