//! ESF node and record type definitions. Derived from
//! `rpfm_lib::files::esf::mod` (MIT). See `LICENSE-RPFM.md` for
//! attribution. Trimmed: removed `Serialize`/`Deserialize` derives
//! and `getset` accessors (replaced with `pub` fields for simplicity).

use bitflags::bitflags;

//---------------------------------------------------------------------------//
//                              Node Type Markers
//---------------------------------------------------------------------------//

pub const INVALID: u8 = 0x00;

// Primitive type markers (0x01-0x10)
pub const BOOL: u8     = 0x01;
pub const I8: u8       = 0x02;
pub const I16: u8      = 0x03;
pub const I32: u8      = 0x04;
pub const I64: u8      = 0x05;
pub const U8: u8       = 0x06;
pub const U16: u8      = 0x07;
pub const U32: u8      = 0x08;
pub const U64: u8      = 0x09;
pub const F32: u8      = 0x0a;
pub const F64: u8      = 0x0b;
pub const COORD_2D: u8 = 0x0c;
pub const COORD_3D: u8 = 0x0d;
pub const UTF16: u8    = 0x0e;
pub const ASCII: u8    = 0x0f;
pub const ANGLE: u8    = 0x10;

// Optimized primitive markers (0x12-0x1d)
pub const BOOL_TRUE: u8  = 0x12;
pub const BOOL_FALSE: u8 = 0x13;
pub const U32_ZERO: u8   = 0x14;
pub const U32_ONE: u8    = 0x15;
pub const U32_BYTE: u8   = 0x16;
pub const U32_16BIT: u8  = 0x17;
pub const U32_24BIT: u8  = 0x18;
pub const I32_ZERO: u8   = 0x19;
pub const I32_BYTE: u8   = 0x1a;
pub const I32_16BIT: u8  = 0x1b;
pub const I32_24BIT: u8  = 0x1c;
pub const F32_ZERO: u8   = 0x1d;

// Unknown/undocumented type markers (0x21-0x26)
pub const UNKNOWN_21: u8 = 0x21;
pub const UNKNOWN_23: u8 = 0x23;
pub const UNKNOWN_24: u8 = 0x24;
pub const UNKNOWN_25: u8 = 0x25;
pub const UNKNOWN_26: u8 = 0x26;

// Array type markers (0x41-0x50)
pub const BOOL_ARRAY: u8     = 0x41;
pub const I8_ARRAY: u8       = 0x42;
pub const I16_ARRAY: u8      = 0x43;
pub const I32_ARRAY: u8      = 0x44;
pub const I64_ARRAY: u8      = 0x45;
pub const U8_ARRAY: u8       = 0x46;
pub const U16_ARRAY: u8      = 0x47;
pub const U32_ARRAY: u8      = 0x48;
pub const U64_ARRAY: u8      = 0x49;
pub const F32_ARRAY: u8      = 0x4a;
pub const F64_ARRAY: u8      = 0x4b;
pub const COORD_2D_ARRAY: u8 = 0x4c;
pub const COORD_3D_ARRAY: u8 = 0x4d;
pub const UTF16_ARRAY: u8    = 0x4e;
pub const ASCII_ARRAY: u8    = 0x4f;
pub const ANGLE_ARRAY: u8    = 0x50;

// Optimized array markers (0x52-0x5d)
pub const BOOL_TRUE_ARRAY: u8  = 0x52;
pub const BOOL_FALSE_ARRAY: u8 = 0x53;
pub const U32_ZERO_ARRAY: u8   = 0x54;
pub const U32_ONE_ARRAY: u8    = 0x55;
pub const U32_BYTE_ARRAY: u8   = 0x56;
pub const U32_16BIT_ARRAY: u8  = 0x57;
pub const U32_24BIT_ARRAY: u8  = 0x58;
pub const I32_ZERO_ARRAY: u8   = 0x59;
pub const I32_BYTE_ARRAY: u8   = 0x5a;
pub const I32_16BIT_ARRAY: u8  = 0x5b;
pub const I32_24BIT_ARRAY: u8  = 0x5c;
pub const F32_ZERO_ARRAY: u8   = 0x5d;

// Compression-related constants (not used in our .ccd, but listed
// for completeness against the upstream tag table).
pub const COMPRESSED_TAGS: [&str; 1] = ["CAMPAIGN_ENV"];
pub const COMPRESSED_DATA_TAG: &str = "COMPRESSED_DATA";
pub const COMPRESSED_DATA_INFO_TAG: &str = "COMPRESSED_DATA_INFO";

bitflags! {
    /// Flags packed into the first byte of a record node.
    #[derive(PartialEq, Eq, Clone, Copy, Default, Debug)]
    pub struct RecordNodeFlags: u8 {
        const IS_RECORD_NODE         = 0b1000_0000;
        const HAS_NESTED_BLOCKS      = 0b0100_0000;
        const HAS_NON_OPTIMIZED_INFO = 0b0010_0000;
    }
}

//---------------------------------------------------------------------------//
//                              Top-level ESF struct + signature
//---------------------------------------------------------------------------//

#[derive(Eq, PartialEq, Clone, Copy, Debug, Default)]
pub enum ESFSignature {
    #[default]
    CAAB,
    CBAB,
    CEAB,
    CFAB,
}

impl std::fmt::Display for ESFSignature {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", match self {
            Self::CAAB => "CAAB",
            Self::CBAB => "CBAB",
            Self::CEAB => "CEAB",
            Self::CFAB => "CFAB",
        })
    }
}

pub const SIGNATURE_CAAB: &[u8; 4] = &[0xCA, 0xAB, 0x00, 0x00];
pub const SIGNATURE_CBAB: &[u8; 4] = &[0xCB, 0xAB, 0x00, 0x00];
pub const SIGNATURE_CEAB: &[u8; 4] = &[0xCE, 0xAB, 0x00, 0x00];
pub const SIGNATURE_CFAB: &[u8; 4] = &[0xCF, 0xAB, 0x00, 0x00];

#[derive(PartialEq, Clone, Debug, Default)]
pub struct ESF {
    pub signature: ESFSignature,
    pub unknown_1: u32,
    pub creation_date: u32,
    pub root_node: NodeType,

    /// Record-name string table from the file's trailer. Indexed by
    /// position; used by record nodes' `name` field (which already
    /// stores the resolved string). Retained on the ESF struct so
    /// callers can reverse-look-up indices when needed (e.g. to
    /// derive ASCII slot IDs used by Three Kingdoms `.ccd` CREATE
    /// records as cross-table entity ids).
    pub record_names: Vec<String>,

    /// UTF-8 string table (slot → string). The .ccd treats these
    /// slot IDs as the cross-table entity IDs that CREATE sections
    /// emit as `(ASCII_slot, val)` pairs.
    pub strings_utf8: std::collections::BTreeMap<u32, String>,

    /// UTF-16 string table (slot → string). Loc-text references.
    pub strings_utf16: std::collections::BTreeMap<u32, String>,
}

impl ESF {
    /// Reverse lookup: find the UTF-8 string table slot ID for a
    /// resolved string (the same string can only appear once in the
    /// table because strings are deduplicated by the encoder). O(n)
    /// scan; call once and cache if used hot.
    pub fn utf8_slot_for(&self, string: &str) -> Option<u32> {
        self.strings_utf8.iter().find(|(_, s)| *s == string).map(|(k, _)| *k)
    }

    /// Build a reverse map `string → slot_id` for the UTF-8 string
    /// table, for fast bulk lookups.
    pub fn utf8_slot_index(&self) -> std::collections::HashMap<&str, u32> {
        self.strings_utf8.iter().map(|(k, v)| (v.as_str(), *k)).collect()
    }
}

//---------------------------------------------------------------------------//
//                              NodeType + sub-structs
//---------------------------------------------------------------------------//

#[derive(PartialEq, Clone, Debug, Default)]
pub enum NodeType {
    #[default]
    Invalid,

    Bool(BoolNode),
    I8(i8),
    I16(i16),
    I32(I32Node),
    I64(i64),
    U8(u8),
    U16(u16),
    U32(U32Node),
    U64(u64),
    F32(F32Node),
    F64(f64),
    Coord2d(Coordinates2DNode),
    Coord3d(Coordinates3DNode),
    Utf16(String),
    Ascii(String),
    Angle(i16),

    Unknown21(u32),
    Unknown23(u8),
    Unknown24(u16),
    Unknown25(u32),
    Unknown26(Vec<u8>),

    BoolArray(Vec<bool>),
    I8Array(Vec<u8>),
    I16Array(Vec<i16>),
    I32Array(VecI32Node),
    I64Array(Vec<i64>),
    U8Array(Vec<u8>),
    U16Array(Vec<u16>),
    U32Array(VecU32Node),
    U64Array(Vec<u64>),
    F32Array(Vec<f32>),
    F64Array(Vec<f64>),
    Coord2dArray(Vec<Coordinates2DNode>),
    Coord3dArray(Vec<Coordinates3DNode>),
    Utf16Array(Vec<String>),
    AsciiArray(Vec<String>),
    AngleArray(Vec<i16>),

    Record(Box<RecordNode>),
}

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct BoolNode { pub value: bool, pub optimized: bool }

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct I32Node  { pub value: i32, pub optimized: bool }

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct U32Node  { pub value: u32, pub optimized: bool }

#[derive(PartialEq, Clone, Debug)]
pub struct F32Node  { pub value: f32, pub optimized: bool }

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct VecI32Node { pub value: Vec<i32>, pub optimized: bool }

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct VecU32Node { pub value: Vec<u32>, pub optimized: bool }

#[derive(PartialEq, Clone, Default, Debug)]
pub struct Coordinates2DNode { pub x: f32, pub y: f32 }

#[derive(PartialEq, Clone, Default, Debug)]
pub struct Coordinates3DNode { pub x: f32, pub y: f32, pub z: f32 }

#[derive(PartialEq, Clone, Default, Debug)]
pub struct RecordNode {
    pub record_flags: RecordNodeFlags,
    pub version: u8,
    pub name: String,
    /// Children grouped per nested block. Single group at index 0
    /// when `HAS_NESTED_BLOCKS` is clear.
    pub children: Vec<Vec<NodeType>>,

    /// File byte offset where this record's leading type byte sits.
    /// Zero if this record was constructed by code rather than read
    /// from bytes.
    pub header_start: usize,

    /// File byte offset where this record's body begins — i.e., right
    /// after the record's type byte, header bytes, and cauleb128
    /// length prefixes (including the per-group-count cauleb when
    /// `HAS_NESTED_BLOCKS` is set). Stable across read/write because
    /// the byte ranges are an artifact of the input stream, not the
    /// logical tree. Zero if this record was constructed by code
    /// rather than read from bytes.
    pub body_start: usize,

    /// Number of bytes occupied by this record's body — the
    /// cauleb128-decoded block_size value. Equals
    /// `(end of body) - body_start` for read-from-bytes records.
    pub body_size: usize,

    /// For `HAS_NESTED_BLOCKS` records: file byte offset where each
    /// group's `entry_size` cauleb128 begins (i.e., the byte right
    /// before the group's children). `group_starts.len() ==
    /// children.len()`. Per-section decoders consult this to
    /// preserve asskit-emitted cauleb padding widths through
    /// roundtrip (e.g., c0_2a has a handful of rows with 5-byte
    /// padded openers despite small values). Empty for non-nested
    /// records.
    pub group_starts: Vec<usize>,
}
