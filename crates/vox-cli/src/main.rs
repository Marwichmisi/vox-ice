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
// One-shot CLI dispatch: variant size asymmetry is harmless here.
#[allow(clippy::large_enum_variant)]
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
        /// Coordinate scale (default 0.1, reference io scale)
        #[arg(long)]
        scale: Option<f32>,
        /// Clockwise winding (reference cw = 1)
        #[arg(long)]
        cw: bool,
        /// Model-local coordinates (ignore scene transforms)
        #[arg(long)]
        local: bool,
        /// Axis map e.g. XZ-Y or XYZ (overrides --z-up legacy)
        #[arg(long)]
        axis: Option<String>,
        /// Comma-separated model indices to export (e.g. 0,2)
        #[arg(long)]
        selection: Option<String>,
    },
    /// Export ASCII PLY (voxel cubes with palette vertex colors).
    ExportPly {
        input: PathBuf,
        output: PathBuf,
        /// Disable coplanar face merging (default on, see ExportObj)
        #[arg(long)]
        no_merge_faces: bool,
        /// Coordinate scale (default 0.1)
        #[arg(long)]
        scale: Option<f32>,
        /// Clockwise winding (reference cw = 1)
        #[arg(long)]
        cw: bool,
        /// Model-local coordinates (ignore scene transforms)
        #[arg(long)]
        local: bool,
        /// Axis map e.g. XYZ or XZ-Y
        #[arg(long)]
        axis: Option<String>,
        /// Comma-separated model indices to export (e.g. 0,2)
        #[arg(long)]
        selection: Option<String>,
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
    ExportSprite2d {
        input: PathBuf,
        output: PathBuf,
        /// Optional reference `config.txt` for `io_2d` parameters.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Export the isometric sprite PNG (io_iso, 4 views).
    ExportIso {
        input: PathBuf,
        output: PathBuf,
        /// Optional reference `config.txt` for `io_iso` parameters.
        #[arg(long)]
        config: Option<PathBuf>,
    },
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
    ExportMc {
        input: PathBuf,
        output: PathBuf,
        /// Coordinate scale (default 0.1)
        #[arg(long)]
        scale: Option<f32>,
        /// Clockwise winding (reference cw = 1)
        #[arg(long)]
        cw: bool,
        /// Axis map e.g. XYZ (default, Z-up) or XZ-Y
        #[arg(long)]
        axis: Option<String>,
    },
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
        /// Sun elevation in degrees (-85..85).
        #[arg(long, default_value_t = 55.2)]
        sun_pitch: f32,
        /// Sun azimuth in degrees.
        #[arg(long, default_value_t = -142.1)]
        sun_yaw: f32,
        /// Sun disc angular radius in degrees (area light for MIS).
        #[arg(long, default_value_t = 2.14)]
        sun_radius: f32,
        /// Disable the directional sun.
        #[arg(long)]
        no_sun: bool,
        /// gradient | uniform | atmosphere
        #[arg(long, default_value = "gradient")]
        sky: String,
        /// Total path bounce budget.
        #[arg(long, default_value_t = 4)]
        bounces: u32,
        /// Diffuse-only bounce budget (default: unlimited).
        #[arg(long)]
        diffuse_bounces: Option<u32>,
        /// Specular-only bounce budget (default: unlimited).
        #[arg(long)]
        specular_bounces: Option<u32>,
        /// Scatter-only bounce budget (default: unlimited).
        #[arg(long)]
        scatter_bounces: Option<u32>,
        /// Sparse-volume traversal (identical image, faster).
        #[arg(long)]
        sparse: bool,
        /// Translucent (glass-attenuated) shadows.
        #[arg(long)]
        translucent: bool,
        /// Hide the ground plane.
        #[arg(long)]
        no_ground: bool,
        /// Hide ground grid lines (ground plane still shaded).
        #[arg(long)]
        no_ground_grid: bool,
        /// Film exposure multiplier.
        #[arg(long, default_value_t = 1.0)]
        expo: f32,
        /// Vignette strength 0..1.
        #[arg(long, default_value_t = 0.0)]
        vignette: f32,
        /// ACES filmic tonemapping (else gamma curve).
        #[arg(long)]
        aces: bool,
        /// Gamma for the non-ACES film curve.
        #[arg(long, default_value_t = 2.2)]
        gamma: f32,
        /// Depth-of-field focus distance (default: to target).
        #[arg(long)]
        focus: Option<f32>,
        /// Linear luminance clamp (0 = off).
        #[arg(long, default_value_t = 0.0)]
        clamp: f32,
        /// Sun color as "r,g,b" linear floats.
        #[arg(long)]
        sun_color: Option<String>,
        /// Sky gradient top color as "r,g,b".
        #[arg(long)]
        sky_top: Option<String>,
        /// Sky gradient bottom color as "r,g,b".
        #[arg(long)]
        sky_bottom: Option<String>,
        /// Horizon band center (dir.z fraction -1..1).
        #[arg(long, default_value_t = 0.0)]
        horizon: f32,
        /// Horizon band color as "r,g,b".
        #[arg(long)]
        horizon_color: Option<String>,
        /// Atmosphere Rayleigh density _ray_d (0..1, default 0.4).
        #[arg(long, default_value_t = 0.4)]
        atm_ray_d: f32,
        /// Atmosphere Mie density _mie_d (0..1, default 0.4).
        #[arg(long, default_value_t = 0.4)]
        atm_mie_d: f32,
        /// Atmosphere ozone density _o3_d (0..1, default 0).
        #[arg(long, default_value_t = 0.0)]
        atm_o3_d: f32,
        /// Atmosphere Mie asymmetry _mie_g (default 0.85).
        #[arg(long, default_value_t = 0.85)]
        atm_mie_g: f32,
        /// OIDN plugin name/path (e.g. intel_oidn) run after HDR
        /// accumulation; falls back to the bilateral approximation.
        #[arg(long)]
        denoise_plugin: Option<String>,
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
