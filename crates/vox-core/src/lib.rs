//! Vox Ice headless core.
//!
//! Everything the editor, the CLI and a future MCP server do goes through
//! [`Command`] values applied to a [`Document`], so every mutation is
//! journaled, undoable and replayable (see `docs/reverse/04-mcp-research.md`
//! in the audit workspace, ADR-0001 in this repository).

pub mod command;
pub mod document;
pub mod material;
pub mod model;
pub mod ops;
pub mod palette;
pub mod scene;
pub mod transform;
pub mod world;
pub mod xs;

pub use command::{apply, Command, Journal, VoxelEdit};
pub use document::{Document, RawChunk};
pub use material::Material;
pub use model::Model;
pub use palette::{Palette, Rgba};

/// Maximum number of voxels accepted anywhere in Vox Ice inputs.
/// 256^3 is the documented MagicaVoxel model canvas limit; the per-model
/// bound is enforced by [`Model::new`], this is the global sanity cap used
/// by parsers before allocating.
pub const MAX_MODEL_AXIS: u32 = 256;

/// Index 0 always means "empty voxel" / transparent palette slot.
pub type ColorIndex = u8;
