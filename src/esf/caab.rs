//! CAAB-format ESF decoding. Derived from
//! `rpfm_lib::files::esf::caab::read_caab` (MIT). See `LICENSE-RPFM.md`.
//!
//! Compression branch (CAMPAIGN_ENV / COMPRESSED_DATA) is stripped —
//! our `.ccd` doesn't use it; if a future file does, we'll see the
//! `CompressionNotSupported` error and know to wire it back in.
//!
//! `save_caab` is NOT vendored in M1 (decode-only milestone).

use std::collections::BTreeMap;
use std::io::SeekFrom;

use super::binary::ReadBytes;
use super::error::{RLibError, Result};
use super::types::*;

impl ESF {

    /// Decode a CAAB-format ESF. Caller has already read+matched the
    /// 4-byte signature; this picks up at the start of `unknown_1`.
    pub(crate) fn read_caab<R: ReadBytes>(&mut self, data: &mut R) -> Result<()> {
        self.unknown_1     = data.read_u32()?;
        self.creation_date = data.read_u32()?;
        let record_names_offset = data.read_u32()?;
        let nodes_offset = data.stream_position()?;

        // Read the three string tables first — nodes reference them.
        data.seek(SeekFrom::Start(record_names_offset as u64))?;

        let record_names_count = data.read_u16()?;
        let mut record_names = vec![];
        for _ in 0..record_names_count {
            record_names.push(data.read_sized_string_u8()?);
        }

        let strings_count_utf16 = data.read_u32()?;
        let mut strings_utf16 = BTreeMap::new();
        for _ in 0..strings_count_utf16 {
            let name  = data.read_sized_string_u16()?;
            let index = data.read_u32()?;
            strings_utf16.insert(index, name);
        }

        let strings_count_utf8 = data.read_u32()?;
        let mut strings_utf8 = BTreeMap::new();
        for _ in 0..strings_count_utf8 {
            let name  = data.read_sized_string_u8()?;
            let index = data.read_u32()?;
            strings_utf8.insert(index, name);
        }

        let data_len = data.len()?;
        let curr_pos = data.stream_position()?;
        if curr_pos != data_len {
            return Err(RLibError::DecodingMismatchSizeError(data_len as usize, curr_pos as usize));
        }

        // Jump back to the node tree and decode it recursively.
        data.seek(SeekFrom::Start(nodes_offset))?;
        self.root_node = Self::read_node(data, true, &record_names, &strings_utf8, &strings_utf16)?;

        let curr_pos = data.stream_position()?;
        if curr_pos != record_names_offset as u64 {
            return Err(RLibError::DecodingMismatchSizeError(record_names_offset as usize, curr_pos as usize));
        }

        // Compression check — our `.ccd` has no `COMPRESSED_DATA`, but
        // bail loudly if we ever encounter it so we know to wire LZMA
        // support in.
        if let NodeType::Record(ref node) = self.root_node {
            if let Some(child) = node.children.first() {
                if let Some(NodeType::Record(cnode)) = child.last() {
                    if cnode.name == COMPRESSED_DATA_TAG {
                        return Err(RLibError::CompressionNotSupported);
                    }
                }
            }
        }

        // Retain the string tables so callers can do reverse lookups
        // (e.g. for ASCII-slot-as-entity-id derivations in `.ccd`
        // CREATE sections).
        self.record_names  = record_names;
        self.strings_utf8  = strings_utf8;
        self.strings_utf16 = strings_utf16;

        Ok(())
    }
}
