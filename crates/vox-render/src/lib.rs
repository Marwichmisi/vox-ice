//! Rendering for Vox Ice.
//!
//! Phase 5a (this wave): a deterministic CPU voxel raycaster
//! (Amanatides–Woo DDA over the dense model grid) used for headless
//! previews, silhouette metrics and CLI renders. No GPU, no wall-clock:
//! identical inputs produce byte-identical images, which is what tests
//! and future agent loops need.
//!
//! Phase 5b (next): wgpu interactive viewport (ADR-0001) and the CPU
//! path tracer with the unified-material model. This crate does not
//! mutate documents; it renders an immutable snapshot.

pub mod denoise_plugin;
pub mod pt;
pub mod raster;
pub mod raycast;
pub mod sdf;

pub use pt::{apply_film, render_path, render_path_hdr, IblMap, ProjMode, PtOpts, SkyMode};
pub use raycast::{
    pick_voxel, pick_voxel_excluding, render_model, Camera, Hit, RenderOpts, RgbaImage,
};

/// A rendered frame: row-major RGBA8 pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
