//! ESF (Empire Save File) decoder. Vendored from RPFM (MIT) —
//! see `LICENSE-RPFM.md`. Three Kingdoms `ceo_data.ccd` is an ESF
//! file with the CAAB signature.
//!
//! M1 scope: **decode only**. `ESF::decode_bytes` parses CAAB
//! into a `NodeType` tree. CBAB, encoding, and string-collection
//! arrive in later milestones (M3+).

pub mod binary;
pub mod caab;
pub mod error;
pub mod types;
pub mod utils;

use std::io::Cursor;

pub use self::binary::{ReadBytes, WriteBytes};
pub use self::error::{RLibError, Result};
pub use self::types::*;

impl ESF {
    /// Parse a CAAB-signed `.ccd` (or other ESF) byte slice into the
    /// full node tree. CBAB / CEAB / CFAB return an error for now —
    /// only CAAB is implemented in M1.
    pub fn decode_bytes(bytes: &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(bytes);
        Self::decode(&mut cursor)
    }

    /// Decode from any `ReadBytes` source. Caller hasn't consumed
    /// the signature yet.
    pub fn decode<R: ReadBytes>(data: &mut R) -> Result<Self> {
        let mut esf = Self::default();

        let sig_bytes = data.read_slice(4, false)?;
        esf.signature = match sig_bytes.as_slice() {
            b if b == SIGNATURE_CAAB => ESFSignature::CAAB,
            b if b == SIGNATURE_CBAB => ESFSignature::CBAB,
            b if b == SIGNATURE_CEAB => ESFSignature::CEAB,
            b if b == SIGNATURE_CFAB => ESFSignature::CFAB,
            other => return Err(RLibError::UnknownESFSignatureBytes(other[0], other[1])),
        };

        match esf.signature {
            ESFSignature::CAAB => esf.read_caab(data)?,
            _ => return Err(RLibError::DecodingESFUnsupportedSignature(sig_bytes[0], sig_bytes[1])),
        }

        Ok(esf)
    }
}
