use serde::{Deserialize, Serialize};

use crate::{material::Materials, Model, Palette};

/// One preserved chunk we do not model semantically yet (scene-graph nodes
/// `nTRN/nGRP/nSHP`, render settings `rOBJ/rCAM`, or genuinely unknown
/// chunks). Content is stored verbatim so a read → write cycle never loses
/// data silently; semantics landpcodes incrementally (Phase 4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawChunk {
    pub id: [u8; 4],
    pub content: Vec<u8>,
    pub children: Vec<u8>,
}

/// The Vox Ice document: everything a `.vox` (or `.ice`) project holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub models: Vec<Model>,
    pub palette: Palette,
    /// 256 materials, ids 1..=256 (see [`crate::Material`]).
    pub materials: Materials,
    /// Scene-graph / render chunks in original order (`nTRN`, `nGRP`,
    /// `nSHP`, `LAYR`, `rOBJ`, `rCAM`, …) — preserved, modeled in Phase 4.
    pub raw_chunks: Vec<RawChunk>,
    /// `IMAP` payload (256 bytes) when present; semantics unresolved,
    /// preserved verbatim with a reader warning (audit §02).
    pub imap: Option<Vec<u8>>,
    /// Palette notes (32 lines). The literal first-line `"NOTE"` artefact
    /// found in all samples is normalized away on read (see formats crate).
    pub notes: Vec<String>,
    /// XS shader arguments (name/value strings), from `i_comp arg`
    /// text components; empty for documents without them. Not stored
    /// in `.vox` (no chunk observed for it), round-trips via `.ice`.
    pub xs_args: Vec<(String, String)>,
    /// Monotone document revision, bumped by every applied [`crate::Command`].
    /// Foundation of the future MCP optimistic-concurrency contract.
    pub revision: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            models: Vec::new(),
            palette: Palette::default(),
            materials: crate::material::default_materials(),
            raw_chunks: Vec::new(),
            imap: None,
            notes: Vec::new(),
            xs_args: Vec::new(),
            revision: 0,
        }
    }
}

impl Document {
    pub fn voxel_total(&self) -> usize {
        self.models.iter().map(Model::voxel_count).sum()
    }

    /// SHA-256-free content fingerprint for tests/replay checks: a simple
    /// stable FNV-1a over sizes, voxels and palette. (Cryptographic hashing
    /// belongs to the `.ice` container CRC, not identity.)
    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |b: u8| {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        for m in &self.models {
            for d in m.size() {
                for b in d.to_le_bytes() {
                    mix(b);
                }
            }
            for v in m.voxels() {
                mix(v.x);
                mix(v.y);
                mix(v.z);
                mix(v.index);
            }
        }
        for c in self.palette.entries().iter() {
            mix(c.r);
            mix(c.g);
            mix(c.b);
            mix(c.a);
        }
        h
    }
}
