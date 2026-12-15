//! The `.ice` container — Vox Ice's native project format.
//!
//! Full specification: `docs/formats/ice.md` (version 1). Layout:
//!
//! ```text
//! Header (48 bytes):
//!   0..4   magic "ICE\0"
//!   4..8   u32le header_len (= 48)
//!   8..12  u32le format_version (= 1)
//!   12..16 u32le section_count
//!   16..48 reserved (zero; must be zero in v1)
//! Sections (repeated section_count times):
//!   4 bytes  section id (ASCII)
//!   u64le    payload length
//!   u32le    CRC-32 (IEEE) of payload
//!   payload bytes
//! ```
//!
//! Sections: `PAL1` palette (1024 B, internal order), `MDL1` models,
//! `MAT1` materials (256 DICTs), `RAW1` preserved raw chunks, `IMP1`
//! optional IMAP (256 B), `NOTE` palette notes, `META` (u64le revision).
//! Unknown sections are preserved-opaque on read → write when their id
//! starts with `X` (extension convention); any other unknown section is a
//! reader warning surfaced to the caller, never silently dropped if we can
//! help it: v1 keeps unknown sections in `IceDocument::extra_sections`.

pub mod error;
pub mod sections;

pub use error::IceError;
pub use sections::{read_ice, write_ice, IceDocument};

/// Current format version written by this crate.
pub const FORMAT_VERSION: u32 = 1;
pub const MAGIC: &[u8; 4] = b"ICE\0";
pub const HEADER_LEN: usize = 48;
