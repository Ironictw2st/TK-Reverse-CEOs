//! Subset of `rpfm_lib::error::RLibError` covering just the ESF-decode
//! error paths. Derived from RPFM (MIT). See `LICENSE-RPFM.md`.

use thiserror::Error;

pub type Result<T> = std::result::Result<T, RLibError>;

#[derive(Debug, Error)]
pub enum RLibError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("utf-8 decode: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),

    #[error("unknown ESF signature: {0}")]
    UnknownESFSignature(String),

    #[error("unknown ESF signature bytes: {0:02x} {1:02x}")]
    UnknownESFSignatureBytes(u8, u8),

    #[error("ESF signature {0:02x} {1:02x} is not supported by this decoder")]
    DecodingESFUnsupportedSignature(u8, u8),

    #[error("ESF: unknown node type marker 0x{0:02x}")]
    DecodingESFUnsupportedDataType(u8),

    #[error("ESF: record name index {0} out of range")]
    DecodingESFRecordNameNotFound(u16),

    #[error("ESF: string index {0} out of range")]
    DecodingESFStringNotFound(u32),

    #[error("decode size mismatch: expected stream position {0}, got {1}")]
    DecodingMismatchSizeError(usize, usize),

    #[error("decode bool: expected 0 or 1, got {0}")]
    DecodingBoolError(u8),

    #[error("decode string: couldn't read size prefix for {0}")]
    DecodingStringSizeError(String),

    #[error("ESF compression encountered (COMPRESSED_DATA / CAMPAIGN_ENV) — \
             this build was vendored without LZMA support because our .ccd doesn't use it")]
    CompressionNotSupported,
}
