//! File-format readers/writers for Vox Ice.
//!
//! Every parser is *bounded and validating-before-allocating*: chunk sizes
//! are checked against the real input length with checked arithmetic, model
//! dimensions against the documented 256-per-axis canvas, and voxel counts
//! against the declared volume, before any large allocation (audit §S2).
//! Rejection is atomic: callers keep their previous document untouched.
//!
//! Data we do not model yet is preserved verbatim in
//! [`vox_core::RawChunk`] and reported in [`ParseReport::warnings`] —
//! never silently dropped.

pub mod act;
pub mod configtxt;
pub mod dict;
pub mod hdr;
pub mod iso;
pub mod mc;
pub(crate) mod mc_subdiv;
pub mod mc_tables;
pub mod mesh;
pub mod obj_import;
pub mod palette_png;
pub mod qb;
pub mod slab;
pub mod sprite;
pub mod sprite2d;
pub mod textcomp;
pub mod volumes;
pub mod vox;
pub mod xraw;

pub use vox::{parse_vox, write_vox, ParseReport, VoxError};

/// Hard caps applied to untrusted inputs.
pub const MAX_INPUT_BYTES: usize = 512 * 1024 * 1024;
pub const MAX_MODELS: usize = 4096;
pub const MAX_DICT_PAIRS: usize = 4096;
pub const MAX_DICT_STRING: usize = 64 * 1024;
