use thiserror::Error;

#[derive(Debug, Error)]
pub enum AtlasError {
    #[error("slot index out of range for {level}: got {index}, max {max}")]
    SlotOutOfRange {
        level: &'static str,
        index: u8,
        max: u8,
    },

    #[error("route must contain at least one stop")]
    EmptyRoute,

    #[error("argon2id key derivation failed: {0}")]
    KdfFailed(String),

    #[error("hkdf expansion failed")]
    HkdfFailed,

    #[error("BIP-39 encoding failed: {0}")]
    MnemonicFailed(String),
}
