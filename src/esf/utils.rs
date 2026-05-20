//! Shared ESF node read/write logic. Derived from
//! `rpfm_lib::files::esf::utils` (MIT). See `LICENSE-RPFM.md`.
//!
//! For M1 (decode only), this file contains just `read_node`.
//! `save_node` and `read_string_from_node` arrive in M3+.

use std::collections::BTreeMap;
use std::io::SeekFrom;

use super::binary::ReadBytes;
use super::error::{RLibError, Result};
use super::types::*;

impl ESF {

    /// Recursively decode one node and all its descendants. Called by
    /// `read_caab` / `read_cbab` for the root, and recurses through
    /// record-node children.
    pub(crate) fn read_node<R: ReadBytes>(
        data: &mut R,
        is_root_node: bool,
        record_names: &[String],
        strings_utf8: &BTreeMap<u32, String>,
        strings_utf16: &BTreeMap<u32, String>,
    ) -> Result<NodeType> {
        let header_start = data.stream_position()? as usize;
        let next_byte = data.read_u8()?;
        let is_record = next_byte & RecordNodeFlags::IS_RECORD_NODE.bits()
            == RecordNodeFlags::IS_RECORD_NODE.bits();

        let node_type = if is_record {
            let record_flags = RecordNodeFlags::from_bits_truncate(next_byte);
            let has_non_optimized_info =
                record_flags.contains(RecordNodeFlags::HAS_NON_OPTIMIZED_INFO) || is_root_node;
            let name_index;
            let version;

            if has_non_optimized_info {
                name_index = data.read_u16()?;
                version    = data.read_u8()?;
            } else {
                // Optimized record header: version in bits 1-4, name
                // index = (low bit << 8) | next byte.
                version    = (next_byte & 0x1E) >> 1;
                name_index = (((next_byte & 1) as u16) << 8) + data.read_u8()? as u16;
            }

            let name = match record_names.get(name_index as usize) {
                Some(n) => n.to_owned(),
                None    => return Err(RLibError::DecodingESFRecordNameNotFound(name_index)),
            };

            let block_size  = data.read_cauleb128()?;
            let group_count = if record_flags.contains(RecordNodeFlags::HAS_NESTED_BLOCKS) {
                data.read_cauleb128()?
            } else { 1 };

            let body_start = data.stream_position()? as usize;
            let final_block_offset = body_start + block_size as usize;
            let mut children = Vec::with_capacity(group_count as usize);
            let mut group_starts: Vec<usize> = if record_flags.contains(RecordNodeFlags::HAS_NESTED_BLOCKS) {
                Vec::with_capacity(group_count as usize)
            } else { Vec::new() };

            for _ in 0..group_count {
                let final_entry_offset = if record_flags.contains(RecordNodeFlags::HAS_NESTED_BLOCKS) {
                    group_starts.push(data.stream_position()? as usize);
                    let entry_size = data.read_cauleb128()?;
                    data.stream_position()? as usize + entry_size as usize
                } else {
                    final_block_offset
                };

                let mut node_list = vec![];
                while data.stream_position()? < final_entry_offset as u64 {
                    node_list.push(Self::read_node(data, false, record_names, strings_utf8, strings_utf16)?);
                }

                let curr_pos = data.stream_position()?;
                if curr_pos != final_entry_offset as u64 {
                    return Err(RLibError::DecodingMismatchSizeError(final_entry_offset, curr_pos as usize));
                }
                children.push(node_list);
            }

            let curr_pos = data.stream_position()?;
            if curr_pos != final_block_offset as u64 {
                return Err(RLibError::DecodingMismatchSizeError(final_block_offset, curr_pos as usize));
            }

            NodeType::Record(Box::new(RecordNode {
                record_flags, version, name, children,
                header_start,
                body_start,
                body_size: block_size as usize,
                group_starts,
            }))
        }

        else { match next_byte {
            INVALID => return Err(RLibError::DecodingESFUnsupportedDataType(next_byte)),

            // Primitives
            BOOL => NodeType::Bool(BoolNode { value: data.read_bool()?, optimized: false }),
            I8   => NodeType::I8(data.read_i8()?),
            I16  => NodeType::I16(data.read_i16()?),
            I32  => NodeType::I32(I32Node { value: data.read_i32()?, optimized: false }),
            I64  => NodeType::I64(data.read_i64()?),
            U8   => NodeType::U8(data.read_u8()?),
            U16  => NodeType::U16(data.read_u16()?),
            U32  => NodeType::U32(U32Node { value: data.read_u32()?, optimized: false }),
            U64  => NodeType::U64(data.read_u64()?),
            F32  => NodeType::F32(F32Node { value: data.read_f32()?, optimized: false }),
            F64  => NodeType::F64(data.read_f64()?),

            COORD_2D => NodeType::Coord2d(Coordinates2DNode { x: data.read_f32()?, y: data.read_f32()? }),
            COORD_3D => NodeType::Coord3d(Coordinates3DNode { x: data.read_f32()?, y: data.read_f32()?, z: data.read_f32()? }),

            UTF16 => {
                let idx = data.read_u32()?;
                match strings_utf16.get(&idx) {
                    Some(s) => NodeType::Utf16(s.to_owned()),
                    None    => return Err(RLibError::DecodingESFStringNotFound(idx)),
                }
            }
            ASCII => {
                let idx = data.read_u32()?;
                match strings_utf8.get(&idx) {
                    Some(s) => NodeType::Ascii(s.to_owned()),
                    None    => return Err(RLibError::DecodingESFStringNotFound(idx)),
                }
            }
            ANGLE => NodeType::Angle(data.read_i16()?),

            // Optimized primitives
            BOOL_TRUE  => NodeType::Bool(BoolNode { value: true,  optimized: true }),
            BOOL_FALSE => NodeType::Bool(BoolNode { value: false, optimized: true }),
            U32_ZERO   => NodeType::U32(U32Node { value: 0, optimized: true }),
            U32_ONE    => NodeType::U32(U32Node { value: 1, optimized: true }),
            U32_BYTE   => NodeType::U32(U32Node { value: data.read_u8()? as u32, optimized: true }),
            U32_16BIT  => NodeType::U32(U32Node { value: data.read_u16()? as u32, optimized: true }),
            U32_24BIT  => NodeType::U32(U32Node { value: data.read_u24()?, optimized: true }),
            I32_ZERO   => NodeType::I32(I32Node { value: 0, optimized: true }),
            I32_BYTE   => NodeType::I32(I32Node { value: data.read_i8()? as i32, optimized: true }),
            I32_16BIT  => NodeType::I32(I32Node { value: data.read_i16()? as i32, optimized: true }),
            I32_24BIT  => NodeType::I32(I32Node { value: data.read_i24()?, optimized: true }),
            F32_ZERO   => NodeType::F32(F32Node { value: 0.0, optimized: true }),

            // Unknown nodes
            UNKNOWN_21 => NodeType::Unknown21(data.read_u32()?),
            UNKNOWN_23 => NodeType::Unknown23(data.read_u8()?),
            UNKNOWN_24 => NodeType::Unknown24(data.read_u16()?),
            UNKNOWN_25 => NodeType::Unknown25(data.read_u32()?),
            UNKNOWN_26 => {
                let mut node_data = vec![];
                let first_byte = data.read_u8()?;
                node_data.push(first_byte);
                if first_byte % 8 == 0 && first_byte != 0 {
                    node_data.extend_from_slice(&data.read_slice(first_byte as usize, false)?);
                } else {
                    node_data.extend_from_slice(&data.read_slice(7, false)?);
                }
                let last_byte = data.read_u8();
                if last_byte.is_ok() && last_byte.unwrap() != 0x9C {
                    data.seek(SeekFrom::Current(-1))?;
                }
                NodeType::Unknown26(node_data)
            }

            // Arrays of primitives
            BOOL_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_bool()?); }
                NodeType::BoolArray(v)
            }
            I8_ARRAY => {
                let size = data.read_cauleb128()?;
                NodeType::I8Array(data.read_slice(size as usize, false)?)
            }
            I16_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_i16()?); }
                NodeType::I16Array(v)
            }
            I32_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_i32()?); }
                NodeType::I32Array(VecI32Node { value: v, optimized: false })
            }
            I64_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_i64()?); }
                NodeType::I64Array(v)
            }
            U8_ARRAY => {
                let size = data.read_cauleb128()?;
                NodeType::U8Array(data.read_slice(size as usize, false)?)
            }
            U16_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_u16()?); }
                NodeType::U16Array(v)
            }
            U32_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_u32()?); }
                NodeType::U32Array(VecU32Node { value: v, optimized: false })
            }
            U64_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_u64()?); }
                NodeType::U64Array(v)
            }
            F32_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_f32()?); }
                NodeType::F32Array(v)
            }
            F64_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_f64()?); }
                NodeType::F64Array(v)
            }
            COORD_2D_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end {
                    v.push(Coordinates2DNode { x: data.read_f32()?, y: data.read_f32()? });
                }
                NodeType::Coord2dArray(v)
            }
            COORD_3D_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end {
                    v.push(Coordinates3DNode {
                        x: data.read_f32()?, y: data.read_f32()?, z: data.read_f32()?,
                    });
                }
                NodeType::Coord3dArray(v)
            }
            UTF16_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end {
                    let idx = data.read_u32()?;
                    match strings_utf16.get(&idx) {
                        Some(s) => v.push(s.to_owned()),
                        None    => return Err(RLibError::DecodingESFStringNotFound(idx)),
                    }
                }
                NodeType::Utf16Array(v)
            }
            ASCII_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end {
                    let idx = data.read_u32()?;
                    match strings_utf8.get(&idx) {
                        Some(s) => v.push(s.to_owned()),
                        None    => return Err(RLibError::DecodingESFStringNotFound(idx)),
                    }
                }
                NodeType::AsciiArray(v)
            }
            ANGLE_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_i16()?); }
                NodeType::AngleArray(v)
            }

            // Optimized arrays
            U32_BYTE_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_u8()? as u32); }
                NodeType::U32Array(VecU32Node { value: v, optimized: true })
            }
            U32_16BIT_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_u16()? as u32); }
                NodeType::U32Array(VecU32Node { value: v, optimized: true })
            }
            U32_24BIT_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_u24()?); }
                NodeType::U32Array(VecU32Node { value: v, optimized: true })
            }
            I32_BYTE_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_i8()? as i32); }
                NodeType::I32Array(VecI32Node { value: v, optimized: true })
            }
            I32_16BIT_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_i16()? as i32); }
                NodeType::I32Array(VecI32Node { value: v, optimized: true })
            }
            I32_24BIT_ARRAY => {
                let mut v = vec![];
                let size = data.read_cauleb128()?;
                let end = data.stream_position()? + size as u64;
                while data.stream_position()? < end { v.push(data.read_i24()?); }
                NodeType::I32Array(VecI32Node { value: v, optimized: true })
            }

            _ => return Err(RLibError::DecodingESFUnsupportedDataType(next_byte)),
        }};

        Ok(node_type)
    }
}
