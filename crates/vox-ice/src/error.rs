#[derive(Debug, thiserror::Error)]
pub enum IceError {
    #[error("bad .ice magic (expected ICE\\0)")]
    BadMagic,
    #[error("unsupported .ice format version {version} (reader supports <= 1)")]
    UnsupportedVersion { version: u32 },
    #[error("truncated at offset {0}")]
    Truncated(usize),
    #[error("section {id:?} CRC mismatch: stored {stored:#010x}, computed {computed:#010x}")]
    CrcMismatch {
        id: [u8; 4],
        stored: u32,
        computed: u32,
    },
    #[error("duplicate section {0:?}")]
    DuplicateSection([u8; 4]),
    #[error("section {id:?} has invalid payload length {len}")]
    BadSection { id: [u8; 4], len: usize },
    #[error("document error: {0}")]
    Core(String),
}

impl From<vox_core::model::ModelError> for IceError {
    fn from(e: vox_core::model::ModelError) -> Self {
        IceError::Core(e.to_string())
    }
}
