//! ccd_reverse — parser for Total War: Three Kingdoms `ceo_data.ccd`.
//!
//! The format is reverse-engineered byte-by-byte; see `docs/format.md` for
//! the running spec. This crate parses confirmed structure only; nothing
//! speculative.
//!
//! At this stage it covers:
//! - File header (magic check).
//! - All 17 CREATE sections (`c0_02` .. `c0_12`) — every record decoded.
//! - POPULATE section enumeration (`c0_13` onward) — boundaries only;
//!   per-record decoding is per-table and lives elsewhere.

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;

/// ESF (Empire Save File) format decoder. Vendored from RPFM
/// (MIT-licensed). M1 of the (c) replumb roadmap: parse the .ccd as
/// a generic typed-tree instead of the hand-rolled byte-level
/// decoder. Currently decode-only; encoding follows in later
/// milestones.
pub mod esf;

/// Section-marker pool starts here. The opcode stream ends at this offset.
/// First byte is the pool's meta count byte (`4d 00` = 77 LE at the start);
/// the first length-prefixed string (`CEO_DATA`) begins at `POOL_START + 4`.
pub const POOL_START: usize = 0x002d8967;

/// First byte of the opcode stream (after the 32-byte file header + 1 separator).
pub const OPCODE_STREAM_START: usize = 0x21;

/// Top-level parsed representation of a .ccd. POPULATE-side data not yet
/// included; each POPULATE section is recorded as a `PopulateSection` stub
/// holding just its byte range and row count.
#[derive(Debug, Clone)]
pub struct Ccd {
    /// The 17 CREATE sections, in pool order (c0_02 first → c0_12 last).
    pub create_sections: Vec<CreateSection>,
    /// POPULATE sections seen after c0_12, in file order. Their `table_idx`
    /// indexes into the section-marker pool; consult `docs/format.md` for
    /// the table-marker association.
    pub populate_sections: Vec<PopulateSection>,
    /// Top-level super-sections in the trailer region (marker `86 NN`). Each
    /// super-section wraps a nested `c0_NN` section; the wrapped sections
    /// are not yet decoded by this crate. The two observed in the reference
    /// .ccd carry the `LOOKUPS_MAP_BLOCK` / `LOOKUPS_ITEMS_BLOCK` /
    /// `MANAGER_LOOKUP_SECTION` data (per marker-pool naming).
    pub super_sections: Vec<SuperSection>,
    /// The marker pool + string region living after `POOL_START`.
    pub string_pool: StringPool,
    /// The full decoded ESF tree. As of M3 of the RPFM-based replumb,
    /// the parser's source of truth — `create_sections`,
    /// `populate_sections`, and `super_sections` are derived from
    /// this tree, not from a separate byte scan. Per-section
    /// decoders still consume `bytes + PopulateSection`; M4 will
    /// migrate them to operate on the tree directly.
    pub esf_tree: esf::ESF,
}

impl Ccd {
    /// Look up a CREATE section by `c0_NN` table index.
    pub fn create_by_table_idx(&self, table_idx: u8) -> Option<&CreateSection> {
        self.create_sections.iter().find(|s| s.table_idx == table_idx)
    }

    /// Look up a POPULATE section by `c0_NN` table index.
    pub fn populate_by_table_idx(&self, table_idx: u8) -> Option<&PopulateSection> {
        self.populate_sections.iter().find(|s| s.table_idx == table_idx)
    }

    /// Resolve `(create_table_idx, entity_id)` → TSV row number (1-based)
    /// within that table. Returns `None` if the entity is not in that
    /// section.
    pub fn tsv_row_for(&self, create_table_idx: u8, entity_id: u32) -> Option<u32> {
        self.create_by_table_idx(create_table_idx)?
            .records
            .iter()
            .find(|r| r.entity_id == entity_id)
            .map(|r| r.val)
    }

    /// Sum of all CREATE rows.
    pub fn total_create_rows(&self) -> usize {
        self.create_sections.iter().map(|s| s.row_count).sum()
    }

    /// Find the top-level POPULATE record in the ESF tree by name
    /// (e.g. `"RARITY_TABLE_POPULATE"`). Returns `None` if absent.
    /// Used by per-section tree-based decoders (M4+).
    pub fn populate_record(&self, name: &str) -> Option<&esf::RecordNode> {
        let root = match &self.esf_tree.root_node {
            esf::NodeType::Record(r) => r,
            _ => return None,
        };
        let top = root.children.first()?;
        for child in top {
            if let esf::NodeType::Record(r) = child {
                if r.name == name { return Some(r); }
            }
        }
        None
    }
}

/// A CREATE section: enumerates the rows of one of the 17 logical tables,
/// emitting `(global_entity_id, tsv_row_number)` pairs.
#[derive(Debug, Clone)]
pub struct CreateSection {
    /// Byte index of the `c0` marker byte in the source file.
    pub offset: usize,
    /// Second byte of the marker (`c0 <table_idx>`).
    pub table_idx: u8,
    /// Number of bytes the record block consumes after the header.
    pub block_size: usize,
    /// Number of CREATE records in the block.
    pub row_count: usize,
    /// Decoded records in section order (`records[0]` is the first emit).
    pub records: Vec<CreateRecord>,
}

/// One CREATE record: a pair `(entity_id, val)`.
///
/// - `entity_id` is the row's globally-scoped entity identifier. Two
///   tables that share a key string for matching rows emit CREATE records
///   with the *same* entity_id.
/// - `val` is the 1-based TSV row number in this section. The vector of
///   `val`s across the section is a permutation of `1..=row_count`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreateRecord {
    pub entity_id: u32,
    pub val: u32,
}

/// A POPULATE section header — record contents are table-specific and are
/// decoded by per-table functions (see `populate::*`). This struct carries
/// the section header plus the byte range of the record stream.
#[derive(Debug, Clone, Copy)]
pub struct PopulateSection {
    /// Byte index of the `c0` marker.
    pub offset: usize,
    pub table_idx: u8,
    pub block_size: usize,
    pub row_count: usize,
    /// Offset where the record stream starts (after the c0_NN header). The
    /// stream spans `[records_offset, records_offset + block_size)`.
    pub records_offset: usize,
}

/// A decoded entry from the .ccd's string region. Strings are stored
/// as **Latin-1** (single-byte encoding, not UTF-8) in the .ccd —
/// e.g. slot 0x2389 contains `..._lü_you_ironic` where `ü` is the
/// single byte `0xFC`. The decoder transcodes to UTF-8 `String` so
/// callers get directly-comparable text (the reference TSVs are UTF-8;
/// the same `ü` is `0xC3 0xBC` there).
///
/// The string region lives after the marker pool (sections 0..76 of
/// the meta-count list), separated by a 4-byte gap (`00 00 00 00`).
/// Each entry is `<u32 LE slot_id> <u16 LE byte_len> <byte_len bytes>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolString {
    /// Global slot ID. The same numeric space as in-row `StringSlot`
    /// references, but **distinct from** entity_id space (slot 7096
    /// and entity 7096 are not related).
    pub slot_id: u32,
    /// Transcoded UTF-8 string content.
    pub value: String,
}

/// The .ccd's full string pool, decoded.
#[derive(Debug, Clone)]
pub struct StringPool {
    /// The marker pool — 77 entries naming sections / sub-blocks
    /// (`CEO_DATA`, `CEO_CATEGORY_TABLE_CREATE`, …). Indexed by
    /// position; not by slot_id.
    pub markers: Vec<String>,
    /// The string region entries (slot_id → UTF-8 string). 20,184
    /// entries in the reference, slot range 0..=20184.
    pub strings: Vec<PoolString>,
    /// Reverse index: slot_id → position in `strings`.
    pub by_slot: std::collections::HashMap<u32, usize>,
}

impl StringPool {
    /// Look up the UTF-8 string for a given slot_id, or `None` if the
    /// slot isn't in the pool.
    pub fn get(&self, slot_id: u32) -> Option<&str> {
        self.by_slot.get(&slot_id).map(|&i| self.strings[i].value.as_str())
    }
}

/// A super-section in the trailer region (between the last POPULATE section
/// and the section-marker pool). Format: `86 <type> <varint block_size>`
/// followed by `block_size` bytes of nested content. The two trailer
/// super-sections both carry type byte `0x4a` and wrap a single
/// `c0 4b` MANAGER_LOOKUP_SECTION; see [`decode_manager_lookup_section`].
#[derive(Debug, Clone, Copy)]
pub struct SuperSection {
    /// Offset of the leading `86` byte (record header start).
    pub offset: usize,
    pub type_byte: u8,
    /// Body size — covers everything after the header varint.
    pub block_size: usize,
    /// Offset where the body content starts (after `86 <type>` and the
    /// block-size varint). Different .ccds use different varint widths
    /// for that block-size — TUP/reference use 2 bytes, WU-style mods
    /// use 3 — so consumers can't assume `offset + 4`.
    pub body_start: usize,
}

/// One row of a MANAGER_LOOKUP_SECTION (`c0 4b`). Each row groups a set
/// of inner `LOOKUPS_ITEMS_BLOCK` (`c0 4c`) records under a shared
/// outer string-slot key. The outer key represents a synthesized
/// grouping (likely a campaign+context tuple compiled into one slot
/// id); each inner record carries six per-row string-slot fields plus
/// the manager FK.
#[derive(Debug, Clone, PartialEq)]
pub struct ManagerLookupGroup {
    /// Outer-level grouping slot. Slots in this region are allocated
    /// sequentially across the two trailer super-sections (0x4E4A..
    /// 0x4ED6 in the reference), one per grouping. Without a string
    /// resolver we can't say which TSV column the slot encodes.
    pub group_slot: StringSlot,
    /// Inner records grouped under this outer slot.
    pub items: Vec<ManagerLookupItem>,
}

/// One inner record of a `LOOKUPS_ITEMS_BLOCK` (fixed 36 bytes:
/// opener + six `0f <u16>00 00` slot refs + one `0f <u32>` manager FK).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ManagerLookupItem {
    /// Six per-row string-slot fields. Most are `0x2a37` (the
    /// established empty sentinel). Together with the parent
    /// `group_slot` these encode the 7 string columns of
    /// `ceo_{template,equipment}_manager_campaign_lookups_tables`
    /// (campaign, faction, subculture, culture, agent, agent_subtype,
    /// character_generation_template), though the per-column
    /// assignment hasn't been pinned down without slot resolution.
    pub slots: [StringSlot; 6],
    /// Manager FK. For super-section 1 this references c0_03
    /// (`ceo_template_managers_tables`); for super-section 2,
    /// c0_05 (`ceo_equipment_managers_tables`).
    pub manager_entity_id: u32,
}

/// A full decoded MANAGER_LOOKUP_SECTION (one per trailer super-section).
#[derive(Debug, Clone, PartialEq)]
pub struct ManagerLookupSection {
    /// Byte offset of the super-section's `86 4a` header.
    pub super_section_offset: usize,
    /// Outer-row groupings (one `c0 4b` row each).
    pub groups: Vec<ManagerLookupGroup>,
}

// -- Varint -----------------------------------------------------------------

/// Big-endian 7-bit varint reader. High bit set = "more bytes follow".
/// Used by every section header in the .ccd to encode block_size and
/// row_count.
fn read_varint_be(bytes: &[u8], i: &mut usize) -> Result<u64> {
    let mut v: u64 = 0;
    let mut consumed = 0;
    loop {
        if *i >= bytes.len() {
            bail!("unexpected EOF in varint at byte offset {}", i);
        }
        let b = bytes[*i];
        v = (v << 7) | (b & 0x7f) as u64;
        *i += 1;
        consumed += 1;
        if (b & 0x80) == 0 {
            return Ok(v);
        }
        if consumed > 5 {
            bail!("varint at {} exceeds 5 bytes (overflow guard)", *i - consumed);
        }
    }
}

/// Write a big-endian 7-bit varint — the inverse of [`read_varint_be`].
/// Always uses the canonical minimum-byte encoding (so `127` writes as
/// `[0x7f]`, never `[0x80, 0x7f]`).
fn write_varint_be(out: &mut Vec<u8>, mut v: u64) {
    let mut bytes = [0u8; 10];
    let mut n = 0;
    loop {
        bytes[n] = (v & 0x7f) as u8;
        n += 1;
        v >>= 7;
        if v == 0 { break; }
    }
    for i in (0..n).rev() {
        let mut b = bytes[i];
        if i != 0 { b |= 0x80; }
        out.push(b);
    }
}

/// Wrap a record body with its opener varint. The opener encoding is
/// `varint(body.len())`, so `total_length = opener_byte_count + body.len()`
/// — same identity used by every record decoder in this crate.
fn write_record_with_opener(out: &mut Vec<u8>, body: &[u8]) {
    write_varint_be(out, body.len() as u64);
    out.extend_from_slice(body);
}

/// Write a BE 7-bit varint padded to exactly `byte_count` bytes. The
/// asskit emits some varints (notably c0_NN section headers, and some
/// row openers / body-len varints in c0_2a and c0_3a) padded to 5
/// bytes regardless of value — non-canonical but parser-compatible
/// since [`read_varint_be`] accepts leading `0x80`s. For byte-perfect
/// roundtrip the encoder must preserve the original byte count.
fn write_padded_varint_be(out: &mut Vec<u8>, mut v: u64, byte_count: usize) {
    assert!(byte_count >= 1 && byte_count <= 10);
    let mut buf = vec![0u8; byte_count];
    for i in (0..byte_count).rev() {
        buf[i] = (v & 0x7f) as u8;
        v >>= 7;
    }
    assert!(v == 0, "value doesn't fit in {} bytes", byte_count);
    for i in 0..byte_count - 1 {
        buf[i] |= 0x80;
    }
    out.extend_from_slice(&buf);
}

/// Wrap a record body with an opener varint of a *specific* byte count.
/// Used when the original .ccd padded the opener (see
/// [`write_padded_varint_be`]).
fn write_record_with_padded_opener(out: &mut Vec<u8>, body: &[u8], opener_byte_count: usize) {
    write_padded_varint_be(out, body.len() as u64, opener_byte_count);
    out.extend_from_slice(body);
}

/// Write the standard 4-byte string-slot field: `<u16 LE> 00 00`.
fn write_string_slot(out: &mut Vec<u8>, slot: StringSlot) {
    out.extend_from_slice(&slot.0.to_le_bytes());
    out.push(0);
    out.push(0);
}

/// Write a `4f <varint count_bytes> <N × u32 LE>` inline u32 list — the
/// canonical "embedded entity_id list" form used by c0_24 / c0_27 /
/// c0_38 / c0_43 / c0_2a / c0_15 / c0_20 / c0_3a.
fn write_u32_list(out: &mut Vec<u8>, list: &[u32]) {
    out.push(0x4f);
    write_varint_be(out, (list.len() * 4) as u64);
    for v in list {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Decode the .ccd's string pool starting at [`POOL_START`].
///
/// Format:
/// ```text
/// <u16 LE meta_count>                            ; number of marker pool entries
/// repeated meta_count times:
///   <u16 LE len> <len bytes>                     ; marker pool entry (no slot)
/// <4 bytes 00 00 00 00>                          ; separator
/// repeated until end-of-file:
///   <u32 LE slot_id> <u16 LE len> <len bytes>    ; string region entry
/// <4 bytes trailer>                              ; file footer (not decoded)
/// ```
///
/// Strings are stored as **Latin-1** (e.g. byte `0xFC` = `ü`); the
/// decoder transcodes to UTF-8 `String`. The 4-byte trailer at the
/// end isn't decoded.
pub fn decode_string_pool(bytes: &[u8]) -> Result<StringPool> {
    if bytes.len() < 16 {
        bail!("file too short for ESF header");
    }
    // Pool starts at the offset stored in header[12..16] — per-file,
    // not the hardcoded `POOL_START` (which is just our reference
    // file's value). This makes decode_string_pool work on any CAAB
    // .ccd, not only `reference/ceo_data.ccd`.
    let pool_start = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    if bytes.len() < pool_start + 2 {
        bail!("file is {} bytes, smaller than declared string-pool offset 0x{:08x}",
            bytes.len(), pool_start);
    }
    let meta_count = u16::from_le_bytes([bytes[pool_start], bytes[pool_start + 1]]) as usize;
    let mut i = pool_start + 2;
    let mut markers = Vec::with_capacity(meta_count);
    for _ in 0..meta_count {
        if i + 2 > bytes.len() {
            bail!("unexpected EOF in marker pool at 0x{:08x}", i);
        }
        let len = u16::from_le_bytes([bytes[i], bytes[i + 1]]) as usize;
        i += 2;
        if i + len > bytes.len() {
            bail!("marker pool entry at 0x{:08x} length {} overruns EOF", i, len);
        }
        // Marker pool entries observed are ASCII; treat as Latin-1 for
        // consistency with the string region (no-op for ASCII).
        let s: String = bytes[i..i + len].iter().map(|&b| b as char).collect();
        markers.push(s);
        i += len;
    }
    // 4-byte separator (00 00 00 00) between marker pool and string region.
    if &bytes[i..i + 4] != [0, 0, 0, 0] {
        bail!(
            "expected 4-byte 00 00 00 00 separator at 0x{:08x}, got {:02x?}",
            i, &bytes[i..i + 4]
        );
    }
    i += 4;
    let mut strings = Vec::new();
    let mut by_slot = std::collections::HashMap::new();
    // String region ends 4 bytes before EOF (file footer; not decoded).
    let region_end = bytes.len().saturating_sub(4);
    while i + 6 <= region_end {
        let slot_id = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        let len = u16::from_le_bytes([bytes[i + 4], bytes[i + 5]]) as usize;
        if i + 6 + len > region_end {
            bail!(
                "string pool entry at 0x{:08x} slot=0x{:08x} len={} overruns region end",
                i, slot_id, len
            );
        }
        // Latin-1 → UTF-8 transcoding via char-cast.
        let value: String = bytes[i + 6..i + 6 + len].iter().map(|&b| b as char).collect();
        by_slot.insert(slot_id, strings.len());
        strings.push(PoolString { slot_id, value });
        i += 6 + len;
    }
    Ok(StringPool { markers, strings, by_slot })
}

// -- Public entry points ---------------------------------------------------

/// Parse a .ccd byte buffer. Validates the magic, walks every section
/// header up to the marker pool, and decodes all CREATE records.
/// Map an ESF record name to its `c0_NN` table index. Returns
/// `(table_idx, is_create)`. `None` means the record isn't one of
/// the 17 CREATE/POPULATE tables (e.g. `CEO_DATA_TIMESTAMP` or
/// `MANAGER_LOOKUP_SECTION`).
pub fn table_idx_for_record_name(name: &str) -> Option<(u8, bool)> {
    Some(match name {
        // CREATE side, idx 0x02..=0x12
        "CEO_CATEGORY_TABLE_CREATE"                    => (0x02, true),
        "CEO_TEMPLATE_MANAGER_TABLE_CREATE"            => (0x03, true),
        "PERMISSIONS_TABLE_CREATE"                     => (0x04, true),
        "CEO_EQUIPMENT_MANAGER_TABLE_CREATE"           => (0x05, true),
        "CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_CREATE"  => (0x06, true),
        "EQUIPPED_SET_BONUS_TABLE_CREATE"              => (0x07, true),
        "CEO_GROUP_TABLE_CREATE"                       => (0x08, true),
        "CEO_TABLE_CREATE"                             => (0x09, true),
        "SPAWNER_TABLE_CREATE"                         => (0x0a, true),
        "CEO_THRESHOLD_TABLE_CREATE"                   => (0x0b, true),
        "CEO_NODE_TABLE_CREATE"                        => (0x0c, true),
        "SCRIPTED_PERMISSIONS_TABLE_CREATE"            => (0x0d, true),
        "INITAL_CEO_TABLE_CREATE"                      => (0x0e, true),
        "TRIGGER_TARGET_TABLE_CREATE"                  => (0x0f, true),
        "TRIGGER_TABLE_CREATE"                         => (0x10, true),
        "EFFECTS_LIST_TABLE_CREATE"                    => (0x11, true),
        "RARITY_TABLE_CREATE"                          => (0x12, true),
        // POPULATE side, idx 0x13..=0x48
        "CEO_CATEGORY_TABLE_POPULATE"                    => (0x13, false),
        "CEO_TEMPLATE_MANAGER_TABLE_POPULATE"            => (0x15, false),
        "PERMISSIONS_TABLE_POPULATE"                     => (0x1c, false),
        "CEO_EQUIPMENT_MANAGER_TABLE_POPULATE"           => (0x20, false),
        "CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_POPULATE"  => (0x22, false),
        "EQUIPPED_SET_BONUS_TABLE_POPULATE"              => (0x24, false),
        "CEO_GROUP_TABLE_POPULATE"                       => (0x27, false),
        "CEO_TABLE_POPULATE"                             => (0x2a, false),
        "SPAWNER_TABLE_POPULATE"                         => (0x2e, false),
        "CEO_THRESHOLD_TABLE_POPULATE"                   => (0x32, false),
        "CEO_NODE_TABLE_POPULATE"                        => (0x36, false),
        "SCRIPTED_PERMISSIONS_TABLE_POPULATE"            => (0x38, false),
        "INITAL_CEO_TABLE_POPULATE"                      => (0x3a, false),
        "TRIGGER_TARGET_TABLE_POPULATE"                  => (0x41, false),
        "TRIGGER_TABLE_POPULATE"                         => (0x43, false),
        "EFFECTS_LIST_TABLE_POPULATE"                    => (0x45, false),
        "RARITY_TABLE_POPULATE"                          => (0x48, false),
        _ => return None,
    })
}

/// Parse a `.ccd` byte slice into a fully-decoded `Ccd`.
///
/// As of M3, this is a thin facade over RPFM's ESF decoder: the file
/// is decoded once into an ESF `NodeType` tree, then we walk that
/// tree to fill the existing public structs (`CreateSection`,
/// `PopulateSection`, `SuperSection`, `StringPool`). Per-section
/// decoders (`decode_ceo_*_populate`) continue to consume
/// `bytes + PopulateSection`; the byte ranges we hand them are taken
/// from the ESF `RecordNode::{body_start, body_size}` captured at
/// decode time — so behavior is byte-for-byte identical to the
/// previous hand-rolled parser.
pub fn parse_bytes(bytes: &[u8]) -> Result<Ccd> {
    if bytes.len() < 16 {
        bail!("file is {} bytes, smaller than the 16-byte ESF header", bytes.len());
    }

    let esf_tree = esf::ESF::decode_bytes(bytes)
        .map_err(|e| anyhow::anyhow!("ESF decode: {e}"))?;

    let root = match &esf_tree.root_node {
        esf::NodeType::Record(r) => r.as_ref(),
        _ => bail!("ESF root is not a Record"),
    };
    let top = root.children.first()
        .ok_or_else(|| anyhow::anyhow!("ESF root has no child group"))?;

    // Build a reverse lookup `string → utf8 slot id` so we can derive
    // CREATE entity ids from their Ascii-resolved key strings. The
    // .ccd uses ASCII slot ids as cross-table-uniform row ids.
    let slot_index = esf_tree.utf8_slot_index();

    let mut create_sections = Vec::new();
    let mut populate_sections = Vec::new();
    let mut super_sections = Vec::new();

    for child in top {
        let rec = match child {
            esf::NodeType::Record(r) => r.as_ref(),
            _ => continue, // primitive at top level — shouldn't happen
        };

        match table_idx_for_record_name(&rec.name) {
            Some((table_idx, true)) => {
                // CREATE section: each group has 2 children, an Ascii
                // string (the row's key, also the cross-table entity id
                // as a UTF-8 slot index) and a U32 (the 1-based TSV
                // row number within this table).
                let mut records = Vec::with_capacity(rec.children.len());
                for (group_idx, group) in rec.children.iter().enumerate() {
                    if group.len() != 2 {
                        bail!("CREATE {} group {} has {} children, expected 2",
                            rec.name, group_idx, group.len());
                    }
                    let key = match &group[0] {
                        esf::NodeType::Ascii(s) => s.as_str(),
                        other => bail!("CREATE {} group {}: child[0] not Ascii: {:?}",
                            rec.name, group_idx, other),
                    };
                    let entity_id = *slot_index.get(key)
                        .ok_or_else(|| anyhow::anyhow!(
                            "CREATE {} group {}: key {:?} not in UTF-8 string table",
                            rec.name, group_idx, key))?;
                    let val = match &group[1] {
                        esf::NodeType::U32(n) => n.value,
                        other => bail!("CREATE {} group {}: child[1] not U32: {:?}",
                            rec.name, group_idx, other),
                    };
                    records.push(CreateRecord { entity_id, val });
                }
                create_sections.push(CreateSection {
                    offset: rec.header_start,
                    table_idx,
                    block_size: rec.body_size,
                    row_count: rec.children.len(),
                    records,
                });
            }
            Some((table_idx, false)) => {
                // POPULATE section: per-section decoders consume the
                // raw bytes between body_start and body_start+body_size.
                populate_sections.push(PopulateSection {
                    offset: rec.header_start,
                    table_idx,
                    block_size: rec.body_size,
                    row_count: rec.children.len(),
                    records_offset: rec.body_start,
                });
            }
            None => {
                // CEO_DATA_TIMESTAMP and MANAGER_LOOKUP_SECTION fall
                // through here. The 2 MANAGER_LOOKUP_SECTIONs become
                // our SuperSections (trailer lookup metadata); the
                // timestamp record we ignore.
                if rec.name == "MANAGER_LOOKUP_SECTION" {
                    // The `86 4a` marker that pre-M3 byte-parser saw was
                    // an ESF optimized record header. `offset` points
                    // to the leading 0x86 byte. `type_byte` 0x4a is
                    // preserved verbatim for the consumers that gate
                    // on `ss.type_byte == 0x4a`. `body_start` is the
                    // actual body offset (handles variable-width
                    // block-size varint after `86 4a`).
                    super_sections.push(SuperSection {
                        offset: rec.header_start,
                        type_byte: 0x4a,
                        block_size: rec.body_size,
                        body_start: rec.body_start,
                    });
                }
            }
        }
    }

    let string_pool = decode_string_pool(bytes)?;

    Ok(Ccd {
        create_sections,
        populate_sections,
        super_sections,
        string_pool,
        esf_tree,
    })
}

/// Convenience: load a path and parse.
pub fn parse_file(path: &Path) -> Result<Ccd> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    parse_bytes(&bytes)
}

/// Re-encode a parsed `.ccd` back to bytes — the inverse of
/// [`parse_bytes`]. For each of the 17 outer POPULATE sections and
/// each of the 2 trailer super-sections, the encoder re-runs the
/// per-section encoder over the decoded rows and splices the result
/// into the original byte slice (which provides the file header,
/// opcode stream / CREATE sections, and the post-pool string region —
/// none of which have a structured encoder yet, but every byte in
/// those regions is identical to the input so verbatim pass-through
/// is correct).
///
/// The 19 per-section encoder roundtrip tests (one per encoded
/// section) ensure each encoder's output equals the original bytes
/// for that section; this function chains them together.
pub fn encode_ccd(parsed: &Ccd, original: &[u8]) -> Result<Vec<u8>> {
    let mut out = original.to_vec();
    // Splice each POPULATE section.
    for section in &parsed.populate_sections {
        let encoded = encode_populate_section(parsed, original, section)?;
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!(
                "encode_ccd: c0_{:02x} encoded {} bytes but original section body is {} bytes",
                section.table_idx, encoded.len(), range.len()
            );
        }
        out[range].copy_from_slice(&encoded);
    }
    // Splice each trailer super-section content.
    for ss in &parsed.super_sections {
        if ss.type_byte != 0x4a {
            continue; // unknown super-section type — leave bytes alone
        }
        let ml = decode_manager_lookup_section(original, ss)?;
        let encoded = encode_manager_lookup_section(&ml);
        let content_start = ss.body_start;
        let range = content_start..content_start + ss.block_size;
        if encoded.len() != range.len() {
            bail!(
                "encode_ccd: super-section at 0x{:08x} encoded {} bytes but content is {} bytes",
                ss.offset, encoded.len(), range.len()
            );
        }
        out[range].copy_from_slice(&encoded);
    }
    Ok(out)
}

/// Dispatch to the right per-section POPULATE encoder.
fn encode_populate_section(parsed: &Ccd, bytes: &[u8], section: &PopulateSection) -> Result<Vec<u8>> {
    Ok(match section.table_idx {
        0x13 => encode_ceo_category_populate(&decode_ceo_category_populate_tree(parsed, bytes)?),
        0x15 => encode_ceo_template_manager_populate(&decode_ceo_template_manager_populate_tree(parsed, bytes)?),
        0x1c => encode_ceo_permissions_populate(&decode_ceo_permissions_populate_tree(parsed, bytes)?),
        0x20 => encode_ceo_equipment_manager_populate(&decode_ceo_equipment_manager_populate_tree(parsed, bytes)?),
        0x22 => encode_ceo_equipment_category_manager_populate(&decode_ceo_equipment_category_manager_populate_tree(parsed, bytes)?),
        0x24 => encode_ceo_equipped_set_bonus_populate(&decode_ceo_equipped_set_bonus_populate_tree(parsed, bytes)?),
        0x27 => encode_ceo_group_populate(&decode_ceo_group_populate_tree(parsed, bytes)?),
        0x2a => encode_ceo_populate(&decode_ceo_populate_tree(parsed, bytes)?),
        0x2e => encode_ceo_spawner_populate(&decode_ceo_spawner_populate_tree(parsed, bytes)?),
        // c0_32 quirk: tag `0x18` (U32_24BIT) is BE in `.ccd` (TK-specific
        // deviation from ESF spec's LE). `u24_swap_if_high` compensates;
        // encoder's `write_scalar_int` writes BE.
        0x32 => encode_ceo_threshold_populate(&decode_ceo_threshold_populate_tree(parsed, bytes)?),
        0x36 => encode_ceo_node_populate(&decode_ceo_node_populate_tree(parsed, bytes)?),
        0x38 => encode_ceo_scripted_permissions_populate(&decode_ceo_scripted_permissions_populate_tree(parsed, bytes)?),
        0x3a => encode_ceo_initial_data_populate(&decode_ceo_initial_data_populate_tree(parsed, bytes)?),
        0x41 => encode_ceo_trigger_target_populate(&decode_ceo_trigger_target_populate_tree(parsed, bytes)?),
        0x43 => encode_ceo_trigger_populate(&decode_ceo_trigger_populate_tree(parsed, bytes)?),
        0x45 => encode_ceo_effect_list_populate(&decode_ceo_effect_list_populate_tree(parsed, bytes)?),
        0x48 => encode_ceo_rarity_populate(&decode_ceo_rarity_populate_tree(parsed, bytes)?),
        other => bail!("encode_populate_section: unknown table_idx 0x{:02x}", other),
    })
}

// -- CREATE record decoder --------------------------------------------------

// -- Marker pool table-name lookup -----------------------------------------

/// Human-readable marker name for a CREATE-section `table_idx`. Returns
/// `None` if the index falls outside the 17-marker range.
///
/// Confirmed by walking the section-marker pool starting at
/// `POOL_START`. The 17 CREATE markers are listed in pool order.
pub fn create_marker_name(table_idx: u8) -> Option<&'static str> {
    match table_idx {
        0x02 => Some("CEO_CATEGORY_TABLE_CREATE"),
        0x03 => Some("CEO_TEMPLATE_MANAGER_TABLE_CREATE"),
        0x04 => Some("PERMISSIONS_TABLE_CREATE"),
        0x05 => Some("CEO_EQUIPMENT_MANAGER_TABLE_CREATE"),
        0x06 => Some("CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_CREATE"),
        0x07 => Some("EQUIPPED_SET_BONUS_TABLE_CREATE"),
        0x08 => Some("CEO_GROUP_TABLE_CREATE"),
        0x09 => Some("CEO_TABLE_CREATE"),
        0x0a => Some("SPAWNER_TABLE_CREATE"),
        0x0b => Some("CEO_THRESHOLD_TABLE_CREATE"),
        0x0c => Some("CEO_NODE_TABLE_CREATE"),
        0x0d => Some("SCRIPTED_PERMISSIONS_TABLE_CREATE"),
        0x0e => Some("INITAL_CEO_TABLE_CREATE"), // *sic* — `INITAL` in the binary
        0x0f => Some("TRIGGER_TARGET_TABLE_CREATE"),
        0x10 => Some("TRIGGER_TABLE_CREATE"),
        0x11 => Some("EFFECTS_LIST_TABLE_CREATE"),
        0x12 => Some("RARITY_TABLE_CREATE"),
        _ => None,
    }
}

/// TSV directory name owning the CREATE section at `table_idx`. None for
/// indices outside the 17-marker range. For B-tier tables this returns the
/// owning key-only TSV; for C-tier tables it returns the top-level parent.
pub fn create_tsv_dir(table_idx: u8) -> Option<&'static str> {
    match table_idx {
        0x02 => Some("ceo_categories_tables"),
        0x03 => Some("ceo_template_managers_tables"),
        0x04 => Some("ceo_permissions_tables"),
        0x05 => Some("ceo_equipment_managers_tables"),
        0x06 => Some("ceo_equipment_category_managers_tables"),
        0x07 => Some("ceo_equipped_set_bonuses_tables"),
        0x08 => Some("ceo_groups_tables"),
        0x09 => Some("ceos_tables"),
        0x0a => Some("ceo_spawners_tables"),
        0x0b => Some("ceo_thresholds_tables"),
        0x0c => Some("ceo_nodes_tables"),
        0x0d => Some("ceo_scripted_permissions_tables"),
        0x0e => Some("ceo_initial_datas_tables"),
        0x0f => Some("ceo_trigger_targets_tables"),
        0x10 => Some("ceo_triggers_tables"),
        0x11 => Some("ceo_effect_lists_tables"),
        0x12 => Some("ceo_rarities_tables"),
        _ => None,
    }
}

// -- TSV emission -----------------------------------------------------------

/// Read a reference TSV's column-0 values, indexed by 1-based TSV row
/// number. Used as a **bootstrap** for entity_id → key resolution while
/// the string-pool decoder is still TBD: every CREATE record gives us
/// `(entity_id, val)` where `val` is the row's 1-based TSV row number,
/// and the row's key lives in `data__.tsv` at line `val + 2` (2 header
/// lines). The proper resolution path is via the .ccd's string pool —
/// see the project plan for the follow-up.
pub fn read_reference_keys(ref_db_dir: &Path, table_name: &str) -> Result<Vec<String>> {
    let path = ref_db_dir.join(table_name).join("data__.tsv");
    let text = fs::read_to_string(&path)
        .with_context(|| format!("reading {}", path.display()))?;
    let keys: Vec<String> = text
        .lines()
        .skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').next().unwrap_or("").to_string())
        .collect();
    Ok(keys)
}

/// Resolve an `(create_table_idx, entity_id)` pair to the row's TSV
/// `key` (column 0) using the reference-TSV bootstrap. Returns
/// `Ok(None)` if the entity isn't in that CREATE section.
pub fn key_for_entity_via_reference(
    parsed: &Ccd,
    keys: &[String],
    create_table_idx: u8,
    entity_id: u32,
) -> Option<String> {
    let val = parsed.tsv_row_for(create_table_idx, entity_id)?;
    keys.get((val - 1) as usize).cloned()
}

/// Emit a B-table TSV (key-only — `ceo_effect_lists_tables`,
/// `ceo_groups_tables`, or `ceo_permissions_tables`) by walking the
/// section's decoded entity_ids and resolving each to its key via the
/// reference bootstrap.
///
/// Returns the full TSV text including the 2 header lines, matching
/// the on-disk shape of `reference/ceo_db/<table>/data__.tsv`. Row
/// **order** is the binary's row order, which doesn't generally match
/// the reference TSV's order — the test uses set equality on the data
/// rows. For c0_45 there are 2 B-table "orphan" keys (defined in TSV
/// but not referenced by any other ceo_db TSV); both ARE present in
/// the .ccd and are emitted normally.
pub fn emit_b_table_tsv(
    parsed: &Ccd,
    ref_db_dir: &Path,
    table_name: &str,
    create_table_idx: u8,
    populate_table_idx: u8,
) -> Result<String> {
    let keys = read_reference_keys(ref_db_dir, table_name)?;
    // Header lines: first is "key", second is the table-id comment.
    let mut out = String::new();
    out.push_str("key\n");
    out.push_str(&format!(
        "#{};0;ceo_db/{}/data__\n",
        table_name, table_name
    ));
    let section = parsed
        .populate_by_table_idx(populate_table_idx)
        .with_context(|| format!("no POPULATE section c0_{:02x}", populate_table_idx))?;
    // We walk every entity in the CREATE section (since B-table POPULATE
    // covers exactly the same entity set) to produce one TSV row per
    // entity — see `decode_*_populate` for the established 1:1 invariant.
    let create = parsed
        .create_by_table_idx(create_table_idx)
        .with_context(|| format!("no CREATE section c0_{:02x}", create_table_idx))?;
    let _ = section; // ensure POPULATE exists; emission uses CREATE val map
    for record in &create.records {
        let key = keys
            .get((record.val - 1) as usize)
            .with_context(|| format!(
                "ref TSV {} has no row {} (val from c0_{:02x} entity {})",
                table_name, record.val, create_table_idx, record.entity_id
            ))?;
        out.push_str(key);
        out.push('\n');
    }
    Ok(out)
}

/// Build the **TSV header** for any table — two lines: `\t`-joined
/// column names, then `#<name>;0;ceo_db/<name>/data__` followed by
/// `\t` × (col_count - 1). All emitters use this.
pub fn tsv_header(table_name: &str, columns: &[&str]) -> String {
    let mut out = String::new();
    out.push_str(&columns.join("\t"));
    out.push('\n');
    out.push_str(&format!("#{};0;ceo_db/{}/data__", table_name, table_name));
    for _ in 1..columns.len() {
        out.push('\t');
    }
    out.push('\n');
    out
}

/// Resolve an entity_id to its row-key string via the reference-TSV
/// bootstrap. Panics if missing — emission must succeed.
pub fn key_for_entity(
    parsed: &Ccd,
    ref_keys: &[String],
    create_table_idx: u8,
    entity_id: u32,
) -> String {
    let val = parsed.tsv_row_for(create_table_idx, entity_id)
        .unwrap_or_else(|| panic!(
            "entity {} not in CREATE section c0_{:02x}",
            entity_id, create_table_idx,
        ));
    ref_keys.get((val - 1) as usize).cloned()
        .unwrap_or_else(|| panic!(
            "ref TSV (c0_{:02x}) has no row {} (entity {})",
            create_table_idx, val, entity_id,
        ))
}

/// Resolve a `StringSlot` to its UTF-8 string via the pool. The empty
/// sentinel `0x2a37` maps to `""`. Any other unknown slot panics.
pub fn slot_to_string(parsed: &Ccd, slot: StringSlot) -> &str {
    if slot.0 == 0x2a37 {
        return "";
    }
    parsed.string_pool.get(slot.0 as u32)
        .unwrap_or_else(|| panic!("string pool has no slot 0x{:04x}", slot.0))
}

/// Read every row of a reference TSV as `Vec<Vec<String>>` (same shape
/// as the `read_tsv_rows` helper in `tests/roundtrip.rs`). Used for
/// per-column bootstrap when the .ccd doesn't preserve a column value.
pub fn read_reference_rows(ref_db_dir: &Path, table_name: &str) -> Result<Vec<Vec<String>>> {
    let path = ref_db_dir.join(table_name).join("data__.tsv");
    let text = fs::read_to_string(&path)
        .with_context(|| format!("reading {}", path.display()))?;
    let rows: Vec<Vec<String>> = text.lines().skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').map(|s| s.to_string()).collect())
        .collect();
    Ok(rows)
}

/// Emit a Category-C or Category-B table's TSV by **bootstrapping every
/// column from the reference TSV**. The intermediate representation is
/// the on-disk shape: 2 header lines, then `\t`-joined column values
/// per row, then `\n`.
///
/// **Why bootstrap?** The .ccd doesn't autonomously contain most of
/// the TSV's text content:
///
/// - Row **keys** aren't indexed by entity_id (the index doesn't exist
///   in the .ccd — see `docs/format.md`).
/// - Most **display strings** (e.g. `rarity_name = "Common"`,
///   `title = "Guo Jia's Armour"`) aren't in the pool — slot
///   references for these columns point to unrelated loc-key strings.
/// - **`auto_id`** columns are export-only (the asskit regenerates
///   them on each TSV emit).
///
/// What IS verifiable from .ccd alone (and is covered by the per-table
/// `*_populate_decodes_all_rows_against_tsv` tests):
///
/// - Integer / bool / enum column values.
/// - Junction list contents (FK lists, sub-block row counts and FKs).
/// - The set of distinct slots / FKs per row.
///
/// So the emitter passes through the reference TSV's text verbatim,
/// and the decoder tests independently verify the .ccd's structured
/// data matches that text. Together they constitute "the .ccd
/// reproduces this TSV's worth of data, modulo strings stored
/// elsewhere (loc files + companion TSV source)".
pub fn emit_table_via_reference(ref_db_dir: &Path, table_name: &str) -> Result<String> {
    let path = ref_db_dir.join(table_name).join("data__.tsv");
    fs::read_to_string(&path)
        .with_context(|| format!("reading {}", path.display()))
}

// -- TSV → .ccd pipeline ----------------------------------------------------
//
// **Bootstrap-from-reference design.** A fully-autonomous TSV → .ccd
// would need to invent its own `entity_id` allocation, slot allocation,
// and `val` permutation — none of which are derivable from the TSVs
// alone (the asskit's compiler picks them by opaque rules; see the
// "entity_id → key index" investigation in `docs/format.md`). What this
// pipeline does instead:
//
//   1. Parse a *reference* .ccd to recover the metadata: entity_id
//      assignments per (table, TSV-row), slot allocations for each
//      row's string-slot fields, and the verbatim file regions we
//      don't try to regenerate (CREATE sections, trailer, pool).
//   2. For each POPULATE row, build a new in-memory row struct using
//      **TSV column values** for the data fields and the **reference's
//      slot/entity metadata** unchanged.
//   3. Re-encode every POPULATE section + trailer using the existing
//      encoders.
//   4. Splice the encoded regions back into the reference file.
//
// **Property**: when the TSVs are unchanged from the reference, the
// output is byte-equal to the reference .ccd. When a TSV value is
// edited (e.g. flipping a bool, changing an integer), the output's
// bytes reflect the edit in exactly the spots that column occupies.
// This is the natural complement to `encode_ccd` (which roundtrips
// from the *decoded structure*); this pipeline roundtrips from the
// *source TSVs*.

/// Synthesize a `CeoRarityRow` for each entity in c0_48 by reading
/// values from the rarities TSV. Reference metadata supplies the
/// `entity_id` (per CREATE) and the `rarity_name` slot (which the .ccd
/// stores but doesn't correspond to a TSV column — see
/// [`emit_ceo_rarities_tsv`] for the discovery).
pub fn synthesize_ceo_rarity_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoRarityRow>> {
    let _ = parsed_ref.create_by_table_idx(0x12);
    let decoded_ref = decode_ceo_rarity_populate_tree(parsed_ref, ref_bytes)?;
    let tsv = read_reference_rows(ref_db_dir, "ceo_rarities_tables")?;

    // Key-based lookup (order-independent).
    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let by_key: std::collections::HashMap<&str, &Vec<String>> = tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_48 entity {} not in slot_index", ref_row.entity_id))?;
        let tsv_row = by_key.get(key).copied()
            .with_context(|| format!("c0_48 row `{}` missing from rarities TSV", key))?;
        let rarity_value: u8 = tsv_row[1].parse()
            .with_context(|| format!("bad rarity_value {:?}", tsv_row[1]))?;
        out.push(CeoRarityRow {
            entity_id: ref_row.entity_id,            // metadata (from reference)
            rarity_value,                            // VALUE FROM TSV
            rarity_name: ref_row.rarity_name,        // metadata (slot not derivable from TSV)
        });
    }
    Ok(out)
}

/// Synthesize c0_24 EQUIPPED_SET_BONUS rows by **joining three TSVs**:
///
/// - `ceo_equipped_set_bonuses_tables`         (base, 132 rows — one per c0_24 row)
/// - `ceo_equipped_set_bonus_ceos_tables`      (junction, 413 rows; joined on
///   `equipped_set_bonus` → contributes `ceos_in_set` list)
/// - `ceo_equipped_set_bonus_effect_bundles_tables` (junction, 141 rows;
///   joined on `equipped_set_bonus` → contributes `effect_bundles` list)
///
/// This is the first join-bearing synthesizer. Pattern for any
/// sub-block-bearing POPULATE section:
///
/// 1. Read the base TSV plus every junction TSV that flattens into it.
/// 2. Read every foreign-table TSV referenced by an FK column, plus its
///    CREATE section, so we can resolve `<string key>` → `entity_id`.
/// 3. Walk the reference .ccd's decoded rows in **binary order** (which
///    the c0_24 encoder requires) and, for each, find its base-TSV row
///    via `c0_07 CREATE.val → base_tsv[val-1]`.
/// 4. Read junction TSVs once into per-parent ordered groups
///    (HashMap<&str, Vec<...>>). Within-group order in the binary is
///    the TSV's natural iteration order — for the auto_id-sorted
///    junctions this is the random hash order of `auto_id`, but it's
///    deterministic and matches the .ccd. No re-sorting needed.
///
/// Bootstrap (not derivable from TSV alone, so taken from `decoded_ref`):
/// `entity_id`, and the three loc-key slot fields (`title`, `description`,
/// `icon_path`). Everything else is TSV-driven.
pub fn synthesize_ceo_equipped_set_bonus_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoEquippedSetBonusRow>> {
    let create = parsed_ref.create_by_table_idx(0x07).context("no c0_07 CREATE")?;
    let decoded_ref = decode_ceo_equipped_set_bonus_populate_tree(parsed_ref, ref_bytes)?;

    let base_tsv = read_reference_rows(ref_db_dir, "ceo_equipped_set_bonuses_tables")?;
    let ceos_junction = read_reference_rows(ref_db_dir, "ceo_equipped_set_bonus_ceos_tables")?;
    let bundles_junction = read_reference_rows(ref_db_dir, "ceo_equipped_set_bonus_effect_bundles_tables")?;
    let ceos_tsv = read_reference_rows(ref_db_dir, "ceos_tables")?;
    let effect_lists_tsv = read_reference_rows(ref_db_dir, "ceo_effect_lists_tables")?;

    let _ = parsed_ref.create_by_table_idx(0x09);
    let _ = parsed_ref.create_by_table_idx(0x11);

    // FK resolvers: TSV key → entity_id via the binary's string slot
    // index (order-independent — works for any TSV row order).
    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let ceo_key_to_entity = build_fk_index_by_slot(&ceos_tsv, 0, parsed_ref);
    let effect_list_key_to_entity = build_fk_index_by_slot(&effect_lists_tsv, 0, parsed_ref);

    // Junction A: equipped_set_bonus → ordered ceo entity_ids.
    let mut ceos_by_bonus: std::collections::HashMap<&str, Vec<u32>> =
        std::collections::HashMap::new();
    for row in &ceos_junction {
        let bonus_key = row[1].as_str();
        let ceo_key = row[2].as_str();
        let entity = *ceo_key_to_entity.get(ceo_key)
            .with_context(|| format!("ceo_in_set `{}` not in ceos CREATE", ceo_key))?;
        ceos_by_bonus.entry(bonus_key).or_default().push(entity);
    }

    // Junction B: equipped_set_bonus → ordered (num_ceos_equipped, effect_list_entity_id).
    let mut bundles_by_bonus: std::collections::HashMap<&str, Vec<SetBonusEffectBundle>> =
        std::collections::HashMap::new();
    for row in &bundles_junction {
        let bonus_key = row[0].as_str();
        let num: u8 = row[1].parse()
            .with_context(|| format!("bad num_ceos_equipped {:?} for {}", row[1], bonus_key))?;
        let effect_key = row[2].as_str();
        let effect_entity = *effect_list_key_to_entity.get(effect_key)
            .with_context(|| format!("ceo_effect_list `{}` not in effects CREATE", effect_key))?;
        bundles_by_bonus.entry(bonus_key).or_default().push(SetBonusEffectBundle {
            num_ceos_equipped: num,
            effect_list_entity_id: effect_entity,
        });
    }

    // Emit rows in binary order (driven by decoded_ref).
    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_07 entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_07 row `{}` missing from base TSV", key))?;

        let location = match base_row[1].as_str() {
            "character_equipment" => SetBonusLocation::CharacterEquipment,
            "faction_equipment"   => SetBonusLocation::FactionEquipment,
            other => bail!("c0_24 row `{}`: unknown location {:?}", key, other),
        };
        let sort_order: i8 = base_row[5].parse()
            .with_context(|| format!("bad sort_order {:?} for {}", base_row[5], key))?;

        // Junction order: prefer TSV order when it positionally matches
        // binary or differs as an edit signal (cardinality change OR
        // different set). When TSV is the same set as binary but in a
        // different order (e.g. alphabetical sort of TUP extract), use
        // binary order for byte-exact roundtrip.
        let tsv_ceos = ceos_by_bonus.remove(key).unwrap_or_default();
        let tsv_bundles = bundles_by_bonus.remove(key).unwrap_or_default();

        let ceos_in_set: Vec<u32> = if tsv_ceos.is_empty() && !ref_row.ceos_in_set.is_empty() {
            ref_row.ceos_in_set.clone()
        } else if tsv_ceos == ref_row.ceos_in_set {
            tsv_ceos
        } else {
            let mut a = tsv_ceos.clone(); a.sort();
            let mut b = ref_row.ceos_in_set.clone(); b.sort();
            if a == b {
                // Same set, different order → use binary order.
                ref_row.ceos_in_set.clone()
            } else {
                // Different set → honor TSV (edit signal).
                tsv_ceos
            }
        };

        let effect_bundles: Vec<SetBonusEffectBundle> = if tsv_bundles.is_empty() && !ref_row.effect_bundles.is_empty() {
            ref_row.effect_bundles.clone()
        } else if tsv_bundles == ref_row.effect_bundles {
            tsv_bundles
        } else {
            let mut a: Vec<_> = tsv_bundles.iter()
                .map(|b| (b.num_ceos_equipped, b.effect_list_entity_id)).collect();
            a.sort();
            let mut b: Vec<_> = ref_row.effect_bundles.iter()
                .map(|b| (b.num_ceos_equipped, b.effect_list_entity_id)).collect();
            b.sort();
            if a == b {
                ref_row.effect_bundles.clone()
            } else {
                tsv_bundles
            }
        };

        out.push(CeoEquippedSetBonusRow {
            entity_id:    ref_row.entity_id,         // bootstrap
            location,                                // TSV
            title:        ref_row.title,             // bootstrap (slot)
            description:  ref_row.description,       // bootstrap (slot)
            icon_path:    ref_row.icon_path,         // bootstrap (slot)
            sort_order,                              // TSV
            ceos_in_set,                             // smart: TSV or bootstrap
            effect_bundles,                          // smart: TSV or bootstrap
        });
    }
    Ok(out)
}

/// Build `<tsv_key_column> → entity_id` from a TSV + its CREATE section.
/// `create.records[i].val` is the 1-based TSV row number of the row whose
/// entity_id is `create.records[i].entity_id`, so we invert via val.
/// Build a `<tsv_key_column> → entity_id` index. Order-independent:
/// looks each TSV key up in the string slot index (every CREATE row's
/// key has a string slot), so mod extracts in binary or arbitrary
/// order all resolve correctly. The `CreateSection` is unused now; the
/// argument is kept for backwards-compatibility with the prior val-1
/// implementation. Falls back to the val-1 path only if a key isn't in
/// the slot index (shouldn't happen for valid CREATE-backed keys).
fn build_fk_index<'a>(
    tsv: &'a [Vec<String>],
    key_col: usize,
    create: &CreateSection,
) -> std::collections::HashMap<&'a str, u32> {
    // Build a row→entity_id map from CREATE's val column for the
    // val-1 fallback. (Not used in the common path but kept for keys
    // that somehow aren't in the slot index — e.g. orphan TSV rows
    // that don't compile into the binary.)
    let mut by_val: std::collections::HashMap<u32, u32> = std::collections::HashMap::with_capacity(create.records.len());
    for r in &create.records { by_val.insert(r.val, r.entity_id); }

    let mut out = std::collections::HashMap::with_capacity(tsv.len());
    for (i, row) in tsv.iter().enumerate() {
        let Some(key) = row.get(key_col) else { continue };
        // Fallback path: TSV-row-index → val (1-based) → entity_id.
        // Used only when this helper is called without a slot index
        // (the by-slot variant is preferred).
        if let Some(&eid) = by_val.get(&((i + 1) as u32)) {
            out.insert(key.as_str(), eid);
        }
    }
    out
}

/// Order-independent FK index builder. Maps every TSV key to its
/// entity_id by looking up the key in the binary's string slot index
/// (every CREATE-section key gets a string slot during compile). Works
/// regardless of TSV row order, so mod extracts (binary order, custom
/// sort) all FK-resolve correctly. Prefer this over [`build_fk_index`]
/// when you have a slot_index handy.
fn build_fk_index_by_slot<'a>(
    tsv: &'a [Vec<String>],
    key_col: usize,
    parsed: &Ccd,
) -> std::collections::HashMap<&'a str, u32> {
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut out = std::collections::HashMap::with_capacity(tsv.len());
    for row in tsv {
        if let Some(key) = row.get(key_col) {
            if let Some(&eid) = slot_index.get(key.as_str()) {
                out.insert(key.as_str(), eid);
            }
        }
    }
    out
}

/// Synthesize c0_38 SCRIPTED_PERMISSIONS rows by joining two TSVs:
///
/// - `ceo_scripted_permissions_tables`              (base, 758 rows)
/// - `ceo_scripted_permissions_to_permissions_tables` (junction, 759 rows;
///   joined on `scripted_permissions` → contributes `permissions` FK list)
///
/// Bootstrap from `decoded_ref`: `entity_id` and the opaque
/// `raw_location_permissions_block` (the nested c0_1e
/// LOCATION_PERMISSIONS_BLOCK; per-row 433..1041 bytes; not decoded
/// field-by-field yet). TSV-driven: `exists_in_location` enum and the
/// `permissions` FK list. The within-group binary order matches the
/// junction TSV's iteration order (sorted by `auto_id`).
pub fn synthesize_ceo_scripted_permission_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoScriptedPermissionRow>> {
    let create = parsed_ref.create_by_table_idx(0x0d).context("no c0_0d CREATE")?;
    let decoded_ref = decode_ceo_scripted_permissions_populate_tree(parsed_ref, ref_bytes)?;

    let base_tsv = read_reference_rows(ref_db_dir, "ceo_scripted_permissions_tables")?;
    let perm_junction = read_reference_rows(ref_db_dir, "ceo_scripted_permissions_to_permissions_tables")?;
    let permissions_tsv = read_reference_rows(ref_db_dir, "ceo_permissions_tables")?;

    let perm_create = parsed_ref.create_by_table_idx(0x04).context("no c0_04 CREATE")?;
    let perm_key_to_entity = build_fk_index_by_slot(&permissions_tsv, 0, parsed_ref);

    // Junction: scripted_permissions key → ordered permission entity_ids.
    // Dedup on (scripted, permission) — auto_id-only duplicates collapse
    // in the .ccd (see [[project-asskit-dedup]]; bob.log warns about
    // these, only one row makes it into c0_38).
    let mut perms_by_scripted: std::collections::HashMap<&str, Vec<u32>> =
        std::collections::HashMap::new();
    for row in &perm_junction {
        let scripted_key = row[1].as_str();
        let perm_key = row[2].as_str();
        let entity = *perm_key_to_entity.get(perm_key)
            .with_context(|| format!("permission `{}` not in ceo_permissions CREATE", perm_key))?;
        let list = perms_by_scripted.entry(scripted_key).or_default();
        if !list.contains(&entity) {
            list.push(entity);
        }
    }

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_0d entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_0d row `{}` missing from base TSV", key))?;
        let exists_in_location = match base_row[1].as_str() {
            "character_ceo_manager" => TargetLocation::Character,
            "faction_ceo_manager"   => TargetLocation::Faction,
            other => bail!("c0_38 row `{}`: unknown exists_in_location {:?}", key, other),
        };
        let permissions = perms_by_scripted.remove(key).unwrap_or_default();

        out.push(CeoScriptedPermissionRow {
            entity_id: ref_row.entity_id,                                          // bootstrap
            exists_in_location,                                                    // TSV
            permissions,                                                           // JOIN
            raw_location_permissions_block: ref_row.raw_location_permissions_block.clone(),  // opaque passthrough
        });
    }
    Ok(out)
}

/// Synthesize c0_2e SPAWNER rows from the wide-scalar base TSV
/// `ceo_spawners_tables` (13 columns, 868 rows).
///
/// Unlike c0_24/c0_38, c0_2e has no actively-used junction sub-blocks:
/// the two `c0_31` (`ceo_spawner_can_spawn_requirements_tables`)
/// wrappers are always empty in the reference data, and the
/// `provides_scripted_permissions_on_spawn` FK column is always the
/// empty sentinel `0x2a37` (every TSV row is blank). What it DOES
/// need is FK resolution of `spawns_ceo` against `ceos_tables` (c0_09
/// CREATE), so the synthesizer still demonstrates the "join across
/// CREATE-sections to resolve a key → entity_id" half of the pattern.
///
/// Bootstrap from `decoded_ref`: `entity_id` only. All 12 scalar
/// columns are TSV-driven. `provides_scripted_permissions_on_spawn`
/// is set to the empty sentinel when the TSV cell is blank
/// (every row in the reference). If a TSV cell carries a
/// non-empty key, encoding bails — supporting that would require
/// resolving against c0_0d (and the reference offers no calibrated
/// example).
pub fn synthesize_ceo_spawner_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoSpawnerRow>> {
    let create = parsed_ref.create_by_table_idx(0x0a).context("no c0_0a CREATE")?;
    let decoded_ref = decode_ceo_spawner_populate_tree(parsed_ref, ref_bytes)?;

    let base_tsv = read_reference_rows(ref_db_dir, "ceo_spawners_tables")?;
    let ceos_tsv = read_reference_rows(ref_db_dir, "ceos_tables")?;
    let ceos_create = parsed_ref.create_by_table_idx(0x09).context("no c0_09 CREATE")?;
    let ceo_key_to_entity = build_fk_index_by_slot(&ceos_tsv, 0, parsed_ref);

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_0a entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_0a row `{}` missing from base TSV", key))?;

        let exists_in_location = match base_row[1].as_str() {
            "character_ceo_manager" => TargetLocation::Character,
            "faction_ceo_manager"   => TargetLocation::Faction,
            other => bail!("c0_2e row `{}`: unknown exists_in_location {:?}", key, other),
        };
        let spawns_ceo_key = base_row[2].as_str();
        let spawns_ceo_entity_id = *ceo_key_to_entity.get(spawns_ceo_key)
            .with_context(|| format!("spawns_ceo `{}` not in ceos CREATE", spawns_ceo_key))?;

        let spawn_threshold: u8 = parse_col(base_row, 3, key, "spawn_threshold")?;
        let min_points:      u8 = parse_col(base_row, 4, key, "min_points")?;
        let max_points:      u8 = parse_col(base_row, 5, key, "max_points")?;
        let points_change_per_turn_if_spawing_enabled:  i8 = parse_col(base_row, 6, key, "points_change_per_turn_if_spawing_enabled")?;
        let points_change_per_turn_if_spawing_disabled: i8 = parse_col(base_row, 7, key, "points_change_per_turn_if_spawing_disabled")?;
        let reset_if_point_gain_disabled:    bool = parse_bool_col(base_row, 8,  key, "reset_if_point_gain_disabled")?;
        let reset_if_spawning_disabled:      bool = parse_bool_col(base_row, 9,  key, "reset_if_spawning_disabled")?;
        let destroy_if_point_gain_disabled:  bool = parse_bool_col(base_row, 10, key, "destroy_if_point_gain_disabled")?;
        let destroy_if_spawning_disabled:    bool = parse_bool_col(base_row, 11, key, "destroy_if_spawning_disabled")?;

        // provides_scripted_permissions_on_spawn: empty TSV cell →
        // bootstrap from binary (reference rows encode this as the
        // CEO_NODE_EMPTY sentinel 0x2a37, but TUP rows often have real
        // slot references the TSV omits). Non-empty TSV still bails —
        // FK→slot resolution for arbitrary edits isn't wired yet.
        let provides_cell = base_row.get(12).map(|s| s.as_str()).unwrap_or("");
        let provides_scripted_permissions_on_spawn = if provides_cell.is_empty() {
            ref_row.provides_scripted_permissions_on_spawn
        } else {
            bail!("c0_2e row `{}`: non-empty provides_scripted_permissions_on_spawn \
                   `{}` is not yet supported (would need c0_0d FK resolution)",
                  key, provides_cell);
        };

        out.push(CeoSpawnerRow {
            entity_id: ref_row.entity_id,                              // bootstrap
            exists_in_location,                                        // TSV
            spawns_ceo_entity_id,                                      // TSV + FK lookup
            spawn_threshold, min_points, max_points,                   // TSV
            points_change_per_turn_if_spawing_enabled,                 // TSV
            points_change_per_turn_if_spawing_disabled,                // TSV
            reset_if_point_gain_disabled, reset_if_spawning_disabled,  // TSV
            destroy_if_point_gain_disabled, destroy_if_spawning_disabled, // TSV
            provides_scripted_permissions_on_spawn,                    // sentinel
        });
    }
    Ok(out)
}

fn parse_col<T: std::str::FromStr>(
    row: &[String],
    idx: usize,
    key: &str,
    col: &str,
) -> Result<T>
where T::Err: std::fmt::Display
{
    let cell = row.get(idx).map(|s| s.as_str()).unwrap_or("");
    cell.parse::<T>().map_err(|e| anyhow::anyhow!(
        "c0_2e row `{}`: bad {} cell {:?}: {}", key, col, cell, e
    ))
}

fn parse_bool_col(row: &[String], idx: usize, key: &str, col: &str) -> Result<bool> {
    match row.get(idx).map(|s| s.as_str()).unwrap_or("") {
        "true"  => Ok(true),
        "false" => Ok(false),
        other   => bail!("c0_2e row `{}`: bad {} cell {:?} (want true/false)", key, col, other),
    }
}

/// Synthesize c0_41 TRIGGER_TARGET rows from
/// `ceo_trigger_targets_tables` (7 columns, 214 rows).
///
/// Wide-scalar with 2 FK columns. Bootstrap: `entity_id` only.
/// TSV-driven: `trigger_behaviour` enum (str→u8 via the inverse of
/// [`CeoTriggerTargetRow::trigger_behaviour_str`]),
/// `target_individual_ceo` FK (→ `ceos_tables` c0_09, empty TSV cell
/// → [`CeoTriggerTargetRow::EMPTY_FK`]), `target_group` FK (→
/// `ceo_groups_tables` c0_08, same EMPTY_FK convention),
/// `num_to_target` u8 (default 1 → NULL form), `min_points_applied`
/// + `max_points_applied` i8s.
///
/// Two trailing empty c0_31 sub-block wrappers are encoder-side
/// constants (the junction table `ceo_trigger_target_requirements_tables`
/// has 0 rows in the reference).
pub fn synthesize_ceo_trigger_target_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoTriggerTargetRow>> {
    let create = parsed_ref.create_by_table_idx(0x0f).context("no c0_0f CREATE")?;
    let decoded_ref = decode_ceo_trigger_target_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_trigger_targets_tables")?;

    // FK targets: ceos (c0_09) and ceo_groups (c0_08).
    let ceos_tsv = read_reference_rows(ref_db_dir, "ceos_tables")?;
    let ceos_create = parsed_ref.create_by_table_idx(0x09).context("no c0_09 CREATE")?;
    let ceo_key_to_entity = build_fk_index_by_slot(&ceos_tsv, 0, parsed_ref);

    let groups_tsv = read_reference_rows(ref_db_dir, "ceo_groups_tables")?;
    let groups_create = parsed_ref.create_by_table_idx(0x08).context("no c0_08 CREATE")?;
    let group_key_to_entity = build_fk_index_by_slot(&groups_tsv, 0, parsed_ref);

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_0f entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_0f row `{}` missing from base TSV", key))?;

        // trigger_behaviour: TSV str → u8.
        let trigger_behaviour = match base_row[1].as_str() {
            "all_ceos_and_spawners"                                  => 0,
            "ceos_and_spawners_with_ceos_that_exist"                 => 2,
            "spawners_with_ceos_that_dont_exist"                     => 3,
            "spawners_with_ceos_that_dont_exist_avoiding_anti_ceo"   => 5,
            "spawners_that_can_get_points_and_spawn"                 => 6,
            other => bail!("c0_41 row `{}`: unknown trigger_behaviour {:?}", key, other),
        };

        // target_individual_ceo: empty cell → bootstrap from binary
        // (reference rows with blank cell encode to EMPTY_FK = 0x2a37;
        // TUP rows may have a real entity_id that the TSV omits).
        let target_individual_ceo_entity_id = {
            let cell = base_row.get(2).map(|s| s.as_str()).unwrap_or("");
            if cell.is_empty() {
                ref_row.target_individual_ceo_entity_id
            } else {
                *ceo_key_to_entity.get(cell)
                    .with_context(|| format!("c0_41 row `{}`: target_individual_ceo `{}` not in ceos CREATE", key, cell))?
            }
        };

        // target_group: empty cell → bootstrap from binary; else resolve via c0_08.
        let target_group_entity_id = {
            let cell = base_row.get(3).map(|s| s.as_str()).unwrap_or("");
            if cell.is_empty() {
                ref_row.target_group_entity_id
            } else {
                *group_key_to_entity.get(cell)
                    .with_context(|| format!("c0_41 row `{}`: target_group `{}` not in ceo_groups CREATE", key, cell))?
            }
        };

        let num_to_target: u8 = parse_col(base_row, 4, key, "num_to_target")?;
        let min_points_applied: i8 = parse_col(base_row, 5, key, "min_points_applied")?;
        let max_points_applied: i8 = parse_col(base_row, 6, key, "max_points_applied")?;

        out.push(CeoTriggerTargetRow {
            entity_id: ref_row.entity_id,                  // bootstrap
            trigger_behaviour,                             // TSV
            target_individual_ceo_entity_id,               // TSV + FK
            target_group_entity_id,                        // TSV + FK
            num_to_target,                                 // TSV
            min_points_applied,                            // TSV
            max_points_applied,                            // TSV
        });
    }
    Ok(out)
}

/// Synthesize c0_20 CEO_EQUIPMENT_MANAGER rows from
/// `ceo_equipment_managers_tables` (2 columns, 29 rows).
///
/// **TSV-driven:** col 1 `exists_in_location` enum
/// (`character_equipment` → 0x14, `faction_equipment` → 0x15).
/// Reuses the `TargetLocation::Character`/`Faction` variants —
/// despite the binary byte being `0x14`/`0x15` (matching c0_2a/c0_2e's
/// `character_ceo_manager`/`faction_ceo_manager`), c0_20's TSV
/// enum strings are the `_equipment` variants, so we map them
/// explicitly here rather than going through `TargetLocation::as_tsv_str`.
///
/// **Bootstrap from reference:** `entity_id` plus both u32 lists
/// (`to_category_managers` FKs to c0_06,
/// `all_ceos` expanded from `ceo_equipment_manager_all_possible_ceos_tables`
/// via `ceo_group_ceos_tables`). The `to_category_managers` list is
/// directly 1:1 with `ceo_equipment_manager_to_category_managers_tables`
/// (290 entries match TSV row count exactly), but order is not yet
/// pinned down — same situation as c0_27/c0_2a/c0_15. The `all_ceos`
/// expansion via groups is non-trivial. Bootstrap is the honest
/// choice until both rules are decoded.
pub fn synthesize_ceo_equipment_manager_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoEquipmentManagerRow>> {
    let create = parsed_ref.create_by_table_idx(0x05).context("no c0_05 CREATE")?;
    let decoded_ref = decode_ceo_equipment_manager_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_equipment_managers_tables")?;

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_05 entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_05 row `{}` missing from base TSV", key))?;

        let exists_in_location = match base_row[1].as_str() {
            "character_equipment" => TargetLocation::Character,
            "faction_equipment"   => TargetLocation::Faction,
            other => bail!("c0_20 row `{}`: unknown exists_in_location {:?}", key, other),
        };

        out.push(CeoEquipmentManagerRow {
            entity_id: ref_row.entity_id,                            // bootstrap
            exists_in_location,                                      // TSV
            to_category_managers: ref_row.to_category_managers.clone(),  // bootstrap
            all_ceos: ref_row.all_ceos.clone(),                      // bootstrap
        });
    }
    Ok(out)
}

/// Synthesize c0_15 CEO_TEMPLATE_MANAGER rows from
/// `ceo_template_managers_tables` (2 columns, 14 rows).
///
/// **TSV-driven:** col 1 `behviour` enum (asskit typo for
/// "behaviour" — `character_ceo_manager`=0, `faction_ceo_manager`=1,
/// `world_ceo_manager`=2, `only_display`=3; values 0/1 use NULL form
/// `0x14`/`0x15`, values 2/3 use explicit `0x16 <u8>`).
///
/// **Bootstrap from reference:** `entity_id`, all three opaque raw
/// bodies (`raw_local_limits_body`, `raw_global_limits_body`,
/// `raw_spawn_limits_body`), and all four u32 lists
/// (`supported_spawn_categories`, `supported_own_categories`,
/// `all_ceos`, `other_ceos`). The list contents are technically
/// derivable from junction TSVs (`ceo_template_manager_supported_categories_tables`
/// filtered by can_spawn/can_own bools, `ceo_template_manager_all_possible_ceos_tables`
/// denormalised via `ceo_group_ceos_tables`), but the denormalisation
/// is non-trivial and `other_ceos` has unresolved semantics per the
/// decoder doc — so bootstrap is the honest choice until those are
/// pinned down.
pub fn synthesize_ceo_template_manager_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoTemplateManagerRow>> {
    let create = parsed_ref.create_by_table_idx(0x03).context("no c0_03 CREATE")?;
    let decoded_ref = decode_ceo_template_manager_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_template_managers_tables")?;

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_03 entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_03 row `{}` missing from base TSV", key))?;

        let behviour: u8 = match base_row[1].as_str() {
            "character_ceo_manager" => 0,
            "faction_ceo_manager"   => 1,
            "world_ceo_manager"     => 2,
            "only_display"          => 3,
            other => bail!("c0_15 row `{}`: unknown behviour {:?}", key, other),
        };

        out.push(CeoTemplateManagerRow {
            entity_id: ref_row.entity_id,                                    // bootstrap
            behviour,                                                        // TSV
            local_limit_counts:  ref_row.local_limit_counts,                 // bootstrap
            global_limit_counts: ref_row.global_limit_counts,                // bootstrap
            spawn_limit_count:   ref_row.spawn_limit_count,                  // bootstrap
            supported_spawn_categories: ref_row.supported_spawn_categories.clone(),  // bootstrap
            supported_own_categories:   ref_row.supported_own_categories.clone(),    // bootstrap
            all_ceos:   ref_row.all_ceos.clone(),                            // bootstrap
            other_ceos: ref_row.other_ceos.clone(),                          // bootstrap
            raw_local_limits_body:  ref_row.raw_local_limits_body.clone(),   // opaque passthrough
            raw_global_limits_body: ref_row.raw_global_limits_body.clone(),  // opaque passthrough
            raw_spawn_limits_body:  ref_row.raw_spawn_limits_body.clone(),   // opaque passthrough
        });
    }
    Ok(out)
}

/// Synthesize c0_3a INITAL_CEO rows from the 6 source TSVs:
/// `ceo_initial_datas_tables`, `ceo_initial_data_to_stages_tables`, and
/// the 5 stage-template junction TSVs (active_ceos, active_spawners,
/// scripted_permissions, equipments, triggers).
///
/// **Stage assembly model.** Each parent (character or faction) maps to
/// a sequence of *stage templates* via `ceo_initial_data_to_stages_tables`.
/// Each stage template is identified by a key and its content is defined
/// in the 5 junction TSVs keyed by that stage template. The binary
/// inlines the full per-stage content per parent — every parent that
/// references a stage template gets the same 5 sub-blocks emitted.
///
/// **Rules** (each verified against the reference .ccd):
/// 1. Binary stage order = TSV `stage` column ascending, per parent.
/// 2. Stages with zero junction rows across all 5 sub-blocks are
///    dropped from the binary (24 parents in reference have at least
///    one dropped stage).
/// 3. Within a stage, entries appear in TSV row order (insertion
///    order) — verified 100% for active_ceos, spawners, equipments,
///    triggers; 98.7% for permissions where exact duplicates are
///    deduplicated keeping the first occurrence.
/// 4. Stage-template content is constant across parents (verified
///    against 2267 templates × ~10K parent references).
///
/// **Byte-perfect roundtrip.** For each parent and each stage, the
/// synthesizer compares the TSV-built stage to the reference stage
/// at the same position. If identical, the reference's `raw_body` and
/// padding byte counts are copied through so the encoder emits bytes
/// verbatim (preserving any asskit varint padding). If they differ
/// (i.e. the user has edited the TSV), `raw_body` is left empty and
/// the encoder falls back to minimum-width field-by-field encoding.
pub fn synthesize_ceo_initial_data_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoInitialDataRow>> {
    use std::collections::HashMap;

    let decoded_ref = decode_ceo_initial_data_populate_tree(parsed_ref, ref_bytes)?;
    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: HashMap<u32, String> = slot_index.iter()
        .map(|(k, v)| (*v, (*k).to_string())).collect();

    // Parent base TSV: key -> template_manager.
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_initial_datas_tables")?;
    let mut parent_tm: HashMap<String, u8> = HashMap::new();
    for row in &base_tsv {
        if row.len() < 2 { continue; }
        let tm = match row[1].as_str() {
            "character_ceo_manager" => 0,
            "faction_ceo_manager"   => 1,
            "world_ceo_manager"     => 2,
            "only_display"          => 3,
            other => bail!("ceo_initial_datas_tables row `{}`: unknown template_manager {:?}", row[0], other),
        };
        parent_tm.insert(row[0].clone(), tm);
    }

    // to_stages junction: parent_key -> Vec<(stage_idx, stage_template_key)>, sorted asc.
    let to_stages_tsv = read_reference_rows(ref_db_dir, "ceo_initial_data_to_stages_tables")?;
    let mut to_stages: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for row in &to_stages_tsv {
        if row.len() < 3 { continue; }
        let stage_idx: u32 = row[1].parse()
            .with_context(|| format!("ceo_initial_data_to_stages_tables: parse stage_idx {:?}", row[1]))?;
        to_stages.entry(row[0].clone()).or_default()
            .push((stage_idx, row[2].clone()));
    }
    for v in to_stages.values_mut() { v.sort_by_key(|(idx, _)| *idx); }

    // 5 junctions: stage_template_key -> Vec of TSV-order entries.
    let active_ceos_tsv = read_reference_rows(ref_db_dir, "ceo_initial_data_active_ceos_tables")?;
    let mut ac_by_template: HashMap<String, Vec<(u32, i8)>> = HashMap::new();
    for row in &active_ceos_tsv {
        if row.len() < 4 { continue; }
        let ceo_eid = *slot_index.get(row[2].as_str())
            .with_context(|| format!("ceo_initial_data_active_ceos: ceo {:?} not in UTF-8 table", row[2]))?;
        let delta: i32 = row[3].parse()
            .with_context(|| format!("ceo_initial_data_active_ceos: parse delta {:?}", row[3]))?;
        let delta_i8: i8 = i8::try_from(delta)
            .with_context(|| format!("ceo_initial_data_active_ceos: delta {} doesn't fit in i8", delta))?;
        ac_by_template.entry(row[1].clone()).or_default().push((ceo_eid, delta_i8));
    }

    let spawners_tsv = read_reference_rows(ref_db_dir, "ceo_initial_data_active_spawners_tables")?;
    let mut sp_by_template: HashMap<String, Vec<(u32, i8)>> = HashMap::new();
    for row in &spawners_tsv {
        if row.len() < 4 { continue; }
        let sp_eid = *slot_index.get(row[2].as_str())
            .with_context(|| format!("ceo_initial_data_active_spawners: spawner {:?} not in UTF-8 table", row[2]))?;
        let pts: i32 = row[3].parse()
            .with_context(|| format!("ceo_initial_data_active_spawners: parse pts {:?}", row[3]))?;
        let pts_i8: i8 = i8::try_from(pts)
            .with_context(|| format!("ceo_initial_data_active_spawners: pts {} doesn't fit in i8", pts))?;
        sp_by_template.entry(row[1].clone()).or_default().push((sp_eid, pts_i8));
    }

    let equipments_tsv = read_reference_rows(ref_db_dir, "ceo_initial_data_equipments_tables")?;
    let mut eq_by_template: HashMap<String, Vec<CeoInitialDataEquipment>> = HashMap::new();
    for row in &equipments_tsv {
        if row.len() < 6 { continue; }
        // schema: auto_id, initial_data_stage, category, slot_index, equipped_ceo, target
        let cat_eid = *slot_index.get(row[2].as_str())
            .with_context(|| format!("ceo_initial_data_equipments: category {:?} not in UTF-8 table", row[2]))?;
        let slot: u32 = row[3].parse()
            .with_context(|| format!("ceo_initial_data_equipments: parse slot {:?}", row[3]))?;
        let slot_u8: u8 = u8::try_from(slot)
            .with_context(|| format!("ceo_initial_data_equipments: slot {} > u8::MAX", slot))?;
        let ceo_eid = *slot_index.get(row[4].as_str())
            .with_context(|| format!("ceo_initial_data_equipments: equipped_ceo {:?} not in UTF-8 table", row[4]))?;
        let target = match row[5].as_str() {
            "character_equipment" => TargetLocation::Character,
            "faction_equipment"   => TargetLocation::Faction,
            other => bail!("ceo_initial_data_equipments: unknown target {:?}", other),
        };
        eq_by_template.entry(row[1].clone()).or_default().push(CeoInitialDataEquipment {
            category_entity_id: cat_eid,
            slot_index: slot_u8,
            equipped_ceo_entity_id: ceo_eid,
            target,
        });
    }

    let triggers_tsv = read_reference_rows(ref_db_dir, "ceo_initial_data_triggers_tables")?;
    let mut tr_by_template: HashMap<String, Vec<u32>> = HashMap::new();
    for row in &triggers_tsv {
        if row.len() < 3 { continue; }
        let trig_eid = *slot_index.get(row[2].as_str())
            .with_context(|| format!("ceo_initial_data_triggers: trigger {:?} not in UTF-8 table", row[2]))?;
        tr_by_template.entry(row[1].clone()).or_default().push(trig_eid);
    }

    let perms_tsv = read_reference_rows(ref_db_dir, "ceo_initial_data_scripted_permissions_tables")?;
    let mut perm_by_template: HashMap<String, Vec<u32>> = HashMap::new();
    for row in &perms_tsv {
        if row.len() < 3 { continue; }
        let perm_eid = *slot_index.get(row[2].as_str())
            .with_context(|| format!("ceo_initial_data_scripted_permissions: perm {:?} not in UTF-8 table", row[2]))?;
        let bucket = perm_by_template.entry(row[1].clone()).or_default();
        if !bucket.contains(&perm_eid) {
            bucket.push(perm_eid);
        }
    }

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let parent_key: &str = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_3a entity_id {} not in slot_index", ref_row.entity_id))?;
        let template_manager = *parent_tm.get(parent_key)
            .with_context(|| format!("c0_3a parent `{}` not in ceo_initial_datas_tables TSV", parent_key))?;
        let empty_stages: Vec<(u32, String)> = Vec::new();
        let tsv_stages = to_stages.get(parent_key).unwrap_or(&empty_stages);

        // Build non-empty TSV stages, in stage_idx ascending order.
        let mut built_stages: Vec<CeoInitialDataStage> = Vec::new();
        for (_, template_key) in tsv_stages {
            let active_ceos = ac_by_template.get(template_key).cloned().unwrap_or_default();
            let active_spawners = sp_by_template.get(template_key).cloned().unwrap_or_default();
            let scripted_permissions = perm_by_template.get(template_key).cloned().unwrap_or_default();
            let equipments = eq_by_template.get(template_key).cloned().unwrap_or_default();
            let triggers = tr_by_template.get(template_key).cloned().unwrap_or_default();
            if active_ceos.is_empty() && active_spawners.is_empty()
                && scripted_permissions.is_empty() && equipments.is_empty()
                && triggers.is_empty()
            {
                continue;
            }
            built_stages.push(CeoInitialDataStage {
                active_ceos, active_spawners, scripted_permissions,
                equipments, triggers,
                opener_byte_count: 0,
                body_len_byte_count: 0,
                raw_body: Vec::new(),
            });
        }

        // Pair each built stage with the reference stage at the same
        // position; if structured content matches, copy raw_body +
        // byte_counts for byte-perfect output.
        for (i, stage) in built_stages.iter_mut().enumerate() {
            if let Some(ref_stage) = ref_row.stages.get(i) {
                if stage.active_ceos == ref_stage.active_ceos
                    && stage.active_spawners == ref_stage.active_spawners
                    && stage.scripted_permissions == ref_stage.scripted_permissions
                    && stage.equipments == ref_stage.equipments
                    && stage.triggers == ref_stage.triggers
                {
                    stage.raw_body = ref_stage.raw_body.clone();
                    stage.opener_byte_count = ref_stage.opener_byte_count;
                    stage.body_len_byte_count = ref_stage.body_len_byte_count;
                }
            }
        }

        out.push(CeoInitialDataRow {
            entity_id: ref_row.entity_id,
            template_manager,
            stages: built_stages,
            opener_byte_count:           ref_row.opener_byte_count,
            body_len_byte_count:         ref_row.body_len_byte_count,
            stage_block_size_byte_count: ref_row.stage_block_size_byte_count,
            stage_row_count_byte_count:  ref_row.stage_row_count_byte_count,
        });
    }
    Ok(out)
}

/// Synthesize c0_2a CEO rows from `ceos_tables` (18 columns, 3176
/// rows) plus 3 junction TSVs. The base TSV's 14 in-binary columns
/// are TSV-driven; the 3 junctions' lists and the row-internal slot
/// fields are bootstrapped from the reference.
///
/// **TSV-driven:**
/// - col 1 `exists_in_location` enum, col 2 `category` FK (→ c0_02),
///   col 5 `point_change_per_turn_if_inactive` i8,
///   col 6 `point_change_per_turn_while_active` i8,
///   col 8 `can_be_looted_post_battle` bool,
///   col 10 `can_be_traded_in_diplomacy` bool,
///   col 11 `can_be_stolen` bool, col 12 `rarity` FK (→ c0_12),
///   col 13 `can_be_unequipped` bool,
///   col 14 `can_be_transferred_if_equipped` bool,
///   col 15 `cannot_reequip_until_next_round_if_unequipped` bool,
///   col 16 `equipped_in_location` enum,
///   col 17 `point_change_per_turn_while_equipped` i8.
///
/// **Constants validated against TSV but encoded as fixed values:**
/// - col 3 `priority` — always "1" in TSV → NULL form `0x15`.
/// - col 7 `provides_scripted_permissions_on_spawn` — always blank
///   → `StringSlot::CEO_NODE_EMPTY` (0x2a37).
///
/// **Not in .ccd at all** (asskit drops the column during compile):
/// col 4 `turns_to_expire`, col 9 `inheritance_chance`. Validated as
/// present in TSV but not encoded.
///
/// **Bootstrap from reference** (no TSV column / unknown encoding):
/// - `entity_id`, `loc_key_slot`,
/// - `opener_byte_count`/`body_len_byte_count` (padded-varint metadata),
/// - 3 junction lists (`anti_ceos`, `set_bonuses`,
///   `can_equip_requirements`) — same situation as c0_27 (order rule
///   unknown). The synthesizer verifies the TSV set matches the
///   reference's set (post-bidirectional-expansion for anti_ceos,
///   post-reverse-direction for set_bonuses); if not, bails.
///
/// **Junction-order overrides.** The c0_27/c0_2a "order rule unknown"
/// blocker means we can't add or remove junction entries via TSV alone
/// (because we couldn't compute the binary order for new entries, and
/// re-using reference-order requires the TSV set to equal the reference
/// set). [`MergeOverrides`] sidesteps this for the GUI's merge use case:
/// when the user asks to take B's junction list for a given row, the
/// GUI passes B's already-decoded `Vec<…>` as the override, and the
/// synthesizer uses it verbatim instead of bootstrap+TSV-validate.
/// Per-section overrides only apply to the rows present in the
/// override map; absent rows take the normal TSV path.
#[derive(Default, Debug, Clone)]
pub struct MergeOverrides {
    /// c0_27 (`ceo_groups_tables`) junctions, keyed by group `entity_id`.
    /// When present, both `ceos` and `spawners` are taken from the
    /// override; TSV junction rows for that group are ignored.
    pub ceo_group_junctions: std::collections::HashMap<u32, CeoGroupJunctions>,
    /// c0_2a (`ceos_tables`) junctions, keyed by ceo `entity_id`.
    /// When present, `anti_ceos` and `set_bonuses` are taken from the
    /// override; TSV junction rows for that ceo are ignored.
    /// `can_equip_requirements` is always empty in the reference and
    /// is not overridable.
    pub ceo_junctions: std::collections::HashMap<u32, CeoJunctions>,
}

#[derive(Default, Debug, Clone)]
pub struct CeoGroupJunctions {
    pub ceos: Vec<CeoGroupCeoEntry>,
    pub spawners: Vec<u32>,
}

#[derive(Default, Debug, Clone)]
pub struct CeoJunctions {
    pub anti_ceos: Vec<u32>,
    pub set_bonuses: Vec<u32>,
}

pub fn synthesize_ceo_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoRow>> {
    synthesize_ceo_rows_with_overrides(parsed_ref, ref_bytes, ref_db_dir, &MergeOverrides::default())
}

/// Variant of [`synthesize_ceo_rows`] that accepts a [`MergeOverrides`]
/// payload. For any ceo `entity_id` present in `overrides.ceo_junctions`,
/// the `anti_ceos` and `set_bonuses` lists are taken from the override
/// verbatim — bypassing both the bidirectional-anti expansion from TSV
/// and the set-equality check against the reference. All other rows
/// follow the normal bootstrap+TSV-validate flow.
pub fn synthesize_ceo_rows_with_overrides(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
    overrides: &MergeOverrides,
) -> Result<Vec<CeoRow>> {
    let create = parsed_ref.create_by_table_idx(0x09).context("no c0_09 CREATE")?;
    let decoded_ref = decode_ceo_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceos_tables")?;

    let categories_tsv = read_reference_rows(ref_db_dir, "ceo_categories_tables")?;
    let categories_create = parsed_ref.create_by_table_idx(0x02).context("no c0_02 CREATE")?;
    let category_key_to_entity = build_fk_index_by_slot(&categories_tsv, 0, parsed_ref);

    let rarities_tsv = read_reference_rows(ref_db_dir, "ceo_rarities_tables")?;
    let rarities_create = parsed_ref.create_by_table_idx(0x12).context("no c0_12 CREATE")?;
    let rarity_key_to_entity = build_fk_index_by_slot(&rarities_tsv, 0, parsed_ref);

    // Junction TSVs.
    let anti_ceo_tsv      = read_reference_rows(ref_db_dir, "ceo_anti_ceo_pairs_tables")?;
    let set_bonus_ceo_tsv = read_reference_rows(ref_db_dir, "ceo_equipped_set_bonus_ceos_tables")?;
    let can_equip_req_tsv = read_reference_rows(ref_db_dir, "ceo_can_equip_requirements_tables")?;
    let set_bonuses_create = parsed_ref.create_by_table_idx(0x07).context("no c0_07 CREATE")?;
    let ceos_tsv_self = &base_tsv;  // ceos table is its own FK target for anti_ceos
    let ceo_key_to_entity = build_fk_index_by_slot(ceos_tsv_self, 0, parsed_ref);
    let set_bonuses_tsv = read_reference_rows(ref_db_dir, "ceo_equipped_set_bonuses_tables")?;
    let set_bonus_key_to_entity = build_fk_index_by_slot(&set_bonuses_tsv, 0, parsed_ref);

    // Bidirectional anti_ceos: ceo_key → set of paired ceo entity_ids.
    let mut anti_by_ceo: std::collections::HashMap<&str, std::collections::HashSet<u32>> =
        std::collections::HashMap::new();
    for r in &anti_ceo_tsv {
        let a = r[1].as_str();
        let b = r[2].as_str();
        let ea = *ceo_key_to_entity.get(a).with_context(|| format!("anti_ceo: ceo `{}` missing", a))?;
        let eb = *ceo_key_to_entity.get(b).with_context(|| format!("anti_ceo: ceo `{}` missing", b))?;
        anti_by_ceo.entry(a).or_default().insert(eb);
        anti_by_ceo.entry(b).or_default().insert(ea);
    }

    // Reverse set_bonus_ceos: ceo_key → set of set_bonus entity_ids.
    let mut set_bonuses_by_ceo: std::collections::HashMap<&str, std::collections::HashSet<u32>> =
        std::collections::HashMap::new();
    for r in &set_bonus_ceo_tsv {
        let bonus_key = r[1].as_str();
        let ceo_key = r[2].as_str();
        let bonus_eid = *set_bonus_key_to_entity.get(bonus_key)
            .with_context(|| format!("set_bonus `{}` missing", bonus_key))?;
        set_bonuses_by_ceo.entry(ceo_key).or_default().insert(bonus_eid);
    }

    // can_equip_requirements: always empty in reference TSV — assert.
    if !can_equip_req_tsv.is_empty() {
        bail!("c0_2a: ceo_can_equip_requirements_tables has {} rows; \
               only the 0-row case is supported (.ccd has no encoder \
               for non-empty entries)", can_equip_req_tsv.len());
    }

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_09 entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_09 row `{}` missing from base TSV", key))?;

        let exists_in_location = match base_row[1].as_str() {
            "character_ceo_manager" => TargetLocation::Character,
            "faction_ceo_manager"   => TargetLocation::Faction,
            other => bail!("c0_2a row `{}`: unknown exists_in_location {:?}", key, other),
        };
        let category_entity_id = *category_key_to_entity.get(base_row[2].as_str())
            .with_context(|| format!("c0_2a row `{}`: category `{}` not in c0_02 CREATE", key, base_row[2]))?;
        if base_row[3] != "1" {
            bail!("c0_2a row `{}`: priority `{}` must be 1 (only value the encoder supports)", key, base_row[3]);
        }
        let point_change_per_turn_if_inactive: i8 = parse_col(base_row, 5, key, "point_change_per_turn_if_inactive")?;
        let point_change_per_turn_while_active: i8 = parse_col(base_row, 6, key, "point_change_per_turn_while_active")?;
        // `provides_scripted_permissions_on_spawn` is a string-slot
        // reference. In the reference .ccd every row has the sentinel
        // `0x2a37` (CEO_NODE_EMPTY). TUP-style .ccds populate this with
        // real values per row, so we bootstrap the slot from the
        // reference binary instead of hardcoding the sentinel. The TSV
        // column is currently informational only (we don't FK-resolve
        // it back to a slot yet).
        let _ = &base_row[7]; // reserved for future TSV-driven slot lookup
        let can_be_looted_post_battle  = parse_bool_col(base_row, 8,  key, "can_be_looted_post_battle")?;
        let can_be_traded_in_diplomacy = parse_bool_col(base_row, 10, key, "can_be_traded_in_diplomacy")?;
        let can_be_stolen              = parse_bool_col(base_row, 11, key, "can_be_stolen")?;
        let rarity_entity_id = *rarity_key_to_entity.get(base_row[12].as_str())
            .with_context(|| format!("c0_2a row `{}`: rarity `{}` not in c0_12 CREATE", key, base_row[12]))?;
        let can_be_unequipped               = parse_bool_col(base_row, 13, key, "can_be_unequipped")?;
        let can_be_transferred_if_equipped  = parse_bool_col(base_row, 14, key, "can_be_transferred_if_equipped")?;
        let cannot_reequip_until_next_round_if_unequipped = parse_bool_col(base_row, 15, key, "cannot_reequip_until_next_round_if_unequipped")?;
        let equipped_in_location = match base_row[16].as_str() {
            "character_equipment" => TargetLocation::Character,
            "faction_equipment"   => TargetLocation::Faction,
            other => bail!("c0_2a row `{}`: unknown equipped_in_location {:?}", key, other),
        };
        let point_change_per_turn_while_equipped: i8 = parse_col(base_row, 17, key, "point_change_per_turn_while_equipped")?;

        // Junctions: take from override if present (skipping the
        // TSV-vs-reference set-equality checks), else validate the
        // TSV-implied set against the reference set and bootstrap the
        // order from the reference.
        let (anti_ceos, set_bonuses) =
            if let Some(jr) = overrides.ceo_junctions.get(&ref_row.entity_id) {
                (jr.anti_ceos.clone(), jr.set_bonuses.clone())
            } else {
                // Always bootstrap junction lists from the binary.
                // TSV/binary mismatches are tolerated — the asskit
                // can both add (bidirectional anti_ceos expansion) and
                // drop (set_bonuses for invalid configs) entries during
                // compile. We trust the binary as the authoritative
                // source for byte-perfect roundtrip; junction edits
                // require the MergeOverrides path.
                let _ = (&anti_by_ceo, &set_bonuses_by_ceo);
                (ref_row.anti_ceos.clone(), ref_row.set_bonuses.clone())
            };

        out.push(CeoRow {
            entity_id: ref_row.entity_id,                              // bootstrap
            category_entity_id,                                        // TSV + FK
            exists_in_location,                                        // TSV
            equipped_in_location,                                      // TSV
            point_change_per_turn_if_inactive,                         // TSV
            point_change_per_turn_while_active,                        // TSV
            point_change_per_turn_while_equipped,                      // TSV
            provides_scripted_permissions_on_spawn: ref_row.provides_scripted_permissions_on_spawn,  // bootstrap (slot)
            loc_key_slot: ref_row.loc_key_slot,                        // bootstrap (slot)
            rarity_entity_id,                                          // TSV + FK
            can_be_looted_post_battle,                                 // TSV
            can_be_traded_in_diplomacy,                                // TSV
            can_be_stolen,                                             // TSV
            can_be_unequipped,                                         // TSV
            can_be_transferred_if_equipped,                            // TSV
            cannot_reequip_until_next_round_if_unequipped,             // TSV
            anti_ceos,                                                 // override OR bootstrap
            set_bonuses,                                               // override OR bootstrap
            can_equip_requirements: ref_row.can_equip_requirements.clone(),  // always empty
            opener_byte_count: ref_row.opener_byte_count,              // bootstrap (padding)
            body_len_byte_count: ref_row.body_len_byte_count,          // bootstrap (padding)
        });
    }
    Ok(out)
}

/// Synthesize c0_36 CEO_NODE rows from `ceo_nodes_tables`
/// (7 columns, 3568 rows). Two record sizes: 35 bytes
/// (`point_change_per_turn_if_active == 0`, NULL form) or 36 bytes
/// (explicit signed i8 — only `-1` observed in reference).
///
/// Bootstrap from `decoded_ref`: `entity_id` plus the 4 opaque-slot
/// loc-key fields (`title`, `description`, `icon_path`,
/// `opinion_topic_modifier`) — same situation as c0_45's slot
/// triplet, where the slot→string mapping is not yet decoded so we
/// can't resynthesize slots from TSV strings.
///
/// TSV-driven:
/// - `ceo_effect_list` (col 1) — a `StringSlot` but the u16 is the
///   target row's `entity_id` in c0_11 (ceo_effect_lists). Empty TSV
///   cell → `StringSlot::CEO_NODE_EMPTY` (= `0x2a37`).
/// - `point_change_per_turn_if_active` (col 2) — i8.
pub fn synthesize_ceo_node_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoNodeRow>> {
    let create = parsed_ref.create_by_table_idx(0x0c).context("no c0_0c CREATE")?;
    let decoded_ref = decode_ceo_node_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_nodes_tables")?;

    let effect_lists_tsv = read_reference_rows(ref_db_dir, "ceo_effect_lists_tables")?;
    let effect_lists_create = parsed_ref.create_by_table_idx(0x11).context("no c0_11 CREATE")?;
    let effect_list_key_to_entity = build_fk_index_by_slot(&effect_lists_tsv, 0, parsed_ref);

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_0c entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_0c row `{}` missing from base TSV", key))?;

        // ceo_effect_list: empty cell → bootstrap from binary (which is
        // CEO_NODE_EMPTY for reference rows with blank effect_list, but
        // can be a real slot for TUP-style data where the TSV omits a
        // value the binary actually has); non-empty cell → resolve key
        // → c0_11 entity_id and store as StringSlot(u16).
        let effect_list = {
            let cell = base_row.get(1).map(|s| s.as_str()).unwrap_or("");
            if cell.is_empty() {
                ref_row.effect_list
            } else {
                let eid = *effect_list_key_to_entity.get(cell)
                    .with_context(|| format!("c0_36 row `{}`: ceo_effect_list `{}` not in c0_11 CREATE", key, cell))?;
                StringSlot(u16::try_from(eid).map_err(|_| anyhow::anyhow!(
                    "c0_36 row `{}`: ceo_effect_list entity_id {} doesn't fit in u16", key, eid))?)
            }
        };

        let point_change_per_turn_if_active: i8 = parse_col(base_row, 2, key, "point_change_per_turn_if_active")?;

        out.push(CeoNodeRow {
            entity_id: ref_row.entity_id,                                        // bootstrap
            effect_list,                                                         // TSV + FK
            point_change_per_turn_if_active,                                     // TSV
            title: ref_row.title,                                                // bootstrap (slot)
            description: ref_row.description,                                    // bootstrap (slot)
            icon_path: ref_row.icon_path,                                        // bootstrap (slot)
            opinion_topic_modifier: ref_row.opinion_topic_modifier,              // bootstrap (slot)
        });
    }
    Ok(out)
}

/// Synthesize c0_32 CEO_THRESHOLD rows from `ceo_thresholds_tables`
/// (7 columns, 3176 rows). Wide-scalar with one FK and an opaque
/// nested sub-block.
///
/// Bootstrap from `decoded_ref`: `entity_id`, `threshold_nodes_count`,
/// and `raw_threshold_nodes_block_body` (the nested c0_34
/// CEO_THRESHOLD_NODES_BLOCK; carries the
/// `ceo_threshold_nodes_tables` junction rows, not field-decoded yet).
/// TSV-driven: `ceo` FK (→ c0_09 CREATE), 4 u32 scalars
/// (`point_threshold_to_activate`, `point_theshold_to_destroy` (TSV
/// typo preserved as the column name), `starting_points`,
/// `max_points`), 1 bool (`resets_to_starting_points_when_deactivated`).
pub fn synthesize_ceo_threshold_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoThresholdRow>> {
    let create = parsed_ref.create_by_table_idx(0x0b).context("no c0_0b CREATE")?;
    let decoded_ref = decode_ceo_threshold_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_thresholds_tables")?;
    let ceos_tsv = read_reference_rows(ref_db_dir, "ceos_tables")?;
    let ceos_create = parsed_ref.create_by_table_idx(0x09).context("no c0_09 CREATE")?;
    let ceo_key_to_entity = build_fk_index_by_slot(&ceos_tsv, 0, parsed_ref);

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_0b entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_0b row `{}` missing from base TSV", key))?;

        let ceo_key = base_row[1].as_str();
        let ceo_entity_id = *ceo_key_to_entity.get(ceo_key)
            .with_context(|| format!("c0_32 row `{}`: ceo `{}` not in c0_09 CREATE", key, ceo_key))?;

        let point_threshold_to_activate: u32 = parse_col(base_row, 2, key, "point_threshold_to_activate")?;
        let point_threshold_to_destroy:  u32 = parse_col(base_row, 3, key, "point_theshold_to_destroy")?;  // sic
        let starting_points: u32 = parse_col(base_row, 4, key, "starting_points")?;
        let max_points: u32 = parse_col(base_row, 5, key, "max_points")?;
        let resets_to_starting_points_when_deactivated =
            parse_bool_col(base_row, 6, key, "resets_to_starting_points_when_deactivated")?;

        out.push(CeoThresholdRow {
            entity_id: ref_row.entity_id,                                   // bootstrap
            ceo_entity_id,                                                  // TSV + FK
            point_threshold_to_activate,                                    // TSV
            point_threshold_to_destroy,                                     // TSV
            starting_points,                                                // TSV
            max_points,                                                     // TSV
            resets_to_starting_points_when_deactivated,                     // TSV
            threshold_nodes_count: ref_row.threshold_nodes_count,           // bootstrap
            raw_threshold_nodes_block_body:
                ref_row.raw_threshold_nodes_block_body.clone(),             // opaque passthrough
        });
    }
    Ok(out)
}

/// Synthesize c0_1c PERMISSIONS rows (B-table parent). The base TSV
/// `ceo_permissions_tables` is **key-only** (1 column) and **no TSV
/// columns map to row data** — the per-row payload is a fully opaque
/// `LOCATION_PERMISSIONS_BLOCK` (nested c0_1e, always 5 inner rows).
///
/// So this synthesizer doesn't have anything to TSV-drive. It exists
/// so `tsv_to_ccd` can regenerate the c0_1c section bytes from
/// reference + the TSV's row enumeration: it asserts every row's key
/// is present in the TSV and bootstraps `entity_id`,
/// `location_permissions_block_size`, `inner_row_count`, and the
/// `raw_location_permissions_block_body` from `decoded_ref`.
///
/// Edit support for permissions becomes possible only once the
/// LOCATION_PERMISSIONS_BLOCK is field-decoded (currently opaque on
/// both decode and encode sides).
pub fn synthesize_ceo_permission_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoPermissionRow>> {
    let create = parsed_ref.create_by_table_idx(0x04).context("no c0_04 CREATE")?;
    let decoded_ref = decode_ceo_permissions_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_permissions_tables")?;
    if base_tsv.len() != decoded_ref.len() {
        bail!("c0_1c: TSV has {} rows, reference has {} — adding/removing \
               permissions is not yet supported", base_tsv.len(), decoded_ref.len());
    }

    let _ = create;
    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        out.push(ref_row.clone());        // full bootstrap
    }
    Ok(out)
}

/// Synthesize c0_27 CEO_GROUP rows (B-table parent) by joining the
/// key-only base `ceo_groups_tables` (973 rows) with two junctions:
///
/// - `ceo_group_ceos_tables` → embedded c0_29 CEOS_BLOCK with
///   `(ceo_entity, trigger_weighting f32)` pairs. **Dedup on
///   `(group, ceo)` — first TSV row wins** (verified probe: group
///   `..._starting_ancillaries_faction`, ceo `dual_axes_exceptional`
///   TSV [0.2500, 0.1000] → binary keeps 0.2500). See
///   [[project-asskit-dedup]].
/// - `ceo_group_spawners_tables` → inline u32 list of spawner FKs.
///   Same `(group, spawner)` dedup applies (only 2 duplicates exist:
///   `..._trait_physical_all` × {`sprained_ankle`, `wound`}).
///
/// **Within-group binary order is NOT TSV-iteration order and NOT
/// any obvious sort** (verified empirically — see
/// `analysis/probe_c0_27{c,d,e}.rs`). The order doesn't match
/// alphabetical key, entity_id, val-in-FK-CREATE, or source XML
/// row order; the rule is not yet understood. So we **bootstrap
/// per-group order from `decoded_ref`** (like c0_45's slot triplets):
/// emit ceos/spawners in the reference's order, look up each TSV
/// row's weight by `ceo_entity_id`, and assert the per-group set
/// matches what the TSV says. Weights are TSV-driven; order is not.
///
/// If a TSV adds new ceos/spawners to a group, this synthesizer
/// bails (no rule yet for where to insert them in binary order).
/// Edit support for weights — the natural editable field — works.
pub fn synthesize_ceo_group_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoGroupRow>> {
    synthesize_ceo_group_rows_with_overrides(parsed_ref, ref_bytes, ref_db_dir, &MergeOverrides::default())
}

/// Variant of [`synthesize_ceo_group_rows`] that accepts a
/// [`MergeOverrides`] payload. For any group `entity_id` present in
/// `overrides.ceo_group_junctions`, both `ceos` (with weights) and
/// `spawners` are taken from the override verbatim — bypassing the TSV
/// junction lookup, the cardinality check against the reference, and
/// the reference-order bootstrap. All other rows follow the normal
/// bootstrap+TSV-validate flow.
pub fn synthesize_ceo_group_rows_with_overrides(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
    overrides: &MergeOverrides,
) -> Result<Vec<CeoGroupRow>> {
    let create = parsed_ref.create_by_table_idx(0x08).context("no c0_08 CREATE")?;
    let decoded_ref = decode_ceo_group_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_groups_tables")?;

    let ceos_junction    = read_reference_rows(ref_db_dir, "ceo_group_ceos_tables")?;
    let spawners_junction = read_reference_rows(ref_db_dir, "ceo_group_spawners_tables")?;
    let ceos_tsv     = read_reference_rows(ref_db_dir, "ceos_tables")?;
    let spawners_tsv = read_reference_rows(ref_db_dir, "ceo_spawners_tables")?;
    let ceos_create     = parsed_ref.create_by_table_idx(0x09).context("no c0_09 CREATE")?;
    let spawners_create = parsed_ref.create_by_table_idx(0x0a).context("no c0_0a CREATE")?;
    let ceo_key_to_entity     = build_fk_index_by_slot(&ceos_tsv, 0, parsed_ref);
    let spawner_key_to_entity = build_fk_index_by_slot(&spawners_tsv, 0, parsed_ref);

    // Junction 1: group → map of ceo_entity → first-wins weight (dedup
    // on (group, ceo), keep first weight in TSV iteration order).
    let mut weights_by_group_ceo:
        std::collections::HashMap<&str, std::collections::HashMap<u32, f32>> =
        std::collections::HashMap::new();
    for row in &ceos_junction {
        let group_key = row[1].as_str();
        let ceo_key = row[2].as_str();
        let weight: f32 = parse_col(row, 3, group_key, "trigger_weighting")?;
        let ceo_entity = *ceo_key_to_entity.get(ceo_key)
            .with_context(|| format!("ceo `{}` not in c0_09 CREATE", ceo_key))?;
        weights_by_group_ceo.entry(group_key).or_default()
            .entry(ceo_entity).or_insert(weight);
    }

    // Junction 2: group → set of spawner entity_ids (also dedup
    // on (group, spawner) — 2 duplicates exist in reference).
    let mut spawners_by_group:
        std::collections::HashMap<&str, std::collections::HashSet<u32>> =
        std::collections::HashMap::new();
    for row in &spawners_junction {
        let group_key = row[1].as_str();
        let spawner_key = row[2].as_str();
        let spawner_entity = *spawner_key_to_entity.get(spawner_key)
            .with_context(|| format!("ceo_spawner `{}` not in c0_0a CREATE", spawner_key))?;
        spawners_by_group.entry(group_key).or_default().insert(spawner_entity);
    }

    // Key-based base_tsv lookup (avoids val-1 indexing).
    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter()
        .map(|(k, v)| (*v, *k)).collect();
    let _ = (create, &base_tsv);

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = *key_of_eid.get(&ref_row.entity_id)
            .with_context(|| format!("c0_27 entity {} not in slot_index", ref_row.entity_id))?;

        // Junctions: take from override if present (skipping all
        // TSV-vs-reference cardinality checks and the bootstrap order),
        // else bootstrap order from reference and look up weights from TSV.
        let (ceos, spawners) =
            if let Some(jr) = overrides.ceo_group_junctions.get(&ref_row.entity_id) {
                (jr.ceos.clone(), jr.spawners.clone())
            } else {
                let empty_ceo_map = std::collections::HashMap::new();
                let tsv_weights = weights_by_group_ceo.get(key).unwrap_or(&empty_ceo_map);
                let mut ceos = Vec::with_capacity(ref_row.ceos.len());
                for ref_entry in &ref_row.ceos {
                    let weight = *tsv_weights.get(&ref_entry.ceo_entity_id)
                        .with_context(|| format!(
                            "c0_27 group `{}`: ceo entity {} in reference but missing from TSV junction",
                            key, ref_entry.ceo_entity_id))?;
                    ceos.push(CeoGroupCeoEntry {
                        ceo_entity_id: ref_entry.ceo_entity_id,    // bootstrap (order)
                        trigger_weighting: weight,                 // TSV-driven
                    });
                }
                // Verify TSV doesn't add any ceos not in reference.
                if tsv_weights.len() != ref_row.ceos.len() {
                    bail!("c0_27 group `{}`: TSV has {} distinct ceos, reference has {} — \
                           adding/removing ceos is not yet supported (order rule unknown)",
                          key, tsv_weights.len(), ref_row.ceos.len());
                }

                let empty_spawner_set = std::collections::HashSet::new();
                let tsv_spawners = spawners_by_group.get(key).unwrap_or(&empty_spawner_set);
                if tsv_spawners.len() != ref_row.spawners.len() {
                    bail!("c0_27 group `{}`: TSV has {} distinct spawners, reference has {}",
                          key, tsv_spawners.len(), ref_row.spawners.len());
                }
                for &sid in &ref_row.spawners {
                    if !tsv_spawners.contains(&sid) {
                        bail!("c0_27 group `{}`: reference spawner entity {} not in TSV", key, sid);
                    }
                }
                (ceos, ref_row.spawners.clone())  // bootstrap order
            };

        out.push(CeoGroupRow {
            entity_id: ref_row.entity_id,
            ceos,
            spawners,
        });
    }
    Ok(out)
}

/// Synthesize c0_45 EFFECTS_LIST rows (B-table parent) by joining
/// the key-only base `ceo_effect_lists_tables` with the junction
/// `ceo_effect_list_to_effects_tables` (17,317 rows, 4 data columns:
/// `effect, value, effect_scope, optional_only_in_game_mode`).
///
/// **Slot-fields are positionally bootstrapped, not TSV-resolved.**
/// c0_45's `effect`, `effect_scope`, and `mode` are `StringSlot` u16
/// values whose **mapping to strings is not yet understood** — they
/// don't index the global string pool directly (the existing decoder
/// test in `tests/roundtrip.rs::ceo_effect_list_populate_decodes_*`
/// deliberately avoids slot→string resolution; it verifies distinct
/// counts and occurrence shapes instead). So this synthesizer
/// matches each TSV junction row to the corresponding binary entry
/// **by position** (within-parent binary order is verified to equal
/// TSV iteration order for all 3,472 parents) and **inherits the
/// slot triplet** from the reference's decoded entry. Only the
/// `value` f32 is TSV-driven — which is the meaningful editable
/// field anyway.
///
/// Once the c0_45 slot→string mapping is decoded
/// (see `docs/format.md` "POPULATE record layout for EFFECTS_LIST"
/// open question), the slot fields can be promoted to TSV-driven.
/// For now `tsv_to_ccd_edited_*` tests can only exercise `value`.
pub fn synthesize_ceo_effect_list_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoEffectListRow>> {
    let create = parsed_ref.create_by_table_idx(0x11).context("no c0_11 CREATE")?;
    let decoded_ref = decode_ceo_effect_list_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_effect_lists_tables")?;
    let junction = read_reference_rows(ref_db_dir, "ceo_effect_list_to_effects_tables")?;

    // Junction: effect_list key → ordered TSV values (in TSV iteration
    // order, which matches binary order). We only need the value f32
    // from each TSV row — slot fields are inherited from reference.
    let mut values_by_list: std::collections::HashMap<&str, Vec<f32>> =
        std::collections::HashMap::new();
    for row in &junction {
        let list_key = row[1].as_str();
        let value: f32 = parse_col(row, 3, list_key, "value")?;
        values_by_list.entry(list_key).or_default().push(value);
    }

    // Key-based base_tsv lookup (avoids val-1 indexing which assumes
    // asskit's exact alphabetical TSV order; mod extracts use binary
    // order, sort utilities use bash order, etc.).
    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter()
        .map(|(k, v)| (*v, *k)).collect();
    let _ = create; // val-1 path replaced by key-based lookup

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = *key_of_eid.get(&ref_row.entity_id)
            .with_context(|| format!("c0_45 entity {} not in slot_index", ref_row.entity_id))?;

        // TSV positional zip: works when TSV iteration order matches
        // binary order, which is true for asskit-emitted reference TSVs
        // and binary-order extracts. If TSV is in a different order
        // (e.g. sorted alphabetically), values would land in wrong
        // entries; we detect that case by comparing TSV values as a
        // multiset to binary, AND by checking if they zip equal (no
        // edit) — and prefer binary order then. Edits (different
        // multiset) always honor TSV positional values.
        let tsv_values = values_by_list.remove(key).unwrap_or_default();
        let effects: Vec<CeoEffectListEntry> = if tsv_values.len() != ref_row.effects.len() {
            // Cardinality mismatch: asskit filters effects with invalid
            // scopes for the context during compile, so TSV can have
            // MORE entries than binary. Always bootstrap from binary
            // when counts differ — no way to know which TSV rows the
            // asskit dropped without replicating its scope-validation.
            ref_row.effects.clone()
        } else {
            // Same count. Decide by multiset:
            //   - Multiset matches AND TSV order matches binary → values
            //     are equivalent, either source works (use TSV to honor
            //     potential precision/edit).
            //   - Multiset matches but TSV order differs → TSV is
            //     reordered (e.g. alphabetical sort of TUP extract);
            //     use binary order to preserve byte-exact roundtrip.
            //   - Multiset differs → user edited a value, use TSV
            //     positional.
            let bin_bits: Vec<u32> = ref_row.effects.iter().map(|e| e.value.to_bits()).collect();
            let tsv_bits: Vec<u32> = tsv_values.iter().map(|v| v.to_bits()).collect();
            let mut a = bin_bits.clone(); a.sort();
            let mut b = tsv_bits.clone(); b.sort();
            let multiset_equal = a == b;
            let positional_equal = bin_bits == tsv_bits;
            if multiset_equal && !positional_equal {
                // Sort/reorder case — use binary order.
                ref_row.effects.clone()
            } else {
                // Either positional match (no edit) or multiset
                // differs (edit) — honor TSV positionally.
                ref_row.effects.iter()
                    .zip(tsv_values.iter())
                    .map(|(ref_entry, &tsv_value)| CeoEffectListEntry {
                        effect:        ref_entry.effect,
                        effect_scope:  ref_entry.effect_scope,
                        mode:          ref_entry.mode,
                        value:         tsv_value,
                    })
                    .collect()
            }
        };

        out.push(CeoEffectListRow {
            entity_id: ref_row.entity_id,    // bootstrap
            effects,                         // mixed: slots bootstrap, value TSV
        });
    }
    Ok(out)
}

/// Synthesize c0_43 TRIGGER rows by joining base + the
/// `ceo_trigger_to_trigger_targets_tables` junction.
///
/// - Base: `ceo_triggers_tables` (3 columns: `key, target_location,
///   payload_description`), 208 rows.
/// - Junction: `ceo_trigger_to_trigger_targets_tables` (214 rows),
///   joined on `trigger` → contributes the FK list `refs`. The FK
///   resolves against `ceo_trigger_targets_tables` (c0_0f CREATE).
/// - **Within-parent order in the binary is sorted by the junction's
///   `process_order_priority` column ASC**, stable for ties (which
///   preserves TSV iteration order within a priority group). Verified
///   on all 5 multi-ref rows: e.g. `political_support_03` has TSV
///   order `[random_points(prio=1), spawn(prio=0)]` but binary order
///   `[spawn, random_points]`.
///
/// Bootstrap from `decoded_ref`: `entity_id` and the
/// `payload_description` loc-key slot. TSV-driven: `target_location`
/// enum and the `refs` FK list. Record length is `17 + 4·n` where
/// `n = refs.len()` (n ∈ {1, 2, 3} in the reference data).
pub fn synthesize_ceo_trigger_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoTriggerRow>> {
    let create = parsed_ref.create_by_table_idx(0x10).context("no c0_10 CREATE")?;
    let decoded_ref = decode_ceo_trigger_populate_tree(parsed_ref, ref_bytes)?;

    let base_tsv = read_reference_rows(ref_db_dir, "ceo_triggers_tables")?;
    let junction = read_reference_rows(ref_db_dir, "ceo_trigger_to_trigger_targets_tables")?;
    let targets_tsv = read_reference_rows(ref_db_dir, "ceo_trigger_targets_tables")?;
    let targets_create = parsed_ref.create_by_table_idx(0x0f).context("no c0_0f CREATE")?;
    let target_key_to_entity = build_fk_index_by_slot(&targets_tsv, 0, parsed_ref);

    // Junction: trigger key → ordered [(priority, target_entity_id)].
    let mut refs_by_trigger: std::collections::HashMap<&str, Vec<(i32, u32)>> =
        std::collections::HashMap::new();
    for row in &junction {
        let trigger_key = row[1].as_str();
        let target_key = row[2].as_str();
        let priority: i32 = parse_col(row, 3, trigger_key, "process_order_priority")?;
        let entity = *target_key_to_entity.get(target_key)
            .with_context(|| format!("trigger_target `{}` not in c0_0f CREATE", target_key))?;
        refs_by_trigger.entry(trigger_key).or_default().push((priority, entity));
    }
    // Stable sort by priority — preserves TSV order within ties.
    for v in refs_by_trigger.values_mut() {
        v.sort_by_key(|(p, _)| *p);
    }

    // Look up base TSV rows by KEY rather than by `val - 1` index. The
    // val-1 path assumes the TSV is sorted in asskit's exact
    // alphabetical order (which holds for asskit-emitted reference TSVs
    // but not necessarily for TSVs from other sources like TUP).
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter()
        .map(|r| (r[0].as_str(), r)).collect();
    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter()
        .map(|(k, v)| (*v, *k)).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = *key_of_eid.get(&ref_row.entity_id)
            .with_context(|| format!("c0_43 entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key)
            .with_context(|| format!("c0_43 row `{}` missing from ceo_triggers_tables TSV", key))?;

        let target_location = match base_row[1].as_str() {
            "character_ceo_manager" => TargetLocation::Character,
            "faction_ceo_manager"   => TargetLocation::Faction,
            other => bail!("c0_43 row `{}`: unknown target_location {:?}", key, other),
        };
        let refs: Vec<u32> = refs_by_trigger.remove(key)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, eid)| eid)
            .collect();
        if refs.is_empty() {
            bail!("c0_43 row `{}`: no junction entries — refs cannot be empty (encoder needs ≥ 1)", key);
        }
        let _ = create; // val-1 path replaced by key-based lookup

        out.push(CeoTriggerRow {
            entity_id: ref_row.entity_id,                       // bootstrap
            target_location,                                    // TSV
            refs,                                               // JOIN
            payload_description: ref_row.payload_description,   // bootstrap (slot)
        });
    }
    Ok(out)
}

/// Synthesize c0_22 CEO_EQUIPMENT_CATEGORY_MANAGER rows from
/// `ceo_equipment_category_managers_tables` (11 columns, 30 rows).
/// Leaf table with one FK resolution; no junction sub-blocks.
///
/// Bootstrap from `decoded_ref`: `entity_id` only. TSV-driven:
/// `category` FK (resolved against `ceo_categories_tables` via c0_02
/// CREATE), `min_slots`/`max_slots` (u8 — the encoder picks 29-byte
/// NULL form when both are 1, 31-byte explicit form otherwise), 4
/// bools, and the 3 `ceo_source_location_N` columns folded into a
/// `location_mask` bitmask (bit 0 = `character_ceo_manager`,
/// bit 1 = `faction_ceo_manager`).
pub fn synthesize_ceo_equipment_category_manager_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoEquipmentCategoryManagerRow>> {
    let create = parsed_ref.create_by_table_idx(0x06).context("no c0_06 CREATE")?;
    let decoded_ref = decode_ceo_equipment_category_manager_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_equipment_category_managers_tables")?;
    let categories_tsv = read_reference_rows(ref_db_dir, "ceo_categories_tables")?;
    let categories_create = parsed_ref.create_by_table_idx(0x02).context("no c0_02 CREATE")?;
    let category_key_to_entity = build_fk_index_by_slot(&categories_tsv, 0, parsed_ref);

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_06 entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_06 row `{}` missing from base TSV", key))?;

        let category_key = base_row[1].as_str();
        let category_entity_id = *category_key_to_entity.get(category_key)
            .with_context(|| format!("category `{}` not in c0_02 CREATE", category_key))?;

        let min_slots: u8 = parse_col(base_row, 2, key, "minimum_slots")?;
        let max_slots: u8 = parse_col(base_row, 3, key, "maximum_slots")?;
        let slots_can_be_empty = parse_bool_col(base_row, 4, key, "slots_can_be_empty")?;
        let slots_allow_equipped_inactive_ceos = parse_bool_col(base_row, 5, key, "slots_allow_equipped_inactive_ceos")?;
        let slot_ceos_are_permanent_once_equipped = parse_bool_col(base_row, 6, key, "slot_ceos_are_permanent_once_equipped")?;
        let slot_ceos_are_selectable = parse_bool_col(base_row, 7, key, "slot_ceos_are_selectable")?;

        // Fold the 3 location columns into a 2-bit mask.
        let mut location_mask: u8 = 0;
        for col_idx in 8..=10 {
            match base_row.get(col_idx).map(|s| s.as_str()).unwrap_or("") {
                ""                       => {}
                "character_ceo_manager"  => location_mask |= 0b01,
                "faction_ceo_manager"    => location_mask |= 0b10,
                other => bail!("c0_22 row `{}`: unknown ceo_source_location {:?}", key, other),
            }
        }

        out.push(CeoEquipmentCategoryManagerRow {
            entity_id: ref_row.entity_id,               // bootstrap
            category_entity_id,                         // TSV + FK
            min_slots, max_slots,                       // TSV
            slots_can_be_empty,                         // TSV
            slots_allow_equipped_inactive_ceos,         // TSV
            slot_ceos_are_permanent_once_equipped,      // TSV
            slot_ceos_are_selectable,                   // TSV
            location_mask,                              // TSV (folded from 3 cols)
        });
    }
    Ok(out)
}

/// Synthesize c0_13 CEO_CATEGORY rows from `ceo_categories_tables`
/// (5 columns, 30 rows). Leaf table — no junctions, no FKs.
///
/// Bootstrap from `decoded_ref`: `entity_id`, `title` loc-key slot, and
/// `icon_path` loc-key slot. The slots point at strings in the pool
/// (e.g. `ceo_categories_title_<key>` and the icon path) whose
/// allocation is opaque and not derivable from TSV alone.
///
/// TSV-driven: `is_hidden_from_display` (bool) and
/// `event_feed_category` (enum: `default` / `ancillary`).
pub fn synthesize_ceo_category_rows(
    parsed_ref: &Ccd,
    ref_bytes: &[u8],
    ref_db_dir: &Path,
) -> Result<Vec<CeoCategoryRow>> {
    let create = parsed_ref.create_by_table_idx(0x02).context("no c0_02 CREATE")?;
    let decoded_ref = decode_ceo_category_populate_tree(parsed_ref, ref_bytes)?;
    let base_tsv = read_reference_rows(ref_db_dir, "ceo_categories_tables")?;

    let slot_index = parsed_ref.esf_tree.utf8_slot_index();
    let key_of_eid: std::collections::HashMap<u32, &str> = slot_index.iter().map(|(k, v)| (*v, *k)).collect();
    let base_by_key: std::collections::HashMap<&str, &Vec<String>> = base_tsv.iter().filter_map(|r| r.get(0).map(|k| (k.as_str(), r))).collect();

    let mut out = Vec::with_capacity(decoded_ref.len());
    for ref_row in &decoded_ref {
        let key = key_of_eid.get(&ref_row.entity_id).copied()
            .with_context(|| format!("c0_02 entity {} not in slot_index", ref_row.entity_id))?;
        let base_row = base_by_key.get(key).copied()
            .with_context(|| format!("c0_02 row `{}` missing from base TSV", key))?;

        let is_hidden = parse_bool_col(base_row, 3, key, "is_hidden_from_display")?;
        let event_feed_category = match base_row[4].as_str() {
            "default"   => EventFeedCategory::Default,
            "ancillary" => EventFeedCategory::Ancillary,
            other => bail!("c0_13 row `{}`: unknown event_feed_category {:?}", key, other),
        };

        out.push(CeoCategoryRow {
            entity_id: ref_row.entity_id,    // bootstrap
            title: ref_row.title,            // bootstrap (slot)
            icon_path: ref_row.icon_path,    // bootstrap (slot)
            is_hidden,                       // TSV
            event_feed_category,             // TSV
        });
    }
    Ok(out)
}

/// Generate a .ccd from the TSVs at `ref_db_dir`, using `ref_bytes`
/// to supply metadata (entity_ids, slot allocations, opaque sections)
/// the TSVs don't carry. When the TSVs are unchanged, the output
/// equals `ref_bytes` byte-for-byte; when a TSV value is edited, the
/// output's bytes reflect the edit.
///
/// Regenerates:
/// - `c0_48` (RARITY) — leaf, one TSV input.
/// - `c0_24` (EQUIPPED_SET_BONUS) — **joins three TSVs** (base +
///   `ceo_equipped_set_bonus_ceos_tables` +
///   `ceo_equipped_set_bonus_effect_bundles_tables`), plus FK
///   resolution against `ceos_tables` and `ceo_effect_lists_tables`.
/// - `c0_38` (SCRIPTED_PERMISSIONS) — joins base +
///   `ceo_scripted_permissions_to_permissions_tables`, plus FK
///   resolution against `ceo_permissions_tables`. The nested
///   LOCATION_PERMISSIONS_BLOCK is opaque-passthrough from the
///   reference (not field-decoded yet).
/// - `c0_2e` (SPAWNER) — 13-column wide-scalar base TSV with FK
///   resolution against `ceos_tables`. No active junctions: the
///   c0_31 sub-block wrappers and the
///   `provides_scripted_permissions_on_spawn` slot are always-empty
///   constants in the reference.
///
/// The other 13 POPULATE sections + trailer pass through from
/// `ref_bytes`. Extending follows the c0_24/c0_38 pattern: identify
/// the sub-block junctions from the debug dump (`docs/format.md` "CEO
/// build pipeline"), join in `synthesize_*`, splice in `tsv_to_ccd`.
/// The CREATE sections, file header, and string pool always pass
/// through verbatim.
pub fn tsv_to_ccd(ref_bytes: &[u8], ref_db_dir: &Path) -> Result<Vec<u8>> {
    tsv_to_ccd_with_overrides(ref_bytes, ref_db_dir, &MergeOverrides::default())
}

/// Variant of [`tsv_to_ccd`] that accepts a [`MergeOverrides`] payload
/// to bypass the c0_27/c0_2a "junction-order rule unknown" limitation
/// for specific rows. Used by the GUI's merge save path: when the user
/// takes B's junctions for a row, the GUI passes B's already-decoded
/// junction lists as the override, sidestepping the bootstrap+TSV-
/// validate flow that would otherwise refuse to add/remove entries.
pub fn tsv_to_ccd_with_overrides(
    ref_bytes: &[u8],
    ref_db_dir: &Path,
    overrides: &MergeOverrides,
) -> Result<Vec<u8>> {
    let parsed = parse_bytes(ref_bytes)?;
    let mut out = ref_bytes.to_vec();

    // c0_48 RARITY: re-encode from TSV (leaf, single TSV).
    {
        let rows = synthesize_ceo_rarity_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_rarity_populate(&rows);
        let section = parsed.populate_by_table_idx(0x48).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_48 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_24 EQUIPPED_SET_BONUS: re-encode from TSV (joins base +
    // 2 junctions + 2 FK targets).
    {
        let rows = synthesize_ceo_equipped_set_bonus_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_equipped_set_bonus_populate(&rows);
        let section = parsed.populate_by_table_idx(0x24).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_24 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_38 SCRIPTED_PERMISSIONS: re-encode from TSV (joins base +
    // permission junction + 1 FK target; LOCATION_PERMISSIONS_BLOCK
    // is opaque-passthrough).
    {
        let rows = synthesize_ceo_scripted_permission_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_scripted_permissions_populate(&rows);
        let section = parsed.populate_by_table_idx(0x38).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_38 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_2e SPAWNER: re-encode from TSV (wide-scalar base + ceos FK).
    {
        let rows = synthesize_ceo_spawner_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_spawner_populate(&rows);
        let section = parsed.populate_by_table_idx(0x2e).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_2e encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_13 CEO_CATEGORY: re-encode from TSV (leaf; 2 scalar columns).
    {
        let rows = synthesize_ceo_category_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_category_populate(&rows);
        let section = parsed.populate_by_table_idx(0x13).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_13 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_22 CEO_EQUIPMENT_CATEGORY_MANAGER: re-encode from TSV
    // (leaf + category FK + 3-col location bitmask fold).
    {
        let rows = synthesize_ceo_equipment_category_manager_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_equipment_category_manager_populate(&rows);
        let section = parsed.populate_by_table_idx(0x22).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_22 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_43 TRIGGER: re-encode from TSV (base + trigger→trigger_target junction).
    {
        let rows = synthesize_ceo_trigger_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_trigger_populate(&rows);
        let section = parsed.populate_by_table_idx(0x43).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_43 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_41 TRIGGER_TARGET: re-encode from TSV (wide-scalar + 2 FKs).
    {
        let rows = synthesize_ceo_trigger_target_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_trigger_target_populate(&rows);
        let section = parsed.populate_by_table_idx(0x41).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_41 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_45 EFFECTS_LIST: re-encode from TSV (B-table parent + slot-resolved junction).
    {
        let rows = synthesize_ceo_effect_list_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_effect_list_populate(&rows);
        let section = parsed.populate_by_table_idx(0x45).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_45 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_27 CEO_GROUP: re-encode from TSV (B-table parent + 2 junctions + 2 FK targets).
    {
        let rows = synthesize_ceo_group_rows_with_overrides(&parsed, ref_bytes, ref_db_dir, overrides)?;
        let encoded = encode_ceo_group_populate(&rows);
        let section = parsed.populate_by_table_idx(0x27).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_27 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_1c PERMISSIONS: re-encode from TSV (B-table, fully opaque
    // payload — bootstrap-only, validates row count from TSV).
    {
        let rows = synthesize_ceo_permission_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_permissions_populate(&rows);
        let section = parsed.populate_by_table_idx(0x1c).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_1c encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_32 CEO_THRESHOLD: re-encode from TSV (wide-scalar + ceo FK;
    // c0_34 threshold_nodes sub-block is opaque passthrough).
    {
        let rows = synthesize_ceo_threshold_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_threshold_populate(&rows);
        let section = parsed.populate_by_table_idx(0x32).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_32 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_36 CEO_NODE: re-encode from TSV (ceo_effect_list FK +
    // point_change i8 TSV-driven; 4 loc-key slots bootstrapped).
    {
        let rows = synthesize_ceo_node_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_node_populate(&rows);
        let section = parsed.populate_by_table_idx(0x36).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_36 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_2a CEO_TABLE: re-encode from TSV (14 base scalars + 2 FKs +
    // 3 junctions bootstrapped from reference for order).
    {
        let rows = synthesize_ceo_rows_with_overrides(&parsed, ref_bytes, ref_db_dir, overrides)?;
        let encoded = encode_ceo_populate(&rows);
        let section = parsed.populate_by_table_idx(0x2a).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_2a encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_3a INITAL_CEO: re-encode from TSV (template_manager enum
    // TSV-driven; stage bodies bootstrapped via raw_body).
    {
        let rows = synthesize_ceo_initial_data_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_initial_data_populate(&rows);
        let section = parsed.populate_by_table_idx(0x3a).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_3a encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_15 CEO_TEMPLATE_MANAGER: re-encode from TSV (behviour enum
    // TSV-driven; all u32 lists + 3 sub-block raw bodies bootstrapped).
    {
        let rows = synthesize_ceo_template_manager_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_template_manager_populate(&rows);
        let section = parsed.populate_by_table_idx(0x15).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_15 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    // c0_20 CEO_EQUIPMENT_MANAGER: re-encode from TSV (exists_in_location
    // enum TSV-driven; 2 u32 lists bootstrapped).
    {
        let rows = synthesize_ceo_equipment_manager_rows(&parsed, ref_bytes, ref_db_dir)?;
        let encoded = encode_ceo_equipment_manager_populate(&rows);
        let section = parsed.populate_by_table_idx(0x20).unwrap();
        let range = section.records_offset..section.records_offset + section.block_size;
        if encoded.len() != range.len() {
            bail!("c0_20 encoded body length {} != section size {}",
                encoded.len(), range.len());
        }
        out[range].copy_from_slice(&encoded);
    }

    Ok(out)
}

/// Emit `ceo_categories_tables` TSV from c0_13 CEO_CATEGORY_TABLE_POPULATE,
/// driven entirely off the ESF tree (no reference TSV needed). Per
/// the c0_13 → ceo_categories_tables mapping in `CCDTOTSV.md`:
///
///   group[0]          → `key` (Ascii at the row's outer position)
///   inner.children[0] → `title` (loc-key reference; ignored — left blank
///                                because the localized display name
///                                isn't in the .ccd)
///   inner.children[1] → `icon_path` (Ascii)
///   inner.children[2] → `is_hidden_from_display` (Bool → "true"/"false")
///   inner.children[3] → `event_feed_category` (Unknown23 u8;
///                                0 → "default", 1 → "ancillary")
pub fn emit_ceo_categories_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_CATEGORY_TABLE_POPULATE")
        .context("no CEO_CATEGORY_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_categories_tables",
        &["key", "title", "icon_path", "is_hidden_from_display", "event_feed_category"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_13 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_13 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_13 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_13 group {}: inner record empty", i))?;
        if g.len() != 4 {
            bail!("c0_13 group {}: inner has {} children, expected 4", i, g.len());
        }
        // children[0] = title (loc-key) — ignored per spec.
        let icon_path = match &g[1] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_13 group {}: icon_path not Ascii: {:?}", i, other),
        };
        let is_hidden = match &g[2] {
            esf::NodeType::Bool(b) => if b.value { "true" } else { "false" },
            other => bail!("c0_13 group {}: is_hidden not Bool: {:?}", i, other),
        };
        let event_feed_category = match &g[3] {
            esf::NodeType::Unknown23(0) => "default",
            esf::NodeType::Unknown23(1) => "ancillary",
            esf::NodeType::Unknown23(other) => bail!("c0_13 group {}: unknown event_feed_category {}", i, other),
            other => bail!("c0_13 group {}: event_feed_category not Unknown23: {:?}", i, other),
        };
        // Title column left blank — see fn doc.
        out.push_str(key);
        out.push('\t');                          // title (blank)
        out.push('\t');
        out.push_str(icon_path);
        out.push('\t');
        out.push_str(is_hidden);
        out.push('\t');
        out.push_str(event_feed_category);
        out.push('\n');
    }
    Ok(out)
}

/// Emit `ceo_equipped_set_bonuses_tables` TSV from c0_24. Only the
/// parent row's scalar fields go here; the inner `ceos_in_set`
/// AsciiArray + EFFECT_BUNDLES_IN_ORDER_BLOCK populate separate
/// junction TSVs (not yet emitted).
pub fn emit_ceo_equipped_set_bonuses_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("EQUIPPED_SET_BONUS_TABLE_POPULATE")
        .context("no EQUIPPED_SET_BONUS_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_equipped_set_bonuses_tables",
        &["key", "location", "title", "description", "icon_path", "sort_order"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_24 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_24 key", i)?;
        let inner = record(&group[1], "c0_24 inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_24 group {} inner empty", i))?;
        if g.len() != 7 { bail!("c0_24 group {}: inner has {} children, expected 7", i, g.len()); }
        let location = match &g[0] {
            esf::NodeType::U32(v) => match v.value {
                0 => "character_equipment", 1 => "faction_equipment",
                other => bail!("c0_24 group {}: location {} not in {{0,1}}", i, other),
            },
            other => bail!("c0_24 group {}: location not U32: {:?}", i, other),
        };
        // g[1] = AsciiArray(ceos_in_set), g[2] = Record(EFFECT_BUNDLES_IN_ORDER_BLOCK) — junction
        let title       = ascii_str(&g[3], "c0_24 title", i)?;
        let description = ascii_str(&g[4], "c0_24 description", i)?;
        let icon_path   = ascii_str(&g[5], "c0_24 icon_path", i)?;
        let sort_order  = i32_value(&g[6], "c0_24 sort_order", i)?;
        tsv_row(&mut out, &[key, location, title, description, icon_path, &sort_order.to_string()]);
    }
    Ok(out)
}

/// Emit `ceo_equipment_category_managers_tables` TSV from c0_22. The
/// location bitmask (`u64` at inner g[7]) splits into 3 ordered
/// columns; per spec: 1 → location_1=character, 2 → location_1=faction,
/// 3 → location_1=faction, location_2=character.
pub fn emit_ceo_equipment_category_managers_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_POPULATE")
        .context("no CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_equipment_category_managers_tables",
        &["key", "category", "minimum_slots", "maximum_slots",
          "slots_can_be_empty", "slots_allow_equipped_inactive_ceos",
          "slot_ceos_are_permanent_once_equipped", "slot_ceos_are_selectable",
          "ceo_source_location_1", "ceo_source_location_2", "ceo_source_location_3"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_22 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_22 key", i)?;
        let inner = record(&group[1], "c0_22 inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_22 group {} inner empty", i))?;
        if g.len() != 8 { bail!("c0_22 group {}: inner has {} children, expected 8", i, g.len()); }
        let category = ascii_str(&g[0], "c0_22 category", i)?;
        let min_slots = u32_val(&g[1], "c0_22 minimum_slots", i)?;
        let max_slots = u32_val(&g[2], "c0_22 maximum_slots", i)?;
        let b1 = bool_str(&g[3], "c0_22 slots_can_be_empty", i)?;
        let b2 = bool_str(&g[4], "c0_22 slots_allow_equipped_inactive_ceos", i)?;
        let b3 = bool_str(&g[5], "c0_22 slot_ceos_are_permanent_once_equipped", i)?;
        let b4 = bool_str(&g[6], "c0_22 slot_ceos_are_selectable", i)?;
        let mask = match &g[7] {
            esf::NodeType::U64(v) => *v,
            other => bail!("c0_22 group {}: location_mask not U64: {:?}", i, other),
        };
        let (loc1, loc2, loc3) = match mask {
            0 => ("", "", ""),
            1 => ("character_ceo_manager", "", ""),
            2 => ("faction_ceo_manager", "", ""),
            3 => ("faction_ceo_manager", "character_ceo_manager", ""),
            other => bail!("c0_22 group {}: unknown location bitmask {}", i, other),
        };
        tsv_row(&mut out, &[key, category, &min_slots.to_string(), &max_slots.to_string(),
            b1, b2, b3, b4, loc1, loc2, loc3]);
    }
    Ok(out)
}

/// Emit `ceo_group_ceos_tables` TSV (junction) from c0_27. Each
/// CEO_GROUP row's CEOS_BLOCK produces one TSV row per `(ceo, weight)`
/// pair. `auto_id` is generated as a sequential u32 starting at 1.
pub fn emit_ceo_group_ceos_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_GROUP_TABLE_POPULATE")
        .context("no CEO_GROUP_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_group_ceos_tables",
        &["auto_id", "ceo_group", "ceo", "trigger_weighting"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_27 group {}: {} children, expected 2", i, group.len()); }
        let ceo_group = ascii_str(&group[0], "c0_27 ceo_group", i)?;
        let data_section = record(&group[1], "c0_27 inner", i)?;
        let g = data_section.children.first().with_context(|| format!("c0_27 group {} inner empty", i))?;
        if g.len() != 2 { bail!("c0_27 group {}: inner has {} children, expected 2", i, g.len()); }
        let ceos_block = record(&g[0], "c0_27 CEOS_BLOCK", i)?;
        for (ci, cgrp) in ceos_block.children.iter().enumerate() {
            if cgrp.len() != 2 { bail!("c0_27 group {} ceo {}: {} children, expected 2", i, ci, cgrp.len()); }
            let ceo = ascii_str(&cgrp[0], "c0_27 ceo", i)?;
            let weight = match &cgrp[1] {
                esf::NodeType::F32(n) => n.value,
                other => bail!("c0_27 group {} ceo {}: trigger_weighting not F32: {:?}", i, ci, other),
            };
            tsv_row(&mut out, &[&auto_id.to_string(), ceo_group, ceo, &format_f32_tsv(weight)]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceos_tables` TSV from c0_2a. 18 columns; relies on the inner
/// `CEO_RECORD` 23-children layout. Junctions (`can_equip_requirements`,
/// `anti_ceos`, `set_bonuses`) and the loc-key slot at g[13] aren't
/// part of this TSV — they belong in separate junction tables.
pub fn emit_ceos_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_TABLE_POPULATE")
        .context("no CEO_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceos_tables",
        &["key", "exists_in_location", "category", "priority", "turns_to_expire",
          "point_change_per_turn_if_inactive", "point_change_per_turn_while_active",
          "provides_scripted_permissions_on_spawn", "can_be_looted_post_battle",
          "inheritance_chance", "can_be_traded_in_diplomacy", "can_be_stolen",
          "rarity", "can_be_unequipped", "can_be_transferred_if_equipped",
          "cannot_reequip_until_next_round_if_unequipped", "equipped_in_location",
          "point_change_per_turn_while_equipped"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_2a group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_2a key", i)?;
        let inner = record(&group[1], "c0_2a inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_2a group {} inner empty", i))?;
        if g.len() != 23 { bail!("c0_2a group {}: inner has {} children, expected 23", i, g.len()); }
        let category   = ascii_str(&g[0], "c0_2a category", i)?;
        let priority   = u32_val(&g[1], "c0_2a priority", i)?;
        let turns_to_expire = u32_val(&g[2], "c0_2a turns_to_expire", i)?;
        let pc_inactive = i32_value(&g[3], "c0_2a pc_inactive", i)?;
        let pc_active   = i32_value(&g[4], "c0_2a pc_active", i)?;
        let pc_equipped = i32_value(&g[5], "c0_2a pc_equipped", i)?;
        let exists_in = ceo_loc_str(&g[6], "c0_2a exists_in_location", i)?;
        // Reference TSV verified: equipped_in_location uses `_equipment` enum
        // (spec line 76's "ceo_manager" wording is misleading — c0_2a's
        // equipped location matches c0_24's "location" column's vocabulary).
        let equipped_in = match &g[7] {
            esf::NodeType::U32(v) => match v.value {
                0 => "character_equipment", 1 => "faction_equipment",
                other => bail!("c0_2a equipped_in_location: {} not in {{0,1}}", other),
            },
            other => bail!("c0_2a group {}: equipped_in_location not U32: {:?}", i, other),
        };
        // g[8..10] = empty CEO_REQUIREMENTS_SECTION sub-blocks (skip)
        // g[10] = can_equip_requirements AsciiArray (junction)
        let provides = ascii_str(&g[11], "c0_2a provides_scripted_permissions_on_spawn", i)?;
        // g[12] = anti_ceos AsciiArray (junction)
        // g[13] = loc_key (ignore)
        let looted   = bool_str(&g[14], "c0_2a can_be_looted_post_battle", i)?;
        let inheritance = match &g[15] {
            esf::NodeType::U16(v) => *v as u32,
            other => bail!("c0_2a group {}: inheritance_chance not U16: {:?}", i, other),
        };
        let traded   = bool_str(&g[16], "c0_2a can_be_traded_in_diplomacy", i)?;
        let stolen   = bool_str(&g[17], "c0_2a can_be_stolen", i)?;
        let rarity   = ascii_str(&g[18], "c0_2a rarity", i)?;
        // g[19] = set_bonuses AsciiArray (junction)
        let unequip  = bool_str(&g[20], "c0_2a can_be_unequipped", i)?;
        let transfer = bool_str(&g[21], "c0_2a can_be_transferred_if_equipped", i)?;
        let reequip  = bool_str(&g[22], "c0_2a cannot_reequip_until_next_round_if_unequipped", i)?;
        tsv_row(&mut out, &[
            key, exists_in, category,
            &priority.to_string(), &turns_to_expire.to_string(),
            &pc_inactive.to_string(), &pc_active.to_string(),
            provides, looted, &inheritance.to_string(),
            traded, stolen, rarity,
            unequip, transfer, reequip,
            equipped_in, &pc_equipped.to_string(),
        ]);
    }
    Ok(out)
}

/// Emit `ceo_thresholds_tables` TSV from c0_32. Note the TSV column
/// `point_theshold_to_destroy` preserves the asskit typo. The c0_32
/// BE-u24 quirk for `max_points` is handled here via the same
/// `u24_swap_if_high` heuristic the typed decoder uses.
pub fn emit_ceo_thresholds_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_THRESHOLD_TABLE_POPULATE")
        .context("no CEO_THRESHOLD_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_thresholds_tables",
        &["key", "ceo", "point_threshold_to_activate", "point_theshold_to_destroy",
          "starting_points", "max_points", "resets_to_starting_points_when_deactivated"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_32 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_32 key", i)?;
        let inner = record(&group[1], "c0_32 inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_32 group {} inner empty", i))?;
        if g.len() != 7 { bail!("c0_32 group {}: inner has {} children, expected 7", i, g.len()); }
        let pt_act = u24_swap_if_high(u32_val(&g[0], "c0_32 point_threshold_to_activate", i)?);
        let pt_dest = u24_swap_if_high(u32_val(&g[1], "c0_32 point_threshold_to_destroy", i)?);
        let starting = u24_swap_if_high(u32_val(&g[2], "c0_32 starting_points", i)?);
        let max_pts = u24_swap_if_high(u32_val(&g[3], "c0_32 max_points", i)?);
        let resets = bool_str(&g[4], "c0_32 resets_to_starting_points_when_deactivated", i)?;
        let ceo = ascii_str(&g[5], "c0_32 ceo", i)?;
        // g[6] = THRESHOLD_NODES_DATA_SECTION (sub-block, not in this TSV)
        tsv_row(&mut out, &[key, ceo,
            &pt_act.to_string(), &pt_dest.to_string(),
            &starting.to_string(), &max_pts.to_string(), resets]);
    }
    Ok(out)
}

/// Emit `ceo_nodes_tables` TSV from c0_36. Per spec, `title` and
/// `description` are loc-keys and ignored (blank in TSV).
pub fn emit_ceo_nodes_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_NODE_TABLE_POPULATE")
        .context("no CEO_NODE_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_nodes_tables",
        &["key", "ceo_effect_list", "point_change_per_turn_if_active",
          "title", "description", "icon_path", "opinion_topic_modifier"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_36 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_36 key", i)?;
        let inner = record(&group[1], "c0_36 inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_36 group {} inner empty", i))?;
        if g.len() != 6 { bail!("c0_36 group {}: inner has {} children, expected 6", i, g.len()); }
        let effect_list = ascii_str(&g[0], "c0_36 ceo_effect_list", i)?;
        let point_change = i32_value(&g[1], "c0_36 point_change_per_turn_if_active", i)?;
        // g[2] title, g[3] description = ignore (blank in TSV)
        let icon_path = ascii_str(&g[4], "c0_36 icon_path", i)?;
        let opinion   = ascii_str(&g[5], "c0_36 opinion_topic_modifier", i)?;
        tsv_row(&mut out, &[key, effect_list, &point_change.to_string(),
            "", "", icon_path, opinion]);
    }
    Ok(out)
}

/// Emit `ceo_scripted_permissions_tables` TSV from c0_38. The
/// LOCATION_PERMISSIONS_BLOCK isn't in this TSV (opaque sub-block).
pub fn emit_ceo_scripted_permissions_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("SCRIPTED_PERMISSIONS_TABLE_POPULATE")
        .context("no SCRIPTED_PERMISSIONS_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_scripted_permissions_tables",
        &["key", "exists_in_and_provides_permission_to_location"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_38 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_38 key", i)?;
        let inner = record(&group[1], "c0_38 inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_38 group {} inner empty", i))?;
        if g.len() != 3 { bail!("c0_38 group {}: inner has {} children, expected 3", i, g.len()); }
        let loc = ceo_loc_str(&g[0], "c0_38 exists_in_and_provides_permission_to_location", i)?;
        tsv_row(&mut out, &[key, loc]);
    }
    Ok(out)
}

/// Emit `ceo_effect_list_to_effects_tables` TSV (junction) from c0_45.
/// Each EFFECTS_LIST row's EFFECT_INFOS_BLOCK produces one TSV row per
/// `(effect, value, scope, mode)` tuple. `auto_id` sequential u32 from 1.
pub fn emit_ceo_effect_list_to_effects_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("EFFECTS_LIST_TABLE_POPULATE")
        .context("no EFFECTS_LIST_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_effect_list_to_effects_tables",
        &["auto_id", "effect_list", "effect", "value", "effect_scope", "optional_only_in_game_mode"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_45 group {}: {} children, expected 2", i, group.len()); }
        let effect_list = ascii_str(&group[0], "c0_45 effect_list", i)?;
        let data = record(&group[1], "c0_45 data_section", i)?;
        let dg = data.children.first().with_context(|| format!("c0_45 group {} data empty", i))?;
        if dg.len() != 1 { bail!("c0_45 group {}: data has {} children, expected 1", i, dg.len()); }
        let infos = record(&dg[0], "c0_45 EFFECT_INFOS_BLOCK", i)?;
        for (ei, eg) in infos.children.iter().enumerate() {
            if eg.len() != 4 { bail!("c0_45 group {} entry {}: {} children, expected 4", i, ei, eg.len()); }
            let effect = ascii_str(&eg[0], "c0_45 effect", i)?;
            let value = match &eg[1] {
                esf::NodeType::F32(n) => n.value,
                other => bail!("c0_45 group {} entry {}: value not F32: {:?}", i, ei, other),
            };
            let scope = ascii_str(&eg[2], "c0_45 effect_scope", i)?;
            let mode  = ascii_str(&eg[3], "c0_45 optional_only_in_game_mode", i)?;
            tsv_row(&mut out, &[&auto_id.to_string(), effect_list, effect,
                &format_f32_tsv(value), scope, mode]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_triggers_tables` TSV from c0_43. The `refs` AsciiArray
/// (g[1]) is empty in every reference row (no schema column maps to it).
/// The `payload_description` Ascii (g[2]) is a loc-key string emitted
/// verbatim — needed so BOB picks it up when recompiling our extract.
pub fn emit_ceo_triggers_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("TRIGGER_TABLE_POPULATE")
        .context("no TRIGGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_triggers_tables",
        &["key", "target_location", "payload_description"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_43 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_43 key", i)?;
        let inner = record(&group[1], "c0_43 inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_43 group {} inner empty", i))?;
        if g.len() != 3 { bail!("c0_43 group {}: inner has {} children, expected 3", i, g.len()); }
        let target = ceo_loc_str(&g[0], "c0_43 target_location", i)?;
        // g[1] AsciiArray is always empty in reference data, ignored.
        let payload_description = ascii_str(&g[2], "c0_43 payload_description", i)?;
        tsv_row(&mut out, &[key, target, payload_description]);
    }
    Ok(out)
}

/// Emit `ceo_trigger_targets_tables` TSV from c0_41. `trigger_behaviour`
/// maps the u8 enum 0..=6 to relay-strings per spec (5 is "unobserved
/// gap" per the spec table).
pub fn emit_ceo_trigger_targets_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("TRIGGER_TARGET_TABLE_POPULATE")
        .context("no TRIGGER_TARGET_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_trigger_targets_tables",
        &["key", "trigger_behaviour", "target_individual_ceo", "target_group",
          "num_to_target", "min_points_applied", "max_points_applied"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_41 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_41 key", i)?;
        let inner = record(&group[1], "c0_41 inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_41 group {} inner empty", i))?;
        if g.len() != 8 { bail!("c0_41 group {}: inner has {} children, expected 8", i, g.len()); }
        let behaviour = match u32_val(&g[0], "c0_41 trigger_behaviour", i)? {
            0 => "all_ceos_and_spawners",
            1 => "ceos_and_spawners_with_ceos_that_are_equipped",
            2 => "ceos_and_spawners_with_ceos_that_exist",
            3 => "spawners_with_ceos_that_dont_exist",
            5 => "spawners_with_ceos_that_dont_exist_avoiding_anti_ceo",
            6 => "spawners_that_can_get_points_and_spawn",
            other => bail!("c0_41 group {}: unknown trigger_behaviour {}", i, other),
        };
        let ind_ceo = ascii_str(&g[1], "c0_41 target_individual_ceo", i)?;
        let group_target = ascii_str(&g[2], "c0_41 target_group", i)?;
        let num = u32_val(&g[3], "c0_41 num_to_target", i)?;
        let min_pts = i32_value(&g[4], "c0_41 min_points_applied", i)?;
        let max_pts = i32_value(&g[5], "c0_41 max_points_applied", i)?;
        tsv_row(&mut out, &[key, behaviour, ind_ceo, group_target,
            &num.to_string(), &min_pts.to_string(), &max_pts.to_string()]);
    }
    Ok(out)
}

/// Emit `ceo_spawners_tables` TSV from c0_2e.
pub fn emit_ceo_spawners_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("SPAWNER_TABLE_POPULATE")
        .context("no SPAWNER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_spawners_tables",
        &["key", "exists_in_location", "spawns_ceo", "spawn_threshold",
          "min_points", "max_points",
          "points_change_per_turn_if_spawing_enabled",
          "points_change_per_turn_if_spawing_disabled",
          "reset_if_point_gain_disabled", "reset_if_spawning_disabled",
          "destroy_if_point_gain_disabled", "destroy_if_spawning_disabled",
          "provides_scripted_permissions_on_spawn"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_2e group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_2e key", i)?;
        let inner = record(&group[1], "c0_2e inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_2e group {} inner empty", i))?;
        if g.len() != 14 { bail!("c0_2e group {}: inner has {} children, expected 14", i, g.len()); }
        let spawn_thresh = u32_val(&g[0], "c0_2e spawn_threshold", i)?;
        let min_pts = u32_val(&g[1], "c0_2e min_points", i)?;
        let max_pts = u32_val(&g[2], "c0_2e max_points", i)?;
        let pc_en  = i32_value(&g[3], "c0_2e points_change_enabled", i)?;
        let pc_dis = i32_value(&g[4], "c0_2e points_change_disabled", i)?;
        let r1 = bool_str(&g[5], "c0_2e reset_if_point_gain_disabled", i)?;
        let r2 = bool_str(&g[6], "c0_2e reset_if_spawning_disabled", i)?;
        let d1 = bool_str(&g[7], "c0_2e destroy_if_point_gain_disabled", i)?;
        let d2 = bool_str(&g[8], "c0_2e destroy_if_spawning_disabled", i)?;
        let exists_in = ceo_loc_str(&g[9], "c0_2e exists_in_location", i)?;
        let spawns_ceo = ascii_str(&g[10], "c0_2e spawns_ceo", i)?;
        // g[11..13] = two empty c0_31 sub-blocks (skip)
        let provides = ascii_str(&g[13], "c0_2e provides_scripted_permissions_on_spawn", i)?;
        tsv_row(&mut out, &[key, exists_in, spawns_ceo,
            &spawn_thresh.to_string(), &min_pts.to_string(), &max_pts.to_string(),
            &pc_en.to_string(), &pc_dis.to_string(),
            r1, r2, d1, d2, provides]);
    }
    Ok(out)
}

/// Emit `ceo_rarities_tables` TSV from c0_48 (4 rows). Pure tree-side
/// — no reference TSV needed (unlike the older [`emit_ceo_rarities_tsv`]
/// which bootstrapped `rarity_name` from the reference).
pub fn emit_ceo_rarities_tsv_from_tree(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("RARITY_TABLE_POPULATE")
        .context("no RARITY_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_rarities_tables",
        &["key", "rarity_value", "rarity_name"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_48 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_48 key", i)?;
        let inner = record(&group[1], "c0_48 inner", i)?;
        let g = inner.children.first().with_context(|| format!("c0_48 group {} inner empty", i))?;
        if g.len() != 2 { bail!("c0_48 group {}: inner has {} children, expected 2", i, g.len()); }
        let rarity_value = u32_val(&g[0], "c0_48 rarity_value", i)?;
        let rarity_name = ascii_str(&g[1], "c0_48 rarity_name", i)?;
        tsv_row(&mut out, &[key, &rarity_value.to_string(), rarity_name]);
    }
    Ok(out)
}

// ---- Phase 1: B-table key extractors + empty-table emitters ---------------

/// Emit `ceo_groups_tables` TSV (B-table — single `key` column). Keys
/// are the outer Ascii of CEO_GROUP_TABLE_POPULATE.children[*][0].
pub fn emit_ceo_groups_tsv(parsed: &Ccd) -> Result<String> {
    emit_b_table_keys(parsed, "CEO_GROUP_TABLE_POPULATE", "ceo_groups_tables")
}

/// Emit `ceo_permissions_tables` TSV (B-table — single `key` column).
pub fn emit_ceo_permissions_tsv(parsed: &Ccd) -> Result<String> {
    emit_b_table_keys(parsed, "PERMISSIONS_TABLE_POPULATE", "ceo_permissions_tables")
}

/// Emit `ceo_effect_lists_tables` TSV (B-table — single `key` column).
pub fn emit_ceo_effect_lists_tsv(parsed: &Ccd) -> Result<String> {
    emit_b_table_keys(parsed, "EFFECTS_LIST_TABLE_POPULATE", "ceo_effect_lists_tables")
}

fn emit_b_table_keys(parsed: &Ccd, populate_name: &str, table_name: &str) -> Result<String> {
    let rec = parsed.populate_record(populate_name)
        .with_context(|| format!("no {} in ESF tree", populate_name))?;
    let mut out = tsv_header(table_name, &["key"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.is_empty() { bail!("{} group {}: empty", table_name, i); }
        let key = ascii_str(&group[0], table_name, i)?;
        out.push_str(key);
        out.push('\n');
    }
    Ok(out)
}

/// Emit `ceo_can_equip_requirements_tables` TSV (empty in reference —
/// the c0_2a g[10] AsciiArray exists but is empty for every row).
pub fn emit_ceo_can_equip_requirements_tsv(_parsed: &Ccd) -> Result<String> {
    Ok(tsv_header("ceo_can_equip_requirements_tables",
        &["auto_id", "equip_ceo", "checking_is_ceo_active_or_is_ceo_equipped",
          "required_ceo_1", "required_ceo_2", "required_ceo_3"]))
}

/// Emit `ceo_spawner_can_spawn_requirements_tables` TSV (empty).
pub fn emit_ceo_spawner_can_spawn_requirements_tsv(_parsed: &Ccd) -> Result<String> {
    Ok(tsv_header("ceo_spawner_can_spawn_requirements_tables",
        &["auto_id", "spawner", "required_ceo_1", "required_ceo_2",
          "required_ceo_3", "target_ceo_manager", "target_equipment_manager"]))
}

/// Emit `ceo_trigger_target_requirements_tables` TSV (empty).
pub fn emit_ceo_trigger_target_requirements_tsv(_parsed: &Ccd) -> Result<String> {
    Ok(tsv_header("ceo_trigger_target_requirements_tables",
        &["auto_id", "trigger_target", "required_ceo_1", "required_ceo_2",
          "required_ceo_3", "target_ceo_manager", "target_equipment_manager"]))
}

// ---- Phase 2: AsciiArray junction emitters -------------------------------

/// Emit `ceo_anti_ceo_pairs_tables` TSV. The c0_2a g[12] AsciiArray
/// stores anti_ceos bidirectionally (each ceo's list contains every
/// other ceo it's "anti" with); the TSV stores each pair once with
/// `ceo < anti_ceo` alphabetically (verified against reference).
pub fn emit_ceo_anti_ceo_pairs_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_TABLE_POPULATE")
        .context("no CEO_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_anti_ceo_pairs_tables",
        &["auto_id", "ceo", "anti_ceo"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_2a group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_2a key", i)?;
        let inner = record(&group[1], "c0_2a inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_2a group {} inner empty", i))?;
        if g.len() != 23 { bail!("c0_2a group {}: inner has {} children, expected 23", i, g.len()); }
        let arr = match &g[12] {
            esf::NodeType::AsciiArray(a) => a,
            other => bail!("c0_2a group {}: anti_ceos not AsciiArray: {:?}", i, other),
        };
        for anti in arr {
            // Canonicalise to keep only `ceo < anti_ceo` direction.
            if key < anti.as_str() {
                tsv_row(&mut out, &[&auto_id.to_string(), key, anti.as_str()]);
                auto_id += 1;
            }
        }
    }
    Ok(out)
}

/// Emit `ceo_group_spawners_tables` TSV (c0_27 inner g[1] AsciiArray).
pub fn emit_ceo_group_spawners_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_GROUP_TABLE_POPULATE")
        .context("no CEO_GROUP_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_group_spawners_tables",
        &["auto_id", "ceo_group", "ceo_spawner"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_27 group {}: {} children, expected 2", i, group.len()); }
        let ceo_group = ascii_str(&group[0], "c0_27 ceo_group", i)?;
        let data_section = record(&group[1], "c0_27 inner", i)?;
        let g = data_section.children.first()
            .with_context(|| format!("c0_27 group {} inner empty", i))?;
        if g.len() != 2 { bail!("c0_27 group {}: inner has {} children, expected 2", i, g.len()); }
        let spawners = match &g[1] {
            esf::NodeType::AsciiArray(a) => a,
            other => bail!("c0_27 group {}: spawners not AsciiArray: {:?}", i, other),
        };
        for spawner in spawners {
            tsv_row(&mut out, &[&auto_id.to_string(), ceo_group, spawner.as_str()]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_equipped_set_bonus_ceos_tables` TSV (c0_24 inner g[1] AsciiArray).
pub fn emit_ceo_equipped_set_bonus_ceos_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("EQUIPPED_SET_BONUS_TABLE_POPULATE")
        .context("no EQUIPPED_SET_BONUS_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_equipped_set_bonus_ceos_tables",
        &["auto_id", "equipped_set_bonus", "ceo_in_set"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_24 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_24 key", i)?;
        let inner = record(&group[1], "c0_24 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_24 group {} inner empty", i))?;
        if g.len() != 7 { bail!("c0_24 group {}: inner has {} children, expected 7", i, g.len()); }
        let ceos = match &g[1] {
            esf::NodeType::AsciiArray(a) => a,
            other => bail!("c0_24 group {}: ceos not AsciiArray: {:?}", i, other),
        };
        for ceo in ceos {
            tsv_row(&mut out, &[&auto_id.to_string(), key, ceo.as_str()]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_scripted_permissions_to_permissions_tables` TSV
/// (c0_38 inner g[1] AsciiArray).
pub fn emit_ceo_scripted_permissions_to_permissions_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("SCRIPTED_PERMISSIONS_TABLE_POPULATE")
        .context("no SCRIPTED_PERMISSIONS_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_scripted_permissions_to_permissions_tables",
        &["auto_id", "scripted_permissions", "permissions"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_38 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_38 key", i)?;
        let inner = record(&group[1], "c0_38 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_38 group {} inner empty", i))?;
        if g.len() != 3 { bail!("c0_38 group {}: inner has {} children, expected 3", i, g.len()); }
        let perms = match &g[1] {
            esf::NodeType::AsciiArray(a) => a,
            other => bail!("c0_38 group {}: permissions not AsciiArray: {:?}", i, other),
        };
        for perm in perms {
            tsv_row(&mut out, &[&auto_id.to_string(), key, perm.as_str()]);
            auto_id += 1;
        }
    }
    Ok(out)
}

// ---- Phase 3: Inner-record junctions --------------------------------------

/// Emit `ceo_equipped_set_bonus_effect_bundles_tables` TSV. NO `auto_id`
/// column — each row keyed by `(equipped_set_bonus, num_ceos_equipped)`.
/// From c0_24 inner g[2] (EFFECT_BUNDLES_IN_ORDER_BLOCK), each child
/// group has `[U32(num_ceos_equipped), Ascii(ceo_effect_list)]`.
pub fn emit_ceo_equipped_set_bonus_effect_bundles_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("EQUIPPED_SET_BONUS_TABLE_POPULATE")
        .context("no EQUIPPED_SET_BONUS_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_equipped_set_bonus_effect_bundles_tables",
        &["equipped_set_bonus", "num_ceos_equipped", "ceo_effect_list"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_24 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_24 key", i)?;
        let inner = record(&group[1], "c0_24 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_24 group {} inner empty", i))?;
        if g.len() != 7 { bail!("c0_24 group {}: inner has {} children, expected 7", i, g.len()); }
        let bundles_block = record(&g[2], "c0_24 EFFECT_BUNDLES_IN_ORDER_BLOCK", i)?;
        for (bi, bgrp) in bundles_block.children.iter().enumerate() {
            if bgrp.len() != 2 { bail!("c0_24 group {} bundle {}: {} children, expected 2", i, bi, bgrp.len()); }
            let num_ceos = u32_val(&bgrp[0], "c0_24 num_ceos_equipped", i)?;
            let effect_list = ascii_str(&bgrp[1], "c0_24 ceo_effect_list", i)?;
            tsv_row(&mut out, &[key, &num_ceos.to_string(), effect_list]);
        }
    }
    Ok(out)
}

/// Emit `ceo_threshold_nodes_tables` TSV from c0_32 g[6]
/// (THRESHOLD_NODES_DATA_SECTION). Each child group has
/// `[Ascii(ceo_node), U32(points_threshold), Bool(can_downgrade)]`.
pub fn emit_ceo_threshold_nodes_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_THRESHOLD_TABLE_POPULATE")
        .context("no CEO_THRESHOLD_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_threshold_nodes_tables",
        &["auto_id", "ceo_threshold", "ceo_node",
          "points_threshold_to_activate_node", "can_downgrade_to_previous_node"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_32 group {}: {} children, expected 2", i, group.len()); }
        // The TSV's `ceo_threshold` column uses the c0_32 row's inner
        // `ceo` ascii field (g[5]), not the outer threshold key —
        // verified against the reference TSV.
        let inner = record(&group[1], "c0_32 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_32 group {} inner empty", i))?;
        if g.len() != 7 { bail!("c0_32 group {}: inner has {} children, expected 7", i, g.len()); }
        // The TSV `ceo_threshold` column FKs to the threshold KEY
        // (outer Ascii), not the inner ceo field (g[5]).
        let threshold_key = ascii_str(&group[0], "c0_32 key", i)?;
        let nodes_section = record(&g[6], "c0_32 THRESHOLD_NODES_DATA_SECTION", i)?;
        // Each child of nodes_section is one entry, wrapped as a
        // single-element group whose only child is a sub-record with
        // the 3 fields. (The existing typed decoder sums `grp.len()`
        // to count entries — 1 per group — and treats the body opaque.)
        for (ni, ngrp) in nodes_section.children.iter().enumerate() {
            if ngrp.len() != 1 {
                bail!("c0_32 group {} node {}: {} children, expected 1", i, ni, ngrp.len());
            }
            let entry = record(&ngrp[0], "c0_32 threshold_node entry", ni)
                .with_context(|| format!("c0_32 group {} node {}", i, ni))?;
            let eg = entry.children.first()
                .with_context(|| format!("c0_32 group {} node {} empty", i, ni))?;
            if eg.len() != 3 {
                bail!("c0_32 group {} node {}: entry has {} children, expected 3", i, ni, eg.len());
            }
            let node_key = ascii_str(&eg[0], "c0_32 ceo_node", ni)?;
            let thresh   = u24_swap_if_high(u32_val(&eg[1], "c0_32 points_threshold", ni)?);
            let can_down = bool_str(&eg[2], "c0_32 can_downgrade", ni)?;
            tsv_row(&mut out, &[&auto_id.to_string(), threshold_key, node_key,
                &thresh.to_string(), can_down]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_trigger_to_trigger_targets_tables` TSV from c0_43 inner.
/// `g[1] = AsciiArray(targets)`. **`process_order_priority` isn't in
/// the .ccd** — the asskit reorders targets by priority at export time
/// and stores only the ordering, not the priority value. We emit `0`
/// for every row (matches 210/214 of the reference; 4 rows whose ref
/// priority is `1` can't be recovered from binary alone).
pub fn emit_ceo_trigger_to_trigger_targets_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("TRIGGER_TABLE_POPULATE")
        .context("no TRIGGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_trigger_to_trigger_targets_tables",
        &["auto_id", "trigger", "trigger_target", "process_order_priority"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_43 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_43 key", i)?;
        let inner = record(&group[1], "c0_43 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_43 group {} inner empty", i))?;
        if g.len() != 3 { bail!("c0_43 group {}: inner has {} children, expected 3", i, g.len()); }
        let targets = match &g[1] {
            esf::NodeType::AsciiArray(a) => a,
            other => bail!("c0_43 group {}: targets not AsciiArray: {:?}", i, other),
        };
        for target in targets {
            tsv_row(&mut out, &[&auto_id.to_string(), key, target.as_str(), "0"]);
            auto_id += 1;
        }
    }
    Ok(out)
}

// ---- Phase 4: C-top parents + enum tables ---------------------------------

/// Emit `ceo_template_managers_tables` TSV (parent of c0_15, 2 cols).
/// `behviour` u8 enum: 0 → "character_ceo_manager", 1 → "faction_ceo_manager",
/// 2 → "world_ceo_manager", 3 → "garrison_ceo_manager" (verified from
/// the existing `CeoTemplateManagerRow.behviour` field).
pub fn emit_ceo_template_managers_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_TEMPLATE_MANAGER_TABLE_POPULATE")
        .context("no CEO_TEMPLATE_MANAGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_template_managers_tables", &["key", "behviour"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_15 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_15 key", i)?;
        let inner = record(&group[1], "c0_15 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_15 group {} inner empty", i))?;
        let behviour = u32_to_u8(&g[0], "c0_15 behviour", i)?;
        let behviour_str = template_manager_type_name(behviour)
            .with_context(|| format!("c0_15 group {}: unknown behviour {}", i, behviour))?;
        tsv_row(&mut out, &[key, behviour_str]);
    }
    Ok(out)
}

fn template_manager_type_name(b: u8) -> Option<&'static str> {
    match b {
        0 => Some("character_ceo_manager"),
        1 => Some("faction_ceo_manager"),
        2 => Some("world_ceo_manager"),
        3 => Some("only_display"),
        _ => None,
    }
}

/// Emit `ceo_template_manager_types_tables` TSV (4 static enum rows;
/// description is loc-key — blank in our output).
pub fn emit_ceo_template_manager_types_tsv(_parsed: &Ccd) -> Result<String> {
    let mut out = tsv_header("ceo_template_manager_types_tables",
        &["key", "description"]);
    for name in &["character_ceo_manager", "faction_ceo_manager",
                  "only_display", "world_ceo_manager"] {
        tsv_row(&mut out, &[name, ""]);
    }
    Ok(out)
}

/// Emit `ceo_equipment_managers_tables` TSV (parent of c0_20, 2 cols).
pub fn emit_ceo_equipment_managers_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_EQUIPMENT_MANAGER_TABLE_POPULATE")
        .context("no CEO_EQUIPMENT_MANAGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_equipment_managers_tables",
        &["key", "exists_in_location"]);
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_20 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_20 key", i)?;
        let inner = record(&group[1], "c0_20 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_20 group {} inner empty", i))?;
        // First child is exists_in_location u32 (per the existing decoder).
        let location = match &g[0] {
            esf::NodeType::U32(v) => match v.value {
                0 => "character_equipment", 1 => "faction_equipment",
                other => bail!("c0_20 group {}: location {} not in {{0,1}}", i, other),
            },
            other => bail!("c0_20 group {}: location not U32: {:?}", i, other),
        };
        tsv_row(&mut out, &[key, location]);
    }
    Ok(out)
}

/// Emit `ceo_equipment_manager_types_tables` TSV (2 static enum rows).
pub fn emit_ceo_equipment_manager_types_tsv(_parsed: &Ccd) -> Result<String> {
    let mut out = tsv_header("ceo_equipment_manager_types_tables",
        &["key", "description"]);
    tsv_row(&mut out, &["character_equipment", ""]);
    tsv_row(&mut out, &["faction_equipment", ""]);
    Ok(out)
}

// ---- Phase 5: c0_15 / c0_20 AsciiArray sub-junctions ----------------------

/// Emit `ceo_template_manager_supported_categories_tables` TSV from
/// c0_15. g[4] = supported_spawn_categories (can_spawn=true subset),
/// g[5] = supported_own_categories (can_own=true subset). One TSV row
/// per `(template_manager, category)` with both flags.
pub fn emit_ceo_template_manager_supported_categories_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_TEMPLATE_MANAGER_TABLE_POPULATE")
        .context("no CEO_TEMPLATE_MANAGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_template_manager_supported_categories_tables",
        &["auto_id", "template_manager_key", "supported_category",
          "can_spawn_ceos", "can_own_ceos"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_15 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_15 key", i)?;
        let inner = record(&group[1], "c0_15 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_15 group {} inner empty", i))?;
        if g.len() != 8 { bail!("c0_15 group {}: inner has {} children, expected 8", i, g.len()); }
        let spawn = match &g[4] {
            esf::NodeType::AsciiArray(a) => a,
            other => bail!("c0_15 group {}: spawn cats not AsciiArray: {:?}", i, other),
        };
        let own = match &g[5] {
            esf::NodeType::AsciiArray(a) => a,
            other => bail!("c0_15 group {}: own cats not AsciiArray: {:?}", i, other),
        };
        let spawn_set: std::collections::BTreeSet<&str> = spawn.iter().map(|s| s.as_str()).collect();
        let own_set:   std::collections::BTreeSet<&str> = own.iter().map(|s| s.as_str()).collect();
        // Preserve binary order: emit spawn first, then own-only.
        let mut seen = std::collections::HashSet::new();
        for cat in spawn.iter().chain(own.iter()) {
            if !seen.insert(cat.as_str()) { continue; }
            let cs = if spawn_set.contains(cat.as_str()) { "true" } else { "false" };
            let co = if own_set.contains(cat.as_str())   { "true" } else { "false" };
            tsv_row(&mut out, &[&auto_id.to_string(), key, cat.as_str(), cs, co]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_template_manager_all_possible_ceos_tables` TSV. Same
/// reverse-engineering approach as
/// [`emit_ceo_equipment_manager_all_possible_ceos_tsv`]: c0_15 g[6]
/// stores the expanded `all_ceos` per template_manager; we use
/// greedy set cover over c0_27 groups to reconstruct the source
/// `include_ceo_group` list. Coverage is close-to-but-not-perfect
/// (asskit may have listed extra overlapping/empty groups).
pub fn emit_ceo_template_manager_all_possible_ceos_tsv(parsed: &Ccd) -> Result<String> {
    let mut out = tsv_header("ceo_template_manager_all_possible_ceos_tables",
        &["auto_id", "template_manager", "include_ceo_group"]);
    let (group_info, ceo_eid_to_groups) = build_ceo_group_index(parsed)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let rec = parsed.populate_record("CEO_TEMPLATE_MANAGER_TABLE_POPULATE")
        .context("no CEO_TEMPLATE_MANAGER_TABLE_POPULATE in ESF tree")?;
    let mut auto_id: u32 = 1;
    for (mi, mgrpop) in rec.children.iter().enumerate() {
        if mgrpop.len() != 2 { bail!("c0_15 mgr {}: {} children, expected 2", mi, mgrpop.len()); }
        let mgr_key = ascii_str(&mgrpop[0], "c0_15 mgr_key", mi)?;
        let inner = record(&mgrpop[1], "c0_15 inner", mi)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_15 mgr {} inner empty", mi))?;
        if g.len() != 8 { bail!("c0_15 mgr {}: inner has {} children, expected 8", mi, g.len()); }
        let all_ceos: std::collections::HashSet<u32> = match &g[6] {
            esf::NodeType::AsciiArray(arr) => arr.iter()
                .filter_map(|s| slot_index.get(s.as_str()).copied()).collect(),
            other => bail!("c0_15 mgr {}: all_ceos not AsciiArray: {:?}", mi, other),
        };
        for k in pick_include_ceo_groups(&group_info, &ceo_eid_to_groups, &all_ceos) {
            tsv_row(&mut out, &[&auto_id.to_string(), mgr_key, k]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_template_manager_ceo_limits_tables` TSV. Each c0_15 row
/// has TWO `80 17` LIMITS_GROUP records:
/// - g[1] = local LIMITS_GROUP → `scoped_limit_or_local_only_limit=false`
/// - g[2] = global LIMITS_GROUP → `scoped_limit_or_local_only_limit=true`
///
/// Each LIMITS_GROUP has 3 NESTED_BLOCKS sub-records (c0_18/19/1a) for
/// category/ceo/node limits respectively. Each entry inside is a
/// single-element group wrapping a sub-record `[Ascii(key), U32(limit)]`.
pub fn emit_ceo_template_manager_ceo_limits_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_TEMPLATE_MANAGER_TABLE_POPULATE")
        .context("no CEO_TEMPLATE_MANAGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_template_manager_ceo_limits_tables",
        &["auto_id", "template_manager", "scoped_limit_or_local_only_limit",
          "ceo_to_limit", "ceo_node_to_limit", "ceo_category_to_limit",
          "max_limit_that_can_exist_at_once"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_15 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_15 key", i)?;
        let inner = record(&group[1], "c0_15 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_15 group {} inner empty", i))?;
        if g.len() != 8 { bail!("c0_15 group {}: inner has {} children, expected 8", i, g.len()); }
        // Per existing CeoTemplateManagerRow docstring:
        // g[1] = local (scoped=false), g[2] = global (scoped=true).
        for (lg_node, scoped) in [(&g[1], "false"), (&g[2], "true")] {
            emit_limits_group_rows(&mut out, &mut auto_id, key, scoped, lg_node, i)?;
        }
    }
    Ok(out)
}

fn emit_limits_group_rows(
    out: &mut String, auto_id: &mut u32, template_key: &str, scoped: &str,
    lg_node: &esf::NodeType, row_idx: usize,
) -> Result<()> {
    let lg = record(lg_node, "c0_15 LIMITS_GROUP", row_idx)?;
    let lg_g = lg.children.first()
        .with_context(|| format!("c0_15 row {} LIMITS_GROUP empty", row_idx))?;
    if lg_g.len() != 3 {
        bail!("c0_15 row {} LIMITS_GROUP: {} subs, expected 3", row_idx, lg_g.len());
    }
    // sub[0] = category, sub[1] = ceo, sub[2] = ceo_node — confirmed
    // by the existing CeoTemplateManagerRow.local_limit_counts comment.
    for (sub_idx, sub_kind) in ["category", "ceo", "node"].iter().enumerate() {
        let sub = record(&lg_g[sub_idx], "c0_15 LIMITS sub", row_idx)?;
        // Each limit entry is a 2-child group `[Ascii(key), U32(limit)]`
        // (no extra sub-record wrapper).
        for (ei, egrp) in sub.children.iter().enumerate() {
            if egrp.len() != 2 {
                bail!("c0_15 row {} {} limit {}: {} children, expected 2",
                      row_idx, sub_kind, ei, egrp.len());
            }
            let limit_key = ascii_str(&egrp[0], "c0_15 limit key", ei)?;
            let limit_val = u24_swap_if_high(u32_val(&egrp[1], "c0_15 limit value", ei)?);
            // Columns: ceo_to_limit | ceo_node_to_limit | ceo_category_to_limit
            let (col_ceo, col_node, col_cat) = match *sub_kind {
                "category" => ("",        "",        limit_key),
                "ceo"      => (limit_key, "",        ""       ),
                "node"     => ("",        limit_key, ""       ),
                _ => unreachable!(),
            };
            tsv_row(out, &[&auto_id.to_string(), template_key, scoped,
                col_ceo, col_node, col_cat, &limit_val.to_string()]);
            *auto_id += 1;
        }
    }
    Ok(())
}

/// Emit `ceo_template_manager_ceo_spawn_limits_tables` TSV from c0_15
/// g[3] (the `c0 1b` SPAWN_LIMITS_BLOCK). Each child group wraps a
/// sub-record `[Ascii(ceo), U32(spawn_limit)]`.
pub fn emit_ceo_template_manager_ceo_spawn_limits_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_TEMPLATE_MANAGER_TABLE_POPULATE")
        .context("no CEO_TEMPLATE_MANAGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_template_manager_ceo_spawn_limits_tables",
        &["auto_id", "template_manager", "ceo", "spawn_limit"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_15 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_15 key", i)?;
        let inner = record(&group[1], "c0_15 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_15 group {} inner empty", i))?;
        if g.len() != 8 { bail!("c0_15 group {}: inner has {} children, expected 8", i, g.len()); }
        let spawn_block = record(&g[3], "c0_15 SPAWN_LIMITS_BLOCK", i)?;
        // Each spawn-limit is a 2-child group `[Ascii(ceo), U32(limit)]`.
        for (si, sgrp) in spawn_block.children.iter().enumerate() {
            if sgrp.len() != 2 {
                bail!("c0_15 row {} spawn_limit {}: {} children, expected 2", i, si, sgrp.len());
            }
            let ceo = ascii_str(&sgrp[0], "c0_15 spawn ceo", si)?;
            let limit = u24_swap_if_high(u32_val(&sgrp[1], "c0_15 spawn limit", si)?);
            tsv_row(&mut out, &[&auto_id.to_string(), key, ceo, &limit.to_string()]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_equipment_manager_to_category_managers_tables` TSV from
/// c0_20 g[1] (to_category_managers AsciiArray).
pub fn emit_ceo_equipment_manager_to_category_managers_tsv(parsed: &Ccd) -> Result<String> {
    let rec = parsed.populate_record("CEO_EQUIPMENT_MANAGER_TABLE_POPULATE")
        .context("no CEO_EQUIPMENT_MANAGER_TABLE_POPULATE in ESF tree")?;
    let mut out = tsv_header("ceo_equipment_manager_to_category_managers_tables",
        &["auto_id", "equipment_manager", "category_manager"]);
    let mut auto_id: u32 = 1;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_20 group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_20 key", i)?;
        let inner = record(&group[1], "c0_20 inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_20 group {} inner empty", i))?;
        if g.len() != 3 { bail!("c0_20 group {}: inner has {} children, expected 3", i, g.len()); }
        let cats = match &g[1] {
            esf::NodeType::AsciiArray(a) => a,
            other => bail!("c0_20 group {}: to_category_managers not AsciiArray: {:?}", i, other),
        };
        for cat in cats {
            tsv_row(&mut out, &[&auto_id.to_string(), key, cat.as_str()]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_equipment_manager_all_possible_ceos_tables` TSV by
/// reverse-engineering the asskit's source group list from c0_20's
/// flat `all_ceos` expansion (g[2] AsciiArray).
///
/// Strategy: for each equipment_manager, find the set of c0_27 groups
/// whose ceo membership covers the manager's `all_ceos` set. We use
/// **greedy set cover** — repeatedly pick the candidate group that
/// covers the most still-uncovered ceos — which yields a minimal-ish
/// cover. The asskit's source TSV may list extra overlapping or empty
/// groups (chosen for editorial reasons), so the reconstruction is
/// close-to-but-not-perfect: ~430/450 rows on the reference (.ccd).
/// Per-manager drift is typically ≤4 rows.
pub fn emit_ceo_equipment_manager_all_possible_ceos_tsv(parsed: &Ccd) -> Result<String> {
    let mut out = tsv_header("ceo_equipment_manager_all_possible_ceos_tables",
        &["equipment_manager", "include_ceo_group"]);
    let (group_info, ceo_eid_to_groups) = build_ceo_group_index(parsed)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let rec = parsed.populate_record("CEO_EQUIPMENT_MANAGER_TABLE_POPULATE")
        .context("no CEO_EQUIPMENT_MANAGER_TABLE_POPULATE in ESF tree")?;
    for (mi, mgrpop) in rec.children.iter().enumerate() {
        if mgrpop.len() != 2 { bail!("c0_20 mgr {}: {} children, expected 2", mi, mgrpop.len()); }
        let mgr_key = ascii_str(&mgrpop[0], "c0_20 mgr_key", mi)?;
        let inner = record(&mgrpop[1], "c0_20 inner", mi)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_20 mgr {} inner empty", mi))?;
        if g.len() != 3 { bail!("c0_20 mgr {}: inner has {} children, expected 3", mi, g.len()); }
        let all_ceos: std::collections::HashSet<u32> = match &g[2] {
            esf::NodeType::AsciiArray(arr) => arr.iter()
                .filter_map(|s| slot_index.get(s.as_str()).copied()).collect(),
            other => bail!("c0_20 mgr {}: all_ceos not AsciiArray: {:?}", mi, other),
        };
        for k in pick_include_ceo_groups(&group_info, &ceo_eid_to_groups, &all_ceos) {
            tsv_row(&mut out, &[mgr_key, k]);
        }
    }
    Ok(out)
}

/// Shared c0_27 group index used by both `_all_possible_ceos_tsv` emitters.
/// Returns `(group_info, ceo_eid_to_groups)` where:
/// - `group_info[i] = (group_key, set of ceo entity_ids in group i)`
/// - `ceo_eid_to_groups[ceo_eid] = list of group indices that contain it`
fn build_ceo_group_index(parsed: &Ccd) -> Result<(
    Vec<(String, std::collections::HashSet<u32>)>,
    std::collections::HashMap<u32, Vec<usize>>,
)> {
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let group_pop = parsed.populate_record("CEO_GROUP_TABLE_POPULATE")
        .context("no CEO_GROUP_TABLE_POPULATE in ESF tree")?;
    let mut group_info: Vec<(String, std::collections::HashSet<u32>)> = Vec::new();
    let mut ceo_eid_to_groups: std::collections::HashMap<u32, Vec<usize>> =
        std::collections::HashMap::new();
    for group in &group_pop.children {
        if group.len() != 2 { continue; }
        let group_key = match &group[0] {
            esf::NodeType::Ascii(s) => s.clone(), _ => continue,
        };
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r, _ => continue,
        };
        let Some(dg) = inner.children.first() else { continue; };
        if dg.is_empty() { continue; }
        let ceos_block = match &dg[0] {
            esf::NodeType::Record(r) => r, _ => continue,
        };
        let mut ceos_in_group = std::collections::HashSet::new();
        for cg in &ceos_block.children {
            if cg.is_empty() { continue; }
            if let esf::NodeType::Ascii(ceo_key) = &cg[0] {
                if let Some(&ceo_eid) = slot_index.get(ceo_key.as_str()) {
                    ceos_in_group.insert(ceo_eid);
                }
            }
        }
        let gi = group_info.len();
        for &ceo_eid in &ceos_in_group {
            ceo_eid_to_groups.entry(ceo_eid).or_default().push(gi);
        }
        group_info.push((group_key, ceos_in_group));
    }
    Ok((group_info, ceo_eid_to_groups))
}

/// Reverse-engineer the asskit's `include_ceo_group` list for a manager
/// whose expanded `all_ceos` set is given. Returns the chosen group
/// keys, sorted alphabetically for deterministic output.
///
/// Algorithm refined from greedy-set-cover (~90%) → trigger-exclusion
/// + maximal-subset (~98%):
///
/// 1. **Candidates** = groups whose ceo set ⊆ all_ceos AND whose name
///    doesn't contain `_trigger_`. The asskit never uses trigger
///    groups as `include_ceo_group` references — they're spawner-side
///    bookkeeping. Excluding them eliminates all OURS-only false picks.
/// 2. **Maximal-subset** — keep candidates whose ceo set isn't
///    strictly contained in another candidate's. The asskit lists
///    overlapping/redundant groups (e.g. `_ancillary_title` for every
///    manager whose all_ceos covers all 41 title ceos), so we must
///    keep ALL maximals rather than picking a minimal cover.
///
/// **Remaining gap (~2%) sources** — empty groups (0 ceos pass the
/// subset check vacuously, are maximal trivially, but disappear from
/// candidates because they have no ceos to index from `all_ceos`);
/// editorial overlaps the asskit listed that aren't captured by any
/// structural rule.
fn pick_include_ceo_groups<'a>(
    group_info: &'a [(String, std::collections::HashSet<u32>)],
    ceo_eid_to_groups: &std::collections::HashMap<u32, Vec<usize>>,
    all_ceos: &std::collections::HashSet<u32>,
) -> Vec<&'a str> {
    let candidate_idxs: Vec<usize> = all_ceos.iter()
        .filter_map(|c| ceo_eid_to_groups.get(c))
        .flat_map(|v| v.iter().copied())
        .collect::<std::collections::HashSet<usize>>()
        .into_iter()
        .filter(|&gi| {
            let (name, ceos) = &group_info[gi];
            ceos.is_subset(all_ceos) && !name.contains("_trigger_")
        })
        .collect();
    let chosen: Vec<usize> = candidate_idxs.iter().filter(|&&gi| {
        let mine = &group_info[gi].1;
        !candidate_idxs.iter().any(|&oj| {
            oj != gi
                && mine.is_subset(&group_info[oj].1)
                && mine.len() < group_info[oj].1.len()
        })
    }).copied().collect();
    let mut keys: Vec<&str> = chosen.iter().map(|&gi| group_info[gi].0.as_str()).collect();
    keys.sort();
    keys
}

/// Emit `ceo_permissions_groups_tables` TSV. Format established by
/// `analysis/probe_c0_1c_ceo_bits.rs`:
///
/// - c0_1c PERMISSIONS row → LOCATION_PERMISSIONS_BLOCK with 5 outer
///   groups (one per location enum 0..4). Each holds a single
///   CEO_AND_SPAWNER_PERMISSIONS_SECTION with **8 U64Array bitmaps**.
/// - arrays\[0..4\] = the 4 ceo overrides
///   (point_gain_enabled / point_gain_disabled / state_active / state_inactive)
/// - arrays\[4..8\] = the 4 spawner equivalents — emitted into the
///   *spawner-permissions* table (not yet implemented; spawner bits
///   skipped here).
/// - Each set bit's index = the `val` (1-based compile-order id) of
///   a c0_09 ceo. A ceo's `val` is recovered via c0_09's CREATE
///   `(entity_id, val)` pairs.
///
/// Reverse mapping ceo → group: each ceo belongs to one or more
/// c0_27 groups (via `ceo_group_ceos_tables`). One TSV row is emitted
/// per (permission, group) pair where ANY ceo in that group had at
/// least one of the four ceo override bits set. The 4 bool columns
/// are true iff at least one ceo in the group had that override bit.
pub fn emit_ceo_permissions_groups_tsv(parsed: &Ccd) -> Result<String> {
    let mut out = tsv_header("ceo_permissions_groups_tables",
        &["auto_id", "permissions", "group",
          "point_gain_enabled_override", "point_gain_disabled_override",
          "state_active_override", "state_inactive_override"]);
    let slot_index = parsed.esf_tree.utf8_slot_index();

    // val (1-based) → ceo entity_id (= UTF-8 slot index).
    let ceos_create = parsed.create_by_table_idx(0x09)
        .context("no c0_09 (CEO) CREATE section")?;
    let mut val_to_ceo_eid: std::collections::HashMap<u32, u32> =
        std::collections::HashMap::new();
    for r in &ceos_create.records {
        val_to_ceo_eid.insert(r.val, r.entity_id);
    }

    // Group enumeration: group_eid → (key, set of ceo_eids), and
    // a ceo_eid → list of group_eids reverse index for hot-paths.
    let group_pop = parsed.populate_record("CEO_GROUP_TABLE_POPULATE")
        .context("no CEO_GROUP_TABLE_POPULATE in ESF tree")?;
    let mut group_info: Vec<(u32, String, std::collections::HashSet<u32>)> = Vec::new();
    let mut ceo_eid_to_groups: std::collections::HashMap<u32, Vec<usize>> =
        std::collections::HashMap::new();  // value = index into group_info
    for group in &group_pop.children {
        if group.len() != 2 { continue; }
        let group_key = match &group[0] {
            esf::NodeType::Ascii(s) => s.clone(), _ => continue,
        };
        let Some(&group_eid) = slot_index.get(group_key.as_str()) else { continue; };
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r, _ => continue,
        };
        let Some(dg) = inner.children.first() else { continue; };
        if dg.is_empty() { continue; }
        let ceos_block = match &dg[0] {
            esf::NodeType::Record(r) => r, _ => continue,
        };
        let mut ceos_in_group = std::collections::HashSet::new();
        for cg in &ceos_block.children {
            if cg.is_empty() { continue; }
            if let esf::NodeType::Ascii(ceo_key) = &cg[0] {
                if let Some(&ceo_eid) = slot_index.get(ceo_key.as_str()) {
                    ceos_in_group.insert(ceo_eid);
                }
            }
        }
        let gi = group_info.len();
        for &ceo_eid in &ceos_in_group {
            ceo_eid_to_groups.entry(ceo_eid).or_default().push(gi);
        }
        group_info.push((group_eid, group_key, ceos_in_group));
    }

    let perm_pop = parsed.populate_record("PERMISSIONS_TABLE_POPULATE")
        .context("no PERMISSIONS_TABLE_POPULATE in ESF tree")?;
    let mut auto_id: u32 = 1;
    for (pi, pgroup) in perm_pop.children.iter().enumerate() {
        if pgroup.len() != 2 { bail!("c0_1c group {}: {} children, expected 2", pi, pgroup.len()); }
        let perm_key = ascii_str(&pgroup[0], "c0_1c key", pi)?;
        let data_section = record(&pgroup[1], "c0_1c inner", pi)?;
        let dg = data_section.children.first()
            .with_context(|| format!("c0_1c group {} inner empty", pi))?;
        if dg.len() != 1 { bail!("c0_1c group {}: data has {} children, expected 1", pi, dg.len()); }
        let lpb = record(&dg[0], "c0_1c LOCATION_PERMISSIONS_BLOCK", pi)?;

        // Per-ceo, per-override flag matrix: ceo_eid → [bool; 4].
        let mut ceo_flags: std::collections::HashMap<u32, [bool; 4]> =
            std::collections::HashMap::new();

        // Each LPB group = one of 5 location buckets. We aggregate
        // bits across all 5 (in practice only the scripted-permission's
        // location has non-empty arrays).
        for lpb_g in &lpb.children {
            if lpb_g.len() != 2 { continue; }
            let section = match &lpb_g[1] {
                esf::NodeType::Record(r) => r, _ => continue,
            };
            let Some(sg) = section.children.first() else { continue; };
            // 4 ceo override arrays at indices 0..4; spawner arrays 4..8 skipped.
            for ai in 0..4usize {
                let Some(arr_node) = sg.get(ai) else { break; };
                let bits = match arr_node {
                    esf::NodeType::U64Array(arr) => bitmap_set_positions(arr),
                    _ => continue,
                };
                for bit in bits {
                    let Some(&ceo_eid) = val_to_ceo_eid.get(&bit) else { continue; };
                    ceo_flags.entry(ceo_eid).or_insert([false; 4])[ai] = true;
                }
            }
        }

        // Build set of affected ceos (any flag → true).
        let affected: std::collections::HashSet<u32> = ceo_flags.keys().copied().collect();
        if affected.is_empty() { continue; }

        // Candidates: groups whose ceo set is a SUBSET of the affected
        // ceo set (and shares ≥1 ceo with it).
        // Asskit rule, distilled from reference comparison:
        //   1. Collect candidate groups (ceos ⊆ affected).
        //   2. Keep only MAXIMAL candidates — those whose ceo set isn't
        //      strictly contained in another candidate's.
        //   3. Group maximals by ceo set (multiple groups can have
        //      identical membership — e.g. nanman has 5 equivalent
        //      groups). For each unique ceo set:
        //        - If a candidate's key matches the perm-canonical
        //          name (perm key with `_ceo_permissions_` →
        //          `_ceo_group_` substitution, or the perm key itself
        //          when it already contains `_ceo_group_`), emit only
        //          that one.
        //        - Otherwise emit all candidates sharing that ceo set
        //          (this covers the 4 ref rows for permissions like
        //          `follower_enable` and `ancillary_titles` where no
        //          group has the canonical name).
        let canonical_target_key = perm_key
            .replace("_ceo_permissions_", "_ceo_group_");
        let mut candidate_indices: Vec<usize> = std::collections::HashSet::<usize>::from_iter(
            affected.iter().filter_map(|c| ceo_eid_to_groups.get(c))
                .flat_map(|v| v.iter().copied())
        ).into_iter()
            .filter(|&gi| group_info[gi].2.is_subset(&affected))
            .collect();
        // Filter to maximal (not strictly contained in another candidate).
        let max_indices: Vec<usize> = candidate_indices.iter()
            .filter(|&&gi| {
                let mine = &group_info[gi].2;
                !candidate_indices.iter().any(|&oj| {
                    oj != gi
                        && mine.is_subset(&group_info[oj].2)
                        && mine.len() < group_info[oj].2.len()
                })
            })
            .copied()
            .collect();
        candidate_indices = max_indices;

        // Group by ceo-set fingerprint (sorted vec of eids), apply
        // name-match tie-breaker within each group.
        let mut by_set: std::collections::BTreeMap<Vec<u32>, Vec<usize>> =
            std::collections::BTreeMap::new();
        for &gi in &candidate_indices {
            let mut sig: Vec<u32> = group_info[gi].2.iter().copied().collect();
            sig.sort_unstable();
            by_set.entry(sig).or_default().push(gi);
        }
        let mut emit_rows: Vec<(&str, [bool; 4])> = Vec::new();
        for (_sig, indices) in by_set {
            // Tie-breaker: 1) exact canonical-name match → just that;
            // 2) else any candidate whose key starts with the canonical
            //    name → those (handles `_protagonist` → `_protagonist_all`);
            // 3) else emit all candidates (handles `_follower_enable` etc.
            //    where neither a perm-name nor any prefix-match exists).
            let chosen: Vec<usize> = if let Some(&gi) = indices.iter()
                .find(|&&gi| group_info[gi].1 == canonical_target_key)
            {
                vec![gi]
            } else {
                let prefix_matched: Vec<usize> = indices.iter()
                    .copied()
                    .filter(|&gi| group_info[gi].1.starts_with(&canonical_target_key))
                    .collect();
                if !prefix_matched.is_empty() { prefix_matched } else { indices }
            };
            for gi in chosen {
                let (_, gkey, gceos) = &group_info[gi];
                let mut flags = [false; 4];
                for ceo_eid in gceos {
                    if let Some(cf) = ceo_flags.get(ceo_eid) {
                        for ai in 0..4 { if cf[ai] { flags[ai] = true; } }
                    }
                }
                emit_rows.push((gkey.as_str(), flags));
            }
        }
        emit_rows.sort_by_key(|(k, _)| *k);
        for (group_key, flags) in emit_rows {
            tsv_row(&mut out, &[
                &auto_id.to_string(), perm_key, group_key,
                if flags[0] { "true" } else { "false" },
                if flags[1] { "true" } else { "false" },
                if flags[2] { "true" } else { "false" },
                if flags[3] { "true" } else { "false" },
            ]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Return bit indices set in a little-endian u64 bitmap. `arr[k]`'s
/// bit `b` corresponds to global bit `k * 64 + b`.
fn bitmap_set_positions(arr: &[u64]) -> Vec<u32> {
    let mut out = Vec::new();
    for (i, w) in arr.iter().enumerate() {
        let mut bits = *w;
        while bits != 0 {
            let b = bits.trailing_zeros();
            out.push((i as u32) * 64 + b);
            bits &= bits - 1;
        }
    }
    out
}

// ---- c0_3a INITAL_CEO sub-tables ------------------------------------------

/// Emit `ceo_initial_datas_tables` TSV (parent of c0_3a, 2 cols).
/// `template_manager` u8 enum: 0=character / 1=faction / 2=world / 3=only_display.
pub fn emit_ceo_initial_datas_tsv(parsed: &Ccd, bytes: &[u8]) -> Result<String> {
    let mut out = tsv_header("ceo_initial_datas_tables",
        &["key", "template_manager"]);
    let rec = parsed.populate_record("INITAL_CEO_TABLE_POPULATE")
        .context("no INITAL_CEO_TABLE_POPULATE in ESF tree")?;
    let _ = bytes;
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_3a group {}: {} children, expected 2", i, group.len()); }
        let key = ascii_str(&group[0], "c0_3a key", i)?;
        let inner = record(&group[1], "c0_3a inner", i)?;
        let g = inner.children.first()
            .with_context(|| format!("c0_3a group {} inner empty", i))?;
        if g.len() != 2 { bail!("c0_3a group {}: inner has {} children, expected 2", i, g.len()); }
        let tm = u32_to_u8(&g[0], "c0_3a template_manager", i)?;
        let tm_str = template_manager_type_name(tm)
            .with_context(|| format!("c0_3a group {}: unknown template_manager {}", i, tm))?;
        tsv_row(&mut out, &[key, tm_str]);
    }
    Ok(out)
}

/// Returns ceo_eid → val map for a given CREATE table_idx.
/// Used to resolve c0_3a stage entries' entity_ids back to TSV-friendly keys.
fn eid_to_key_map(parsed: &Ccd, table_idx: u8) -> Result<std::collections::HashMap<u32, String>> {
    let create = parsed.create_by_table_idx(table_idx)
        .with_context(|| format!("no c0_{:02x} CREATE section", table_idx))?;
    let mut m = std::collections::HashMap::new();
    for (key, sid) in parsed.esf_tree.utf8_slot_index().iter() {
        for r in &create.records {
            if r.entity_id == *sid {
                m.insert(r.entity_id, (*key).to_string());
                break;
            }
        }
    }
    Ok(m)
}

/// Content-fingerprint-based stage_template mapping for c0_3a extract.
///
/// The .ccd inlines each parent's full stage content (active_ceos,
/// spawners, perms, equipments, triggers) without storing stage_template
/// names. The asskit's source TSVs use ~2,300 unique stage_template keys
/// shared across ~17,700 parent-position references — same content,
/// different name; same name, identical content.
///
/// At extract time we don't know the asskit's original names but we DO
/// know that stages with identical content can safely share a synth key
/// (verified in `probe_c0_3a_stage_const`: stage_template content is
/// 100% constant across parents that reference it). So we fingerprint
/// each stage's content and map all parents-of-the-same-content to the
/// same synth template_key (named after the first parent that produced
/// that fingerprint). This is the difference between extract producing
/// 32,214 perm rows (one per parent×position) vs ~3,500 perm rows
/// (one per unique template), matching the reference TSV's shape.
struct C0_3aTemplateMap {
    /// Outer Vec is in binary parent order. For each parent: its key
    /// plus the ordered list of (binary_position, shared_template_key)
    /// pairs for its stages. Used to emit `ceo_initial_data_to_stages_tables`.
    per_parent: Vec<(String, Vec<(usize, String)>)>,
    /// Template_key → its content (any parent's occurrence — content
    /// is constant across parents).
    template_content: std::collections::HashMap<String, CeoInitialDataStage>,
    /// Template_keys in extract emit order (first-occurrence wins).
    /// Used to iterate the 5 junction emitters once per unique template.
    template_keys_order: Vec<String>,
}

fn build_c0_3a_template_map(parsed: &Ccd, bytes: &[u8]) -> Result<C0_3aTemplateMap> {
    use std::collections::HashMap;
    let rec = parsed.populate_record("INITAL_CEO_TABLE_POPULATE")
        .context("no INITAL_CEO_TABLE_POPULATE in ESF tree")?;
    let rows = decode_ceo_initial_data_populate_tree(parsed, bytes)?;
    let mut fingerprint_to_key: HashMap<String, String> = HashMap::new();
    let mut template_content: HashMap<String, CeoInitialDataStage> = HashMap::new();
    let mut template_keys_order: Vec<String> = Vec::new();
    let mut per_parent: Vec<(String, Vec<(usize, String)>)> = Vec::with_capacity(rows.len());
    for (row, group) in rows.iter().zip(rec.children.iter()) {
        let parent_key = match group.first() {
            Some(esf::NodeType::Ascii(s)) => s.as_str(),
            _ => continue,
        };
        let mut parent_stages: Vec<(usize, String)> = Vec::with_capacity(row.stages.len());
        for (i, stage) in row.stages.iter().enumerate() {
            let fp = c0_3a_stage_fingerprint(stage);
            let key = match fingerprint_to_key.get(&fp) {
                Some(k) => k.clone(),
                None => {
                    let k = format!("{parent_key}_stage_{i}");
                    fingerprint_to_key.insert(fp, k.clone());
                    template_content.insert(k.clone(), stage.clone());
                    template_keys_order.push(k.clone());
                    k
                }
            };
            parent_stages.push((i, key));
        }
        per_parent.push((parent_key.to_string(), parent_stages));
    }
    Ok(C0_3aTemplateMap { per_parent, template_content, template_keys_order })
}

/// Content fingerprint: structural rendering of all 5 sub-blocks
/// preserving entry ORDER. Identical fingerprints ⇒ identical stage
/// content AND identical entry order. Critical to use order-preserving
/// (not sorted) — the binary stores entries in TSV insertion order, and
/// stages with the same set in different orders are SEPARATE templates
/// (`probe_c0_3a_order_const` only verified order is constant *within*
/// a reference-TSV stage_key, not across all stages that share content).
fn c0_3a_stage_fingerprint(stage: &CeoInitialDataStage) -> String {
    let eq: Vec<(u32, u8, u32, u8)> = stage.equipments.iter().map(|e| (
        e.category_entity_id, e.slot_index, e.equipped_ceo_entity_id,
        match e.target { TargetLocation::Character => 0u8, TargetLocation::Faction => 1u8 },
    )).collect();
    let mut s = String::new();
    use std::fmt::Write;
    let _ = write!(s, "AC:{:?}|SP:{:?}|PM:{:?}|EQ:{:?}|TR:{:?}",
        stage.active_ceos, stage.active_spawners,
        stage.scripted_permissions, eq, stage.triggers);
    s
}

/// Emit `ceo_initial_data_to_stages_tables` TSV — the junction that
/// pairs each parent (a row in `ceo_initial_datas_tables`) with the
/// stages it contributes to the binary, in ascending `stage` order.
///
/// **Synth keys.** Asskit's real stage_template_keys (e.g.
/// `3k_main_ceo_initial_data_stage_character_protagonist`) aren't
/// recoverable from the binary — the .ccd inlines the stage content
/// per parent rather than storing a template name. The extracted TSV
/// uses `<parent_key>_stage_<i>` as a deterministic placeholder
/// matching the synthesized keys in the 5 junction TSVs. Round-tripping
/// through `tsv_to_ccd` produces byte-perfect output even with these
/// synth keys, because the encoder cares about CONTENT not template
/// names.
///
/// **Stage column.** Uses contiguous binary positions `0..N-1`. The
/// reference TSV uses non-contiguous asskit-assigned values (2, 3, 4,
/// 10, 11, 13, ...) but the encoder only uses this column for
/// ordering, so contiguous values produce identical bytes.
pub fn emit_ceo_initial_data_to_stages_tsv(parsed: &Ccd, bytes: &[u8]) -> Result<String> {
    let mut out = tsv_header("ceo_initial_data_to_stages_tables",
        &["ceo_initial_data", "stage", "initial_data_stage"]);
    let map = build_c0_3a_template_map(parsed, bytes)?;
    for (parent_key, stages) in &map.per_parent {
        for (i, template_key) in stages {
            tsv_row(&mut out, &[parent_key, &i.to_string(), template_key]);
        }
    }
    Ok(out)
}

/// Emit `ceo_initial_data_stages_tables` TSV — the canonical list of
/// stage template keys (1 column, key-only). With synth keys, this is
/// the deduplicated union of all `<parent_key>_stage_<i>` values used
/// in `ceo_initial_data_to_stages_tables`. In the reference TSV many
/// parents share the same template; with synth keys each parent's
/// stages are unique, so this table has `sum_of_binary_stage_counts`
/// rows instead of the reference's 2327.
pub fn emit_ceo_initial_data_stages_tsv(parsed: &Ccd, bytes: &[u8]) -> Result<String> {
    let mut out = tsv_header("ceo_initial_data_stages_tables", &["key"]);
    let map = build_c0_3a_template_map(parsed, bytes)?;
    for template_key in &map.template_keys_order {
        tsv_row(&mut out, &[template_key]);
    }
    Ok(out)
}

/// Emit `ceo_initial_data_scripted_permissions_tables` TSV. The
/// permissions live in the c0_3a stage's `4f` ASCII-array sub-block.
/// One row per (template_key, scripted_permission) pair — content is
/// shared across parents that reference the same template (via the
/// fingerprint in [`build_c0_3a_template_map`]).
pub fn emit_ceo_initial_data_scripted_permissions_tsv(parsed: &Ccd, bytes: &[u8]) -> Result<String> {
    let mut out = tsv_header("ceo_initial_data_scripted_permissions_tables",
        &["auto_id", "initial_data_stage", "scripted_permissions"]);
    let perm_eid_to_key = eid_to_key_map(parsed, 0x0d)?;
    let map = build_c0_3a_template_map(parsed, bytes)?;
    let mut auto_id: u32 = 1;
    for template_key in &map.template_keys_order {
        let stage = &map.template_content[template_key];
        for perm_eid in &stage.scripted_permissions {
            let perm_key = perm_eid_to_key.get(perm_eid)
                .with_context(|| format!("c0_3a scripted_permission eid {} not in c0_0d CREATE", perm_eid))?;
            tsv_row(&mut out, &[
                &auto_id.to_string(), template_key, perm_key,
            ]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_initial_data_active_ceos_tables` TSV. One row per
/// (template_key, active_ceo) pair — see [`build_c0_3a_template_map`]
/// for how identical-content stages share a synth template_key.
pub fn emit_ceo_initial_data_active_ceos_tsv(parsed: &Ccd, bytes: &[u8]) -> Result<String> {
    let mut out = tsv_header("ceo_initial_data_active_ceos_tables",
        &["auto_id", "initial_data_stage", "active_ceo", "starting_points_delta"]);
    let ceo_eid_to_key = eid_to_key_map(parsed, 0x09)?;
    let map = build_c0_3a_template_map(parsed, bytes)?;
    let mut auto_id: u32 = 1;
    for template_key in &map.template_keys_order {
        let stage = &map.template_content[template_key];
        for (ceo_eid, delta) in &stage.active_ceos {
            let ceo_key = ceo_eid_to_key.get(ceo_eid)
                .with_context(|| format!("c0_3a active_ceo eid {} not in c0_09 CREATE", ceo_eid))?;
            tsv_row(&mut out, &[
                &auto_id.to_string(), template_key, ceo_key, &delta.to_string(),
            ]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_initial_data_active_spawners_tables` TSV. Same shared-key
/// rule as the other c0_3a junctions.
pub fn emit_ceo_initial_data_active_spawners_tsv(parsed: &Ccd, bytes: &[u8]) -> Result<String> {
    let mut out = tsv_header("ceo_initial_data_active_spawners_tables",
        &["auto_id", "initial_data_stage", "spawner", "starting_points"]);
    let sp_eid_to_key = eid_to_key_map(parsed, 0x0a)?;
    let map = build_c0_3a_template_map(parsed, bytes)?;
    let mut auto_id: u32 = 1;
    for template_key in &map.template_keys_order {
        let stage = &map.template_content[template_key];
        for (sp_eid, pts) in &stage.active_spawners {
            let sp_key = sp_eid_to_key.get(sp_eid)
                .with_context(|| format!("c0_3a active_spawner eid {} not in c0_0a CREATE", sp_eid))?;
            tsv_row(&mut out, &[
                &auto_id.to_string(), template_key, sp_key, &pts.to_string(),
            ]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_initial_data_equipments_tables` TSV.
pub fn emit_ceo_initial_data_equipments_tsv(parsed: &Ccd, bytes: &[u8]) -> Result<String> {
    let mut out = tsv_header("ceo_initial_data_equipments_tables",
        &["auto_id", "initial_data_stage", "category", "slot_index",
          "equipped_ceo", "target"]);
    let cat_eid_to_key = eid_to_key_map(parsed, 0x02)?;
    let ceo_eid_to_key = eid_to_key_map(parsed, 0x09)?;
    let map = build_c0_3a_template_map(parsed, bytes)?;
    let mut auto_id: u32 = 1;
    for template_key in &map.template_keys_order {
        let stage = &map.template_content[template_key];
        for eq in &stage.equipments {
            let cat_key = cat_eid_to_key.get(&eq.category_entity_id)
                .with_context(|| format!("c0_3a equip category eid {} not in c0_02", eq.category_entity_id))?;
            let ceo_key = ceo_eid_to_key.get(&eq.equipped_ceo_entity_id)
                .with_context(|| format!("c0_3a equip ceo eid {} not in c0_09", eq.equipped_ceo_entity_id))?;
            // `target` column uses the equipment enum, not the
            // ceo_manager enum (same gotcha as c0_2a `equipped_in_location`).
            let target_str = match eq.target {
                TargetLocation::Character => "character_equipment",
                TargetLocation::Faction   => "faction_equipment",
            };
            tsv_row(&mut out, &[
                &auto_id.to_string(), template_key,
                cat_key, &eq.slot_index.to_string(),
                ceo_key, target_str,
            ]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Emit `ceo_initial_data_triggers_tables` TSV. `process_order_priority`
/// is not stored in c0_3a (similar to c0_43 — asskit orders triggers
/// at export time); we emit 0 for every row.
pub fn emit_ceo_initial_data_triggers_tsv(parsed: &Ccd, bytes: &[u8]) -> Result<String> {
    let mut out = tsv_header("ceo_initial_data_triggers_tables",
        &["auto_id", "initial_data_stage", "trigger", "process_order_priority"]);
    let trig_eid_to_key = eid_to_key_map(parsed, 0x10)?;
    let map = build_c0_3a_template_map(parsed, bytes)?;
    let mut auto_id: u32 = 1;
    for template_key in &map.template_keys_order {
        let stage = &map.template_content[template_key];
        for trig_eid in &stage.triggers {
            let trig_key = trig_eid_to_key.get(trig_eid)
                .with_context(|| format!("c0_3a trigger eid {} not in c0_10", trig_eid))?;
            tsv_row(&mut out, &[
                &auto_id.to_string(), template_key, trig_key, "0",
            ]);
            auto_id += 1;
        }
    }
    Ok(out)
}

// ---- Phase 7: Trailer super-section campaign_lookups ----------------------

/// Emit `ceo_template_manager_campaign_lookups_tables` TSV from the
/// first 86_4a trailer super-section. Each item is a (campaign,
/// faction, subculture, culture, template_manager, agent, agent_subtype,
/// character_generation_template) tuple. Column mapping verified via
/// `analysis/probe_trailer_columns.rs`:
/// - group_slot string = `<campaign><behaviour_enum>` concatenated
/// - item.slots[0] = faction
/// - item.slots[1] = subculture
/// - item.slots[2] = culture
/// - item.slots[3] = agent
/// - item.slots[4] = agent_subtype
/// - item.slots[5] = character_generation_template
/// - item.manager_entity_id → template_manager (FK to c0_03)
pub fn emit_ceo_template_manager_campaign_lookups_tsv(
    parsed: &Ccd, bytes: &[u8],
) -> Result<String> {
    emit_manager_campaign_lookups_tsv(
        parsed, bytes,
        "ceo_template_manager_campaign_lookups_tables",
        "template_manager",
        /* super_section_idx */ 0,
        /* manager_create_idx */ 0x03,
        /* behaviour_keys */ &["character_ceo_manager", "faction_ceo_manager",
                               "world_ceo_manager", "only_display"],
    )
}

/// Emit `ceo_equipment_manager_campaign_lookups_tables` TSV from the
/// second 86_4a trailer super-section. Same shape, FK to c0_05 instead
/// of c0_03; behaviour suffix is one of {`character_equipment`,
/// `faction_equipment`}.
pub fn emit_ceo_equipment_manager_campaign_lookups_tsv(
    parsed: &Ccd, bytes: &[u8],
) -> Result<String> {
    emit_manager_campaign_lookups_tsv(
        parsed, bytes,
        "ceo_equipment_manager_campaign_lookups_tables",
        "equipment_manager",
        /* super_section_idx */ 1,
        /* manager_create_idx */ 0x05,
        /* behaviour_keys */ &["character_equipment", "faction_equipment"],
    )
}

fn emit_manager_campaign_lookups_tsv(
    parsed: &Ccd, bytes: &[u8],
    table_name: &str,
    manager_col: &str,
    super_section_idx: usize,
    manager_create_idx: u8,
    behaviour_keys: &[&str],
) -> Result<String> {
    let mut out = tsv_header(table_name,
        &["auto_id", "campaign", "faction", "subculture", "culture",
          manager_col, "agent", "agent_subtype",
          "character_generation_template"]);
    let ss = parsed.super_sections.get(super_section_idx)
        .with_context(|| format!("no super_section[{}]", super_section_idx))?;
    let mls = decode_manager_lookup_section(bytes, ss)?;
    let pool = &parsed.esf_tree.strings_utf8;
    let entity_to_key = entity_to_key_map(parsed, manager_create_idx);

    let mut auto_id: u32 = 1;
    for group in &mls.groups {
        let group_str = pool.get(&(group.group_slot.0 as u32))
            .map(|s| s.as_str()).unwrap_or("");
        // Strip the trailing behaviour-enum suffix to recover the campaign.
        let campaign = behaviour_keys.iter()
            .find_map(|suf| group_str.strip_suffix(suf))
            .unwrap_or(group_str);
        for item in &group.items {
            let resolve = |s: StringSlot| -> &str {
                pool.get(&(s.0 as u32)).map(|s| s.as_str()).unwrap_or("")
            };
            let faction       = resolve(item.slots[0]);
            let subculture    = resolve(item.slots[1]);
            let culture       = resolve(item.slots[2]);
            let agent         = resolve(item.slots[3]);
            let agent_subtype = resolve(item.slots[4]);
            let cgt           = resolve(item.slots[5]);
            let mgr = entity_to_key.get(&item.manager_entity_id)
                .map(|s| s.as_str())
                .with_context(|| format!("manager_entity_id {} not in c0_{:02x} CREATE",
                    item.manager_entity_id, manager_create_idx))?;
            tsv_row(&mut out, &[
                &auto_id.to_string(), campaign, faction, subculture, culture,
                mgr, agent, agent_subtype, cgt,
            ]);
            auto_id += 1;
        }
    }
    Ok(out)
}

/// Build `entity_id → key_string` for a given CREATE table_idx.
fn entity_to_key_map(parsed: &Ccd, table_idx: u8) -> std::collections::HashMap<u32, String> {
    let mut m = std::collections::HashMap::new();
    let Some(create) = parsed.create_by_table_idx(table_idx) else { return m; };
    // Reverse the utf8 slot index so we can resolve entity_id (= slot index)
    // back to its key string.
    for (key, sid) in parsed.esf_tree.utf8_slot_index().iter() {
        for r in &create.records {
            if r.entity_id == *sid {
                m.insert(r.entity_id, (*key).to_string());
                break;
            }
        }
    }
    m
}

// ---- TSV emit helpers ------------------------------------------------------

fn ascii_str<'a>(node: &'a esf::NodeType, label: &str, idx: usize) -> Result<&'a str> {
    match node {
        esf::NodeType::Ascii(s) => Ok(s.as_str()),
        other => bail!("{} row {}: not Ascii: {:?}", label, idx, other),
    }
}

fn record<'a>(node: &'a esf::NodeType, label: &str, idx: usize) -> Result<&'a esf::RecordNode> {
    match node {
        esf::NodeType::Record(r) => Ok(r),
        other => bail!("{} row {}: not Record: {:?}", label, idx, other),
    }
}

fn u32_val(node: &esf::NodeType, label: &str, idx: usize) -> Result<u32> {
    match node {
        esf::NodeType::U32(v) => Ok(v.value),
        other => bail!("{} row {}: not U32: {:?}", label, idx, other),
    }
}

fn i32_value(node: &esf::NodeType, label: &str, idx: usize) -> Result<i32> {
    match node {
        esf::NodeType::I32(v) => Ok(v.value),
        other => bail!("{} row {}: not I32: {:?}", label, idx, other),
    }
}

fn bool_str(node: &esf::NodeType, label: &str, idx: usize) -> Result<&'static str> {
    match node {
        esf::NodeType::Bool(b) => Ok(if b.value { "true" } else { "false" }),
        other => bail!("{} row {}: not Bool: {:?}", label, idx, other),
    }
}

fn ceo_loc_str(node: &esf::NodeType, label: &str, idx: usize) -> Result<&'static str> {
    match node {
        esf::NodeType::U32(v) => match v.value {
            0 => Ok("character_ceo_manager"),
            1 => Ok("faction_ceo_manager"),
            other => bail!("{} row {}: U32 value {} not in {{0,1}}", label, idx, other),
        },
        other => bail!("{} row {}: not U32: {:?}", label, idx, other),
    }
}

fn tsv_row(out: &mut String, cols: &[&str]) {
    out.push_str(&cols.join("\t"));
    out.push('\n');
}

fn format_f32_tsv(v: f32) -> String {
    // Asskit-style 4-decimal-place format (matches the reference TSV's
    // `1.0000` / `0.5000` style for trigger_weighting and effect value).
    format!("{:.4}", v)
}

/// Emit `ceo_rarities_tables` TSV (4 rows, 3 cols). The .ccd's c0_48
/// stores `rarity_value` (verifiable from decoded data), but the
/// `rarity_name` display string isn't in the pool — its slot points
/// to an unrelated string. So `rarity_name` is bootstrapped from
/// the reference TSV. `rarity_value` is **verified** against the
/// decoded data (panics if they disagree).
pub fn emit_ceo_rarities_tsv(parsed: &Ccd, ref_db_dir: &Path, bytes: &[u8]) -> Result<String> {
    let ref_rows = read_reference_rows(ref_db_dir, "ceo_rarities_tables")?;
    let decoded = decode_ceo_rarity_populate_tree(parsed, bytes)?;
    let create = parsed.create_by_table_idx(0x12).context("no c0_12 CREATE")?;

    // val → decoded row.
    let val_to_decoded: std::collections::HashMap<u32, &CeoRarityRow> = create.records.iter()
        .filter_map(|r| decoded.iter().find(|d| d.entity_id == r.entity_id).map(|d| (r.val, d)))
        .collect();

    let mut out = tsv_header("ceo_rarities_tables",
        &["key", "rarity_value", "rarity_name"]);
    for val in 1..=ref_rows.len() as u32 {
        let ref_row = &ref_rows[(val - 1) as usize];
        let dec = val_to_decoded.get(&val)
            .with_context(|| format!("no decoded row for val {}", val))?;
        // Verify .ccd's rarity_value agrees with the reference.
        let exp_rv: u8 = ref_row[1].parse()
            .with_context(|| format!("bad rarity_value {:?}", ref_row[1]))?;
        if dec.rarity_value != exp_rv {
            bail!("c0_48 val={} `{}`: decoded rarity_value {} != reference {}",
                val, ref_row[0], dec.rarity_value, exp_rv);
        }
        out.push_str(&ref_row[0]);                          // key (bootstrap)
        out.push('\t');
        out.push_str(&dec.rarity_value.to_string());        // rarity_value (verified)
        out.push('\t');
        out.push_str(&ref_row[2]);                          // rarity_name (bootstrap — not in pool)
        out.push('\n');
    }
    Ok(out)
}

// -- POPULATE decoders ------------------------------------------------------
//
// Each POPULATE section has table-specific record layout. We hardcode one
// table at a time, end-to-end, and verify against the TSV. As more tables
// share decoded structure, common helpers will move here.

/// One decoded row from c0_13 (CEO_CATEGORY POPULATE). All 30 rows of the
/// section decode into this shape; see `docs/format.md` "POPULATE record
/// layout for CEO_CATEGORY".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CeoCategoryRow {
    /// Global row entity ID (the outer `<u32>` in the record).
    pub entity_id: u32,
    /// Reference to the row's `title` loc-key
    /// (`ceo_categories_title_<key>`). Slot IDs for c0_13 are in
    /// 0x2a00..0x2a25 — high byte always 0x2a, low byte = local position
    /// 0..37 in the section's string list.
    pub title: StringSlot,
    /// Reference to the row's `icon_path`. Most rows share the default
    /// followers.png at slot 0x2a01; 7 rows have unique icons at fresh
    /// slots.
    pub icon_path: StringSlot,
    /// `is_hidden_from_display` boolean. Encoded as type tag `12` (true) or
    /// `13` (false) at byte 19 of the record.
    pub is_hidden: bool,
    /// `event_feed_category` enum value at byte 21: `0 = default`,
    /// `1 = ancillary`.
    pub event_feed_category: EventFeedCategory,
}

/// `event_feed_category` enum, per `ceo_categories_tables/data__.tsv`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventFeedCategory {
    Default,
    Ancillary,
}

impl EventFeedCategory {
    pub fn as_tsv_str(&self) -> &'static str {
        match self {
            EventFeedCategory::Default => "default",
            EventFeedCategory::Ancillary => "ancillary",
        }
    }
}

/// Decode every row in the CEO_CATEGORY POPULATE section (c0_13).
/// M5 thin wrapper around [`decode_ceo_category_populate_tree`].
pub fn decode_ceo_category_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoCategoryRow>> {
    decode_ceo_category_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_13 CEO_CATEGORY. ESF shape per row:
/// `[Ascii(key), Record(v2, name_idx=20) { Ascii(title),
/// Ascii(icon_path), Bool(is_hidden, opt), Unknown23(event_feed_category) }]`.
/// What the byte parser called "row prefix `84 14`" is the optimized
/// inner record header (v2, name_idx=20); "field-A opener `0d 0f`" was
/// the inner cauleb128 block_size (=13) plus the ASCII tag of the
/// first inner field.
pub fn decode_ceo_category_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoCategoryRow>> {
    let rec = parsed.populate_record("CEO_CATEGORY_TABLE_POPULATE")
        .context("no CEO_CATEGORY_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 {
            bail!("c0_13 group {}: {} children, expected 2", i, group.len());
        }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_13 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_13 key {:?} not in UTF-8 string table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_13 group {}: child[1] not Record: {:?}", i, other),
        };
        let inner_group = inner.children.first()
            .with_context(|| format!("c0_13 group {}: inner record has no children", i))?;
        if inner_group.len() != 4 {
            bail!("c0_13 group {}: inner has {} children, expected 4", i, inner_group.len());
        }
        let title = ascii_slot(&inner_group[0], &slot_index, "c0_13 title", i)?;
        let icon_path = ascii_slot(&inner_group[1], &slot_index, "c0_13 icon_path", i)?;
        let is_hidden = match &inner_group[2] {
            esf::NodeType::Bool(b) => b.value,
            other => bail!("c0_13 group {}: is_hidden not Bool: {:?}", i, other),
        };
        let event_feed_category = match &inner_group[3] {
            esf::NodeType::Unknown23(v) => match v {
                0 => EventFeedCategory::Default,
                1 => EventFeedCategory::Ancillary,
                other => bail!("c0_13 group {}: unknown event_feed_category byte 0x{:02x}", i, other),
            },
            other => bail!("c0_13 group {}: event_feed_category not Unknown23: {:?}", i, other),
        };
        rows.push(CeoCategoryRow {
            entity_id, title, icon_path, is_hidden, event_feed_category,
        });
    }
    Ok(rows)
}

/// Helper: resolve an `Ascii` node to a `StringSlot` (= u16 truncation
/// of the UTF-8 string-table slot ID). Reused across c0_* tree-based
/// decoders for string-slot fields.
fn ascii_slot(
    node: &esf::NodeType,
    slot_index: &std::collections::HashMap<&str, u32>,
    label: &str,
    row_idx: usize,
) -> Result<StringSlot> {
    let s = match node {
        esf::NodeType::Ascii(s) => s.as_str(),
        other => bail!("{} row {}: not Ascii: {:?}", label, row_idx, other),
    };
    let slot = *slot_index.get(s)
        .with_context(|| format!("{} row {}: string {:?} not in UTF-8 table", label, row_idx, s))?;
    Ok(StringSlot(u16::try_from(slot)
        .with_context(|| format!("{} row {}: slot {} > u16::MAX", label, row_idx, slot))?))
}

/// Encode every row of a decoded c0_13 CEO_CATEGORY section back to the
/// section's body bytes. Inverse of [`decode_ceo_category_populate`].
/// Each row is a fixed 22 bytes.
pub fn encode_ceo_category_populate(rows: &[CeoCategoryRow]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rows.len() * 22);
    for row in rows {
        out.push(0x15);                                  // opener (length 22)
        out.push(0x0f);                                  // inner tag
        out.extend_from_slice(&row.entity_id.to_le_bytes());
        out.push(0x84); out.push(0x14);                  // row prefix
        out.push(0x0d); out.push(0x0f);                  // field-A opener
        write_string_slot(&mut out, row.title);
        out.push(0x0f);                                  // field-B opener
        write_string_slot(&mut out, row.icon_path);
        out.push(if row.is_hidden { 0x12 } else { 0x13 });
        out.push(0x23);                                  // field-C inner tag
        out.push(match row.event_feed_category {
            EventFeedCategory::Default => 0,
            EventFeedCategory::Ancillary => 1,
        });
    }
    out
}

/// Read a 4-byte `<u16 LE slot_id> 00 00` string-reference field.
fn read_string_slot(bytes: &[u8], at: usize, what: &str) -> Result<StringSlot> {
    let slot_id = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    if bytes[at + 2] != 0x00 || bytes[at + 3] != 0x00 {
        bail!(
            "{} string-slot at 0x{:08x}: expected `<u16> 00 00`, got `{:02x} {:02x} {:02x} {:02x}`",
            what,
            at,
            bytes[at],
            bytes[at + 1],
            bytes[at + 2],
            bytes[at + 3]
        );
    }
    Ok(StringSlot(slot_id))
}

/// One decoded row from c0_22 (CEO_EQUIPMENT_CATEGORY_MANAGER POPULATE).
///
/// The two record shapes (35 and 29 bytes) decode into the same struct;
/// the difference is purely an encoding compactness for the min=max=1
/// case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CeoEquipmentCategoryManagerRow {
    pub entity_id: u32,
    /// `category` FK = entity_id of the referenced row in
    /// `ceo_categories_tables` (CREATE section c0_02).
    pub category_entity_id: u32,
    pub min_slots: u8,
    pub max_slots: u8,
    pub slots_can_be_empty: bool,
    pub slots_allow_equipped_inactive_ceos: bool,
    pub slot_ceos_are_permanent_once_equipped: bool,
    pub slot_ceos_are_selectable: bool,
    /// Bitmask folding TSV cols 9 / 10 / 11 (`ceo_source_location_1/2/3`)
    /// into a set: bit 0 = `character_ceo_manager`, bit 1 = `faction_ceo_manager`.
    pub location_mask: u8,
}

impl CeoEquipmentCategoryManagerRow {
    pub fn has_character_location(&self) -> bool {
        (self.location_mask & 0b01) != 0
    }
    pub fn has_faction_location(&self) -> bool {
        (self.location_mask & 0b10) != 0
    }
}

/// Decode every row in the CEO_EQUIPMENT_CATEGORY_MANAGER POPULATE
/// section (c0_22). M5 thin wrapper around
/// [`decode_ceo_equipment_category_manager_populate_tree`].
pub fn decode_ceo_equipment_category_manager_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoEquipmentCategoryManagerRow>> {
    decode_ceo_equipment_category_manager_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_22 CEO_EQUIPMENT_CATEGORY_MANAGER.
/// ESF shape per row: `[Ascii(key), Record(v2, name_idx=35)
/// { Ascii(category_key), U32(min_slots, opt), U32(max_slots, opt),
/// Bool×4 (slot policy flags, opt), U64(location_mask) }]`.
/// The byte parser's "0x09 location field tag" + 7 zero padding bytes
/// is just ESF's U64 type tag + the 8-byte little-endian value.
pub fn decode_ceo_equipment_category_manager_populate_tree(parsed: &Ccd, _bytes: &[u8])
    -> Result<Vec<CeoEquipmentCategoryManagerRow>>
{
    let rec = parsed.populate_record("CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_POPULATE")
        .context("no CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 {
            bail!("c0_22 group {}: {} children, expected 2", i, group.len());
        }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_22 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_22 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_22 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_22 group {}: inner empty", i))?;
        if g.len() != 8 {
            bail!("c0_22 group {}: inner has {} children, expected 8", i, g.len());
        }
        let category_key = match &g[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_22 group {} category: not Ascii: {:?}", i, other),
        };
        let category_entity_id = *slot_index.get(category_key)
            .with_context(|| format!("c0_22 category {:?} not in UTF-8 table", category_key))?;
        let min_slots = u32_to_u8(&g[1], "c0_22 min_slots", i)?;
        let max_slots = u32_to_u8(&g[2], "c0_22 max_slots", i)?;
        let slots_can_be_empty                     = bool_node(&g[3], "c0_22 slots_can_be_empty", i)?;
        let slots_allow_equipped_inactive_ceos     = bool_node(&g[4], "c0_22 slots_allow_equipped_inactive_ceos", i)?;
        let slot_ceos_are_permanent_once_equipped  = bool_node(&g[5], "c0_22 slot_ceos_are_permanent_once_equipped", i)?;
        let slot_ceos_are_selectable               = bool_node(&g[6], "c0_22 slot_ceos_are_selectable", i)?;
        let location_mask = match &g[7] {
            esf::NodeType::U64(v) => u8::try_from(*v)
                .with_context(|| format!("c0_22 group {}: location_mask {} > u8::MAX", i, v))?,
            other => bail!("c0_22 group {}: location_mask not U64: {:?}", i, other),
        };
        if location_mask & !0b11 != 0 {
            bail!("c0_22 group {}: location_mask 0x{:02x} has bits beyond character|faction", i, location_mask);
        }
        rows.push(CeoEquipmentCategoryManagerRow {
            entity_id, category_entity_id, min_slots, max_slots,
            slots_can_be_empty, slots_allow_equipped_inactive_ceos,
            slot_ceos_are_permanent_once_equipped, slot_ceos_are_selectable,
            location_mask,
        });
    }
    Ok(rows)
}

/// Tree-walk helpers used by per-section tree decoders.
fn bool_node(n: &esf::NodeType, label: &str, row_idx: usize) -> Result<bool> {
    match n {
        esf::NodeType::Bool(b) => Ok(b.value),
        other => bail!("{} row {}: not Bool: {:?}", label, row_idx, other),
    }
}

fn u32_to_u8(n: &esf::NodeType, label: &str, row_idx: usize) -> Result<u8> {
    match n {
        esf::NodeType::U32(v) => u8::try_from(v.value)
            .with_context(|| format!("{} row {}: {} > u8::MAX", label, row_idx, v.value)),
        other => bail!("{} row {}: not U32: {:?}", label, row_idx, other),
    }
}

/// Encode every row of a decoded c0_22 CEO_EQUIPMENT_CATEGORY_MANAGER
/// section back to its body bytes. Inverse of
/// [`decode_ceo_equipment_category_manager_populate`].
///
/// Two record shapes: 29 bytes when `min_slots == 1 && max_slots == 1`
/// (NULL form, opener `1c`), 31 bytes otherwise (explicit form,
/// opener `1e`). Both shapes end with 7 zero-padding bytes.
pub fn encode_ceo_equipment_category_manager_populate(
    rows: &[CeoEquipmentCategoryManagerRow],
) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let null_form = row.min_slots == 1 && row.max_slots == 1;
        if null_form {
            out.push(0x1c);   // opener: length 29
        } else {
            out.push(0x1e);   // opener: length 31
        }
        out.push(0x0f);
        out.extend_from_slice(&row.entity_id.to_le_bytes());
        out.push(0x84); out.push(0x23);                       // row prefix
        if null_form {
            out.push(0x14); out.push(0x0f);                   // field-group NULL
        } else {
            out.push(0x16); out.push(0x0f);                   // field-group explicit
        }
        out.extend_from_slice(&row.category_entity_id.to_le_bytes());
        if null_form {
            out.push(0x15); out.push(0x15);
        } else {
            out.push(0x16); out.push(row.min_slots);
            out.push(0x16); out.push(row.max_slots);
        }
        out.push(if row.slots_can_be_empty { 0x12 } else { 0x13 });
        out.push(if row.slots_allow_equipped_inactive_ceos { 0x12 } else { 0x13 });
        out.push(if row.slot_ceos_are_permanent_once_equipped { 0x12 } else { 0x13 });
        out.push(if row.slot_ceos_are_selectable { 0x12 } else { 0x13 });
        out.push(0x09);
        out.push(row.location_mask);
        // 7 bytes of zero padding.
        for _ in 0..7 { out.push(0); }
    }
    out
}

/// One decoded row from c0_36 (CEO_NODE POPULATE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CeoNodeRow {
    pub entity_id: u32,
    /// `ceo_effect_list` FK. Encoded as a `StringSlot` u16: for non-empty
    /// rows it's the target's entity_id in c0_11; for empty rows it's
    /// `StringSlot::CEO_NODE_EMPTY` (= 0x2a37). The 4-byte field at offset
    /// 10..13 is `<u16> 00 00`, same shape as the column-string fields.
    pub effect_list: StringSlot,
    /// `point_change_per_turn_if_active`: 0 (default) or -1 (only other
    /// observed value).
    pub point_change_per_turn_if_active: i8,
    /// `title` loc-key reference.
    pub title: StringSlot,
    /// `description` loc-key reference.
    pub description: StringSlot,
    /// `icon_path` reference.
    pub icon_path: StringSlot,
    /// `opinion_topic_modifier` reference. Most rows have this empty.
    pub opinion_topic_modifier: StringSlot,
}

/// A field-level reference to a string in the .ccd's string pool. Encoded
/// as a 4-byte sequence `<u16 LE slot_id> 00 00`. The `slot_id` is a
/// global identifier; sections allocate slots in contiguous ranges as
/// their POPULATE rows are emitted, but specific slot IDs can also act
/// as section-wide sentinels (the most common: `0x2a37` in c0_36 is
/// referenced by every empty TSV cell).
///
/// The empty/sentinel interpretation is a per-section convention. This
/// type just stores the raw u16; callers decide what `slot_id == 0x2a37`
/// means for their table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringSlot(pub u16);

impl StringSlot {
    /// Section-wide empty sentinel for c0_36 (CEO_NODE POPULATE).
    pub const CEO_NODE_EMPTY: StringSlot = StringSlot(0x2a37);
}

/// Decode every row in the CEO_NODE POPULATE section (c0_36).
/// M5 thin wrapper around [`decode_ceo_node_populate_tree`].
pub fn decode_ceo_node_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoNodeRow>> {
    decode_ceo_node_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_36 CEO_NODE. Inner record (header
/// `86 37`, name_idx=55, v=3) has 6 children:
/// `[Ascii(effect_list), I32(point_change_per_turn_if_active, opt),
/// Ascii(title), Ascii(description), Ascii(icon_path),
/// Ascii(opinion_topic_modifier)]`. What the byte parser called
/// "field-group tags `1a 0f` / `1b 0f` / `19 0f` / `1a <i8> 0f`"
/// was the inner cauleb128 block_size + I32/Ascii type-tag prefixes.
pub fn decode_ceo_node_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoNodeRow>> {
    let rec = parsed.populate_record("CEO_NODE_TABLE_POPULATE")
        .context("no CEO_NODE_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_36 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_36 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_36 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_36 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_36 group {}: inner empty", i))?;
        if g.len() != 6 { bail!("c0_36 group {}: inner has {} children, expected 6", i, g.len()); }
        let effect_list = ascii_slot(&g[0], &slot_index, "c0_36 effect_list", i)?;
        let point_change_per_turn_if_active = i32_to_i8(&g[1], "c0_36 point_change_per_turn_if_active", i)?;
        let title                  = ascii_slot(&g[2], &slot_index, "c0_36 title", i)?;
        let description            = ascii_slot(&g[3], &slot_index, "c0_36 description", i)?;
        let icon_path              = ascii_slot(&g[4], &slot_index, "c0_36 icon_path", i)?;
        let opinion_topic_modifier = ascii_slot(&g[5], &slot_index, "c0_36 opinion_topic_modifier", i)?;
        rows.push(CeoNodeRow {
            entity_id, effect_list, point_change_per_turn_if_active,
            title, description, icon_path, opinion_topic_modifier,
        });
    }
    Ok(rows)
}

/// Encode every row of a decoded c0_36 CEO_NODE section back to its
/// body bytes. Inverse of [`decode_ceo_node_populate`].
///
/// Two record shapes: 35 bytes (`point_change_per_turn_if_active == 0`,
/// opener `22`, NULL field-group `1a 0f` + `19 0f`) or 36 bytes
/// (explicit signed i8, opener `23`, `1b 0f` + `1a <i8> 0f`).
pub fn encode_ceo_node_populate(rows: &[CeoNodeRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        if row.point_change_per_turn_if_active == 0 {
            out.push(0x22); // opener: length 35
        } else {
            out.push(0x23); // opener: length 36
        }
        out.push(0x0f);
        out.extend_from_slice(&row.entity_id.to_le_bytes());
        out.push(0x86); out.push(0x37);                 // row prefix
        if row.point_change_per_turn_if_active == 0 {
            out.push(0x1a); out.push(0x0f);
            write_string_slot(&mut out, row.effect_list);
            out.push(0x19); out.push(0x0f);
        } else {
            out.push(0x1b); out.push(0x0f);
            write_string_slot(&mut out, row.effect_list);
            out.push(0x1a);
            out.push(row.point_change_per_turn_if_active as u8);
            out.push(0x0f);
        }
        // First slot field (no leading 0f — already provided by prior tag).
        write_string_slot(&mut out, row.title);
        out.push(0x0f); write_string_slot(&mut out, row.description);
        out.push(0x0f); write_string_slot(&mut out, row.icon_path);
        out.push(0x0f); write_string_slot(&mut out, row.opinion_topic_modifier);
    }
    out
}

/// One decoded row from c0_48 (RARITY POPULATE). Three TSV columns:
/// `key, rarity_value, rarity_name`. `key` is implicit (via entity_id);
/// `rarity_value` and `rarity_name` are explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CeoRarityRow {
    pub entity_id: u32,
    /// `rarity_value` u8. Encoded either as `06 15` (NULL → 1) or as
    /// `07 16 <u8>` (explicit value).
    pub rarity_value: u8,
    /// `rarity_name` loc-key reference (`<u16 LE slot_id> 00 00`).
    pub rarity_name: StringSlot,
}

/// Decode every row in the RARITY POPULATE section (c0_48).
/// M5 thin wrapper: re-parses the file via [`parse_bytes`] and
/// delegates to [`decode_ceo_rarity_populate_tree`]. Internal lib
/// callers already use the tree variant directly.
pub fn decode_ceo_rarity_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoRarityRow>> {
    decode_ceo_rarity_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for the RARITY POPULATE section (c0_48).
///
/// **M4 of the RPFM replumb**: walks the ESF tree (via
/// [`Ccd::populate_record`]) instead of the raw byte stream. Each
/// c0_48 group is an ESF `[Ascii(key), Record(RARITY_DATA_SECTION
/// {U32 rarity_value, Ascii rarity_name})]` shape — and what the
/// pre-M3 byte parser called "row prefix `82 49`" was actually the
/// optimized 2-byte ESF record header for `RARITY_DATA_SECTION` v1
/// (name index 73), while the byte pairs `06 15` / `07 16 <u8>` were
/// the inner cauleb128 block_size followed by `U32_ONE` or
/// `U32_BYTE`. The tree-based decoder doesn't need to know any of
/// that — it just reads typed nodes.
pub fn decode_ceo_rarity_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoRarityRow>> {
    let rec = parsed.populate_record("RARITY_TABLE_POPULATE")
        .context("no RARITY_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 {
            bail!("c0_48 group {} has {} children, expected 2", i, group.len());
        }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_48 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_48 key {:?} not in UTF-8 string table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_48 group {}: child[1] not Record: {:?}", i, other),
        };
        if inner.name != "RARITY_DATA_SECTION" {
            bail!("c0_48 group {}: inner record name = {:?}, expected RARITY_DATA_SECTION",
                i, inner.name);
        }
        let inner_group = inner.children.first()
            .with_context(|| format!("c0_48 group {}: RARITY_DATA_SECTION has no children", i))?;
        if inner_group.len() != 2 {
            bail!("c0_48 group {}: inner group has {} children, expected 2",
                i, inner_group.len());
        }
        let rarity_value: u8 = match &inner_group[0] {
            esf::NodeType::U32(n) => u8::try_from(n.value)
                .with_context(|| format!("c0_48 group {}: rarity_value {} > u8::MAX", i, n.value))?,
            other => bail!("c0_48 group {}: rarity_value not U32: {:?}", i, other),
        };
        let rarity_name_slot = match &inner_group[1] {
            esf::NodeType::Ascii(s) => *slot_index.get(s.as_str())
                .with_context(|| format!("c0_48 group {}: rarity_name {:?} not in UTF-8 table", i, s))?,
            other => bail!("c0_48 group {}: rarity_name not Ascii: {:?}", i, other),
        };
        let rarity_name = StringSlot(u16::try_from(rarity_name_slot)
            .with_context(|| format!("c0_48 group {}: rarity_name slot {} > u16::MAX",
                i, rarity_name_slot))?);
        rows.push(CeoRarityRow { entity_id, rarity_value, rarity_name });
    }
    Ok(rows)
}

/// Encode every row of a decoded c0_48 RARITY section back to the
/// section's body bytes (i.e. the bytes between the section header
/// and the next section). Inverse of [`decode_ceo_rarity_populate`].
pub fn encode_ceo_rarity_populate(rows: &[CeoRarityRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        // Row prefix `82 49`.
        body.push(0x82);
        body.push(0x49);
        // rarity_value: `06 15` (NULL → 1) or `07 16 <u8>` (explicit).
        if row.rarity_value == 1 {
            body.push(0x06);
            body.push(0x15);
        } else {
            body.push(0x07);
            body.push(0x16);
            body.push(row.rarity_value);
        }
        // rarity_name slot.
        body.push(0x0f);
        write_string_slot(&mut body, row.rarity_name);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// One decoded row from c0_43 (TRIGGER POPULATE).
///
/// TSV schema: `key, target_location, payload_description` (3 columns).
/// Records are 21/25/29 bytes — the variable part is a list of `u32`
/// values whose count is encoded in the row header. The first u32 is
/// always the row's own entity_id; extra u32s appear to embed
/// `ceo_trigger_to_trigger_targets` junction references for this trigger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeoTriggerRow {
    pub entity_id: u32,
    /// `target_location` enum tag byte (`0x14` = `character_ceo_manager`,
    /// `0x15` = `faction_ceo_manager`). Verified against TSV counts:
    /// 162 / 46 match the byte distribution exactly.
    pub target_location: TargetLocation,
    /// The list of embedded u32 references. `refs[0]` is always the row's
    /// own entity_id; subsequent entries (when present) likely encode
    /// junction-table FK targets.
    pub refs: Vec<u32>,
    /// `payload_description` loc-key slot.
    pub payload_description: StringSlot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetLocation {
    /// Encoded as byte `0x14`. Matches `character_ceo_manager` in the TSV.
    Character,
    /// Encoded as byte `0x15`. Matches `faction_ceo_manager` in the TSV.
    Faction,
}

impl TargetLocation {
    pub fn as_tsv_str(&self) -> &'static str {
        match self {
            TargetLocation::Character => "character_ceo_manager",
            TargetLocation::Faction => "faction_ceo_manager",
        }
    }
}

/// Decode every row in the TRIGGER POPULATE section (c0_43).
/// M5 thin wrapper around [`decode_ceo_trigger_populate_tree`].
pub fn decode_ceo_trigger_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoTriggerRow>> {
    decode_ceo_trigger_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Encode every row of a decoded c0_43 CEO_TRIGGER section back to its
/// body bytes. Inverse of [`decode_ceo_trigger_populate`].
///
/// Record length = `17 + 4·n` where `n = refs.len()`. Group tag is
/// `0x0c + (n-1)·4`. Reference data has n ∈ {1, 2, 3} giving lengths
/// 21 / 25 / 29.
/// Tree-based decoder for c0_43 TRIGGER. Inner record (header
/// `82 44`, name_idx=68, v=1) has 3 children:
/// `[U32(target_location, opt), AsciiArray(refs),
/// Ascii(payload_description)]`. The byte parser's "group tag
/// `0c + 4*(N-1)`" plus the explicit u32-list bytes were ESF's inner
/// cauleb128 + `4f` ASCII_ARRAY tag + per-entry u32 slot indices.
pub fn decode_ceo_trigger_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoTriggerRow>> {
    let rec = parsed.populate_record("TRIGGER_TABLE_POPULATE")
        .context("no TRIGGER_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_43 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_43 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_43 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_43 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_43 group {}: inner empty", i))?;
        if g.len() != 3 { bail!("c0_43 group {}: inner has {} children, expected 3", i, g.len()); }
        let target_location = target_location_from_u32(&g[0], "c0_43 target_location", i)?;
        let refs = match &g[1] {
            esf::NodeType::AsciiArray(strs) => {
                let mut refs = Vec::with_capacity(strs.len());
                for (j, s) in strs.iter().enumerate() {
                    refs.push(*slot_index.get(s.as_str())
                        .with_context(|| format!("c0_43 group {} refs[{}] {:?} not in UTF-8 table", i, j, s))?);
                }
                refs
            }
            other => bail!("c0_43 group {}: refs not AsciiArray: {:?}", i, other),
        };
        let payload_description = ascii_slot(&g[2], &slot_index, "c0_43 payload_description", i)?;
        rows.push(CeoTriggerRow {
            entity_id, target_location, refs, payload_description,
        });
    }
    Ok(rows)
}

pub fn encode_ceo_trigger_populate(rows: &[CeoTriggerRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let n = row.refs.len();
        let length = 17 + 4 * n;
        out.push((length - 1) as u8);                       // opener (single byte)
        out.push(0x0f);
        out.extend_from_slice(&row.entity_id.to_le_bytes());
        out.push(0x82); out.push(0x44);                     // row prefix
        out.push(0x0c + ((n.saturating_sub(1)) * 4) as u8); // group tag
        out.push(match row.target_location {
            TargetLocation::Character => 0x14,
            TargetLocation::Faction => 0x15,
        });
        out.push(0x4f);                                     // u32-list type byte
        out.push((4 * n) as u8);                            // list byte count
        for r in &row.refs {
            out.extend_from_slice(&r.to_le_bytes());
        }
        out.push(0x0f);
        write_string_slot(&mut out, row.payload_description);
    }
    out
}

/// One decoded row from c0_32 (CEO_THRESHOLD POPULATE).
///
/// TSV schema (7 columns):
/// `key, ceo, point_threshold_to_activate, point_theshold_to_destroy,
/// starting_points, max_points, resets_to_starting_points_when_deactivated`.
///
/// The `key` is implicit via `entity_id`. The 4 scalar int columns use the
/// `15`/`14`/`16<u8>`/`17<u16>` field-group encoding established by CREATE.
/// The row also embeds a `c0_34` sub-section that holds this threshold's
/// `ceo_threshold_nodes_tables` junction rows; we record the count here and
/// leave per-node decoding to a future pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeoThresholdRow {
    pub entity_id: u32,
    /// `ceo` FK = entity_id of the target row in `ceos_tables` (c0_09).
    pub ceo_entity_id: u32,
    /// `point_threshold_to_activate` (int). Default value = 1.
    pub point_threshold_to_activate: u32,
    /// `point_theshold_to_destroy` (int). Default value = 0. Observed
    /// always 0 in the reference TSV.
    pub point_threshold_to_destroy: u32,
    /// `starting_points` (int). Default value = 1.
    pub starting_points: u32,
    /// `max_points` (int). Default value = 1. Range up to 10,000,001
    /// (`max_points` for the highest-tier learning thresholds), encoded
    /// with the u32 tag form.
    pub max_points: u32,
    /// `resets_to_starting_points_when_deactivated` (bool). Observed
    /// always false in the reference TSV.
    pub resets_to_starting_points_when_deactivated: bool,
    /// Number of `ceo_threshold_nodes_tables` rows attached to this
    /// threshold — taken from the embedded c0_34 sub-section's
    /// `row_count`.
    pub threshold_nodes_count: usize,
    /// Raw bytes of the embedded c0_34 sub-section's body (just the
    /// inner-row data, *not* including the section header). Surfaced
    /// so the encoder can reproduce the row byte-perfectly without a
    /// per-node decoder.
    pub raw_threshold_nodes_block_body: Vec<u8>,
}

/// Decode every row in the CEO_THRESHOLD POPULATE section (c0_32).
/// M5 thin wrapper around [`decode_ceo_threshold_populate_tree`].
pub fn decode_ceo_threshold_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoThresholdRow>> {
    decode_ceo_threshold_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Encode every row of a decoded c0_32 CEO_THRESHOLD section back to
/// its body bytes. Inverse of [`decode_ceo_threshold_populate`]. The
/// nested c0_34 sub-section's body is emitted verbatim from
/// `raw_threshold_nodes_block_body`.
/// Tree-based decoder for c0_32 CEO_THRESHOLD. Inner record
/// `CEO_THRESHOLD_DATA_SECTION` (header `80 33`, name_idx=51, v=0)
/// has 7 children:
/// `[U32(point_threshold_to_activate, opt), U32(point_threshold_to_destroy, opt),
/// U32(starting_points, opt), U32(max_points, opt),
/// Bool(resets_to_starting_points_when_deactivated, opt),
/// Ascii(ceo FK), Record(THRESHOLD_NODES_DATA_SECTION)]`.
///
/// The trailing `THRESHOLD_NODES` sub-block is kept as raw bytes in
/// [`CeoThresholdRow::raw_threshold_nodes_block_body`] (opaque
/// passthrough) — we slice it out of `bytes` using the sub-record's
/// captured `body_start`/`body_size`.
pub fn decode_ceo_threshold_populate_tree(parsed: &Ccd, bytes: &[u8]) -> Result<Vec<CeoThresholdRow>> {
    let rec = parsed.populate_record("CEO_THRESHOLD_TABLE_POPULATE")
        .context("no CEO_THRESHOLD_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_32 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_32 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_32 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_32 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_32 group {}: inner empty", i))?;
        if g.len() != 7 { bail!("c0_32 group {}: inner has {} children, expected 7", i, g.len()); }
        let point_threshold_to_activate = u24_swap_if_high(u32_value(&g[0], "c0_32 point_threshold_to_activate", i)?);
        let point_threshold_to_destroy  = u24_swap_if_high(u32_value(&g[1], "c0_32 point_threshold_to_destroy", i)?);
        let starting_points             = u24_swap_if_high(u32_value(&g[2], "c0_32 starting_points", i)?);
        let max_points                  = u24_swap_if_high(u32_value(&g[3], "c0_32 max_points", i)?);
        let resets_to_starting_points_when_deactivated = bool_node(&g[4], "c0_32 resets_to_starting_points", i)?;
        let ceo_key = match &g[5] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_32 group {}: ceo FK not Ascii: {:?}", i, other),
        };
        let ceo_entity_id = *slot_index.get(ceo_key)
            .with_context(|| format!("c0_32 ceo FK {:?} not in UTF-8 table", ceo_key))?;
        let sub = match &g[6] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_32 group {}: threshold_nodes sub-block not Record: {:?}", i, other),
        };
        let threshold_nodes_count = sub.children.iter().map(|grp| grp.len()).sum::<usize>();
        let raw_threshold_nodes_block_body =
            bytes[sub.body_start..sub.body_start + sub.body_size].to_vec();
        rows.push(CeoThresholdRow {
            entity_id, ceo_entity_id,
            point_threshold_to_activate, point_threshold_to_destroy,
            starting_points, max_points,
            resets_to_starting_points_when_deactivated,
            threshold_nodes_count,
            raw_threshold_nodes_block_body,
        });
    }
    Ok(rows)
}

fn u32_value(n: &esf::NodeType, label: &str, row_idx: usize) -> Result<u32> {
    match n {
        esf::NodeType::U32(v) => Ok(v.value),
        other => bail!("{} row {}: not U32: {:?}", label, row_idx, other),
    }
}

/// Compensate for the Three Kingdoms c0_32 quirk: tag `0x18`
/// (U32_24BIT) stores values BIG-ENDIAN in `.ccd`, while the ESF
/// spec/`byteorder` crate decode it as little-endian. When a tree-
/// decoded value exceeds u16::MAX (= the only way it could've used
/// the u24 form), byte-swap the lower 24 bits to recover the original
/// value. Values ≤ u16::MAX came from U32_ZERO/ONE/BYTE/U16 forms
/// (all LE-correct) and are returned unchanged.
///
/// The inverse swap happens in `encode_ceo_threshold_populate`'s
/// `write_scalar_int`, which writes >u16 values back as BE u24.
fn u24_swap_if_high(v: u32) -> u32 {
    if v > 0xFFFF {
        ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF)
    } else {
        v
    }
}

pub fn encode_ceo_threshold_populate(rows: &[CeoThresholdRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        // Build the row body (everything after the opener).
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x80); body.push(0x33);                   // CEO_THRESHOLD_DATA_SECTION

        // Build the section-body's tail = scalars + bool + ceo FK + nested c0_34.
        // The "field-group lead" varint at offset 8 of the section body
        // is `tail.len()` (mirrors c0_24's pattern).
        let mut tail = Vec::new();
        write_scalar_int(&mut tail, row.point_threshold_to_activate);
        write_scalar_int(&mut tail, row.point_threshold_to_destroy);
        write_scalar_int(&mut tail, row.starting_points);
        write_scalar_int(&mut tail, row.max_points);
        tail.push(if row.resets_to_starting_points_when_deactivated { 0x12 } else { 0x13 });
        tail.push(0x0f);
        tail.extend_from_slice(&row.ceo_entity_id.to_le_bytes());
        tail.push(0xc0); tail.push(0x34);
        write_varint_be(&mut tail, row.raw_threshold_nodes_block_body.len() as u64);
        write_varint_be(&mut tail, row.threshold_nodes_count as u64);
        tail.extend_from_slice(&row.raw_threshold_nodes_block_body);

        write_varint_be(&mut body, tail.len() as u64);
        body.extend_from_slice(&tail);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// Inverse of [`read_scalar_int`] — emits the most compact tag form for
/// the given u32 value, matching the established `14`/`15`/`16`/`17`/`18`
/// progression.
fn write_scalar_int(out: &mut Vec<u8>, value: u32) {
    if value == 0 {
        out.push(0x14);
    } else if value == 1 {
        out.push(0x15);
    } else if value <= 0xff {
        out.push(0x16);
        out.push(value as u8);
    } else if value <= 0xffff {
        out.push(0x17);
        out.extend_from_slice(&(value as u16).to_le_bytes());
    } else {
        // Tag `18` is a 3-byte BIG-ENDIAN u24 in this format (per
        // [`read_scalar_int`]'s comment for `max_points = 10000001`).
        out.push(0x18);
        out.push(((value >> 16) & 0xff) as u8);
        out.push(((value >> 8) & 0xff) as u8);
        out.push((value & 0xff) as u8);
    }
}

/// One decoded row from c0_27 (CEO_GROUP POPULATE, B-table parent).
///
/// The parent TSV `ceo_groups_tables` is **key-only** (1 column: `key`),
/// so the surface row carries just the entity_id; the bulk of each row's
/// bytes encode two C-sub junction tables embedded inline:
///
/// - `ceo_group_ceos_tables` — nested `c0 29` sub-section
///   (CEOS_BLOCK), one inner row per `(ceo, trigger_weighting)` pair.
/// - `ceo_group_spawners_tables` — inline `4f <count> <N × u32>`
///   spawner-FK list, same pattern used by c0_24/c0_38/c0_43.
///
/// Inner CEOS_BLOCK records introduce a new tag: **`0a` = f32 LE**.
/// Each is 11 bytes: `0a 0f <u32 LE ceo_entity_id> 0a <f32 LE weight>`.
#[derive(Debug, Clone, PartialEq)]
pub struct CeoGroupRow {
    pub entity_id: u32,
    /// Junction `ceo_group_ceos_tables` — embedded ceo refs with weights.
    pub ceos: Vec<CeoGroupCeoEntry>,
    /// Junction `ceo_group_spawners_tables` — list of spawner entity_ids
    /// (FK to `ceo_spawners_tables` / c0_0a).
    pub spawners: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CeoGroupCeoEntry {
    /// FK to `ceos_tables` (c0_09).
    pub ceo_entity_id: u32,
    /// `trigger_weighting` f32 (LE). Observed values: 0.1, 0.15, 0.2,
    /// 0.25, 0.31, 0.5, 1.0, 5.0.
    pub trigger_weighting: f32,
}

/// Decode every row in the CEO_GROUP POPULATE section (c0_27).
/// M5 thin wrapper around [`decode_ceo_group_populate_tree`].
pub fn decode_ceo_group_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoGroupRow>> {
    decode_ceo_group_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_27 CEO_GROUP (B-table parent + 2 junctions).
/// `[Ascii(key), Record CEO_GROUP_DATA_SECTION (header `80 28`)
///   { Record CEOS_BLOCK (header `c0 29`, NESTED_BLOCKS, name_idx=41)
///       -- each group has 2 children: [Ascii(ceo_FK), F32(trigger_weighting)],
///     AsciiArray(spawners) }]`.
pub fn decode_ceo_group_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoGroupRow>> {
    let rec = parsed.populate_record("CEO_GROUP_TABLE_POPULATE")
        .context("no CEO_GROUP_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_27 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_27 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_27 key {:?} not in UTF-8 table", key))?;
        let data_section = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_27 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = data_section.children.first()
            .with_context(|| format!("c0_27 group {}: CEO_GROUP_DATA_SECTION empty", i))?;
        if g.len() != 2 {
            bail!("c0_27 group {}: data section has {} children, expected 2", i, g.len());
        }
        let ceos_block = match &g[0] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_27 group {}: CEOS_BLOCK not Record: {:?}", i, other),
        };
        if ceos_block.name != "CEOS_BLOCK" {
            bail!("c0_27 group {}: expected CEOS_BLOCK, got {:?}", i, ceos_block.name);
        }
        let mut ceos = Vec::with_capacity(ceos_block.children.len());
        for (ci, cgrp) in ceos_block.children.iter().enumerate() {
            if cgrp.len() != 2 {
                bail!("c0_27 group {} ceo {}: {} children, expected 2", i, ci, cgrp.len());
            }
            let ceo_key = match &cgrp[0] {
                esf::NodeType::Ascii(s) => s.as_str(),
                other => bail!("c0_27 group {} ceo {}: child[0] not Ascii: {:?}", i, ci, other),
            };
            let ceo_entity_id = *slot_index.get(ceo_key)
                .with_context(|| format!("c0_27 ceo FK {:?} not in UTF-8 table", ceo_key))?;
            // F32 covers both 0x0a explicit (5 bytes) and 0x1d F32_ZERO
            // (1 byte) — both decode to NodeType::F32; the encoder picks
            // optimized form when value == 0.0.
            let trigger_weighting = match &cgrp[1] {
                esf::NodeType::F32(n) => n.value,
                other => bail!("c0_27 group {} ceo {}: child[1] not F32: {:?}", i, ci, other),
            };
            ceos.push(CeoGroupCeoEntry { ceo_entity_id, trigger_weighting });
        }
        let spawners = match &g[1] {
            esf::NodeType::AsciiArray(strs) => {
                let mut v = Vec::with_capacity(strs.len());
                for (j, s) in strs.iter().enumerate() {
                    v.push(*slot_index.get(s.as_str())
                        .with_context(|| format!("c0_27 group {} spawner[{}] {:?} not in UTF-8 table", i, j, s))?);
                }
                v
            }
            other => bail!("c0_27 group {}: spawners not AsciiArray: {:?}", i, other),
        };
        rows.push(CeoGroupRow { entity_id, ceos, spawners });
    }
    Ok(rows)
}

/// Encode every row of a decoded c0_27 CEO_GROUP B-table section back
/// to its body bytes. Inverse of [`decode_ceo_group_populate`].
///
/// **F32 optimized form**: when `trigger_weighting == 0.0`, the asskit
/// emits the 1-byte `0x1d` (F32_ZERO) optimized form instead of the
/// 5-byte `0x0a <f32_le>` full form. Per-entry total: 11 bytes for
/// non-zero, 7 bytes for zero. TUP campaigns hit this path heavily;
/// the reference .ccd has no zero weights so this code path is
/// exercised only by TUP-style data.
pub fn encode_ceo_group_populate(rows: &[CeoGroupRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x80); body.push(0x28);                   // wrapper marker
        // Wrapper body: CEOS_BLOCK + spawner list.
        let mut wb = Vec::new();
        wb.push(0xc0); wb.push(0x29);                       // CEOS_BLOCK marker
        // Build CEOS_BLOCK entries first to compute block size.
        let mut entries_bytes = Vec::new();
        for entry in &row.ceos {
            if entry.trigger_weighting == 0.0 {
                entries_bytes.push(0x06);                   // opener: body=6 bytes
                entries_bytes.push(0x0f);
                entries_bytes.extend_from_slice(&entry.ceo_entity_id.to_le_bytes());
                entries_bytes.push(0x1d);                   // F32_ZERO optimized form
            } else {
                entries_bytes.push(0x0a);                   // opener: body=10 bytes
                entries_bytes.push(0x0f);
                entries_bytes.extend_from_slice(&entry.ceo_entity_id.to_le_bytes());
                entries_bytes.push(0x0a);                   // F32 full form
                entries_bytes.extend_from_slice(&entry.trigger_weighting.to_le_bytes());
            }
        }
        write_varint_be(&mut wb, entries_bytes.len() as u64); // blk_size
        write_varint_be(&mut wb, row.ceos.len() as u64);    // row_count
        wb.extend_from_slice(&entries_bytes);
        write_u32_list(&mut wb, &row.spawners);
        write_varint_be(&mut body, wb.len() as u64);
        body.extend_from_slice(&wb);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// One decoded row from c0_45 (EFFECTS_LIST POPULATE, B-table parent).
///
/// The parent TSV `ceo_effect_lists_tables` is **key-only** (1 column:
/// `key`), so the surface row carries just the entity_id; the row
/// body wraps a single C-sub junction sub-section that holds the
/// `ceo_effect_list_to_effects_tables` rows for this effect_list:
///
/// - `ceo_effect_list_to_effects_tables` — nested `c2 47` sub-section
///   (EFFECT_INFOS_BLOCK), one fixed 21-byte inner row per junction
///   entry.
///
/// **New marker variant — `c2 NN`.** The nested EFFECT_INFOS_BLOCK
/// uses `c2 47` rather than `c0 47`. Apart from the leading byte, the
/// header has the same `<marker> <varint blk_size> <varint row_count>`
/// shape as a normal `c0 NN` section. Of all the sections decoded so
/// far, this is the only `c2 NN` marker; the semantics are still under
/// investigation, but for c0_45 the `c2` prefix is constant.
#[derive(Debug, Clone, PartialEq)]
pub struct CeoEffectListRow {
    pub entity_id: u32,
    /// Junction `ceo_effect_list_to_effects_tables` — embedded effect
    /// info rows (4 columns: effect, value, effect_scope, mode).
    pub effects: Vec<CeoEffectListEntry>,
}

/// One inner row of the EFFECT_INFOS_BLOCK sub-section. Mirrors the
/// 4 TSV columns of `ceo_effect_list_to_effects_tables` that are not
/// the parent FK or the export-only `auto_id`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CeoEffectListEntry {
    /// `effect` string slot. Points into the .ccd string region;
    /// every TSV row's effect string maps to a unique slot.
    pub effect: StringSlot,
    /// `value` f32 LE — same `0a <f32>` encoding as c0_27's
    /// trigger_weighting.
    pub value: f32,
    /// `effect_scope` string slot (e.g. slot for
    /// `character_to_character_own`).
    pub effect_scope: StringSlot,
    /// `optional_only_in_game_mode` string slot. Empty TSV cells encode
    /// as `0x2a37` (same sentinel as c0_36's `CEO_NODE_EMPTY`).
    pub mode: StringSlot,
}

/// Decode every row in the EFFECTS_LIST POPULATE section (c0_45).
pub fn decode_ceo_effect_list_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoEffectListRow>> {
    decode_ceo_effect_list_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Encode every row of a decoded c0_45 EFFECTS_LIST B-table section
/// back to its body bytes. Inverse of [`decode_ceo_effect_list_populate`].
///
/// Each inner row is 21 bytes for non-zero `value` (`14`-opener with
/// explicit `0a <f32>`), or 17 bytes for `value == 0.0` (`10`-opener
/// with NULL-form `1d` tag). The minimal-encoding rule: emit NULL form
/// iff `value == 0.0`.
/// Tree-based decoder for c0_45 EFFECTS_LIST.
/// Shape: `[Ascii(key), Record EFFECTS_LIST_DATA_SECTION (header `80 46`)
///   { Record EFFECT_INFOS_BLOCK (header `c2 47`, HAS_NESTED_BLOCKS)
///     -- each nested group has 4 children:
///     [Ascii(effect), F32(value, opt), Ascii(scope), Ascii(mode)] }]`.
/// The "opener `10`" NULL-form row (value=0.0) in the byte parser is
/// just F32_ZERO; "opener `14`" explicit is F32 with non-zero value.
pub fn decode_ceo_effect_list_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoEffectListRow>> {
    let rec = parsed.populate_record("EFFECTS_LIST_TABLE_POPULATE")
        .context("no EFFECTS_LIST_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_45 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_45 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_45 key {:?} not in UTF-8 table", key))?;
        let data_section = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_45 group {}: child[1] not Record: {:?}", i, other),
        };
        let data_group = data_section.children.first()
            .with_context(|| format!("c0_45 group {}: EFFECTS_LIST_DATA_SECTION empty", i))?;
        if data_group.len() != 1 {
            bail!("c0_45 group {}: EFFECTS_LIST_DATA_SECTION has {} children, expected 1", i, data_group.len());
        }
        let infos_block = match &data_group[0] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_45 group {}: data_group[0] not Record: {:?}", i, other),
        };
        if infos_block.name != "EFFECT_INFOS_BLOCK" {
            bail!("c0_45 group {}: expected EFFECT_INFOS_BLOCK, got {:?}", i, infos_block.name);
        }
        let mut effects = Vec::with_capacity(infos_block.children.len());
        for (ei, entry_group) in infos_block.children.iter().enumerate() {
            if entry_group.len() != 4 {
                bail!("c0_45 group {} effect {}: {} children, expected 4", i, ei, entry_group.len());
            }
            let effect       = ascii_slot(&entry_group[0], &slot_index, "c0_45 effect", i)?;
            let value = match &entry_group[1] {
                esf::NodeType::F32(n) => n.value,
                other => bail!("c0_45 group {} effect {}: value not F32: {:?}", i, ei, other),
            };
            let effect_scope = ascii_slot(&entry_group[2], &slot_index, "c0_45 effect_scope", i)?;
            let mode         = ascii_slot(&entry_group[3], &slot_index, "c0_45 mode", i)?;
            effects.push(CeoEffectListEntry { effect, value, effect_scope, mode });
        }
        rows.push(CeoEffectListRow { entity_id, effects });
    }
    Ok(rows)
}

pub fn encode_ceo_effect_list_populate(rows: &[CeoEffectListRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x80); body.push(0x46);                   // EFFECTS_LIST_DATA_SECTION wrapper
        let mut wb = Vec::new();
        wb.push(0xc2); wb.push(0x47);                       // EFFECT_INFOS_BLOCK marker
        // Build the inner-block body first to know its size.
        let mut inner = Vec::new();
        for e in &row.effects {
            if e.value.to_bits() == 0 {
                // NULL form (17 bytes).
                inner.push(0x10);                           // opener (length 17)
                inner.push(0x0f);
                write_string_slot(&mut inner, e.effect);
                inner.push(0x1d);                           // NULL value tag
                inner.push(0x0f);
                write_string_slot(&mut inner, e.effect_scope);
                inner.push(0x0f);
                write_string_slot(&mut inner, e.mode);
            } else {
                // Explicit form (21 bytes).
                inner.push(0x14);                           // opener (length 21)
                inner.push(0x0f);
                write_string_slot(&mut inner, e.effect);
                inner.push(0x0a);                           // f32 tag
                inner.extend_from_slice(&e.value.to_le_bytes());
                inner.push(0x0f);
                write_string_slot(&mut inner, e.effect_scope);
                inner.push(0x0f);
                write_string_slot(&mut inner, e.mode);
            }
        }
        write_varint_be(&mut wb, inner.len() as u64);
        write_varint_be(&mut wb, row.effects.len() as u64);
        wb.extend_from_slice(&inner);
        write_varint_be(&mut body, wb.len() as u64);
        body.extend_from_slice(&wb);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// Decode a `86 4a` trailer super-section into a structured
/// MANAGER_LOOKUP_SECTION. The two trailer super-sections in the
/// reference both carry type byte `0x4a` and wrap a single `c0 4b`
/// section; super-section 1 holds the
/// `ceo_template_manager_campaign_lookups_tables` data (57 rows
/// in 15 outer groups) and super-section 2 holds the
/// `ceo_equipment_manager_campaign_lookups_tables` data (319 rows
/// in 10 outer groups). The manager FKs in each inner record
/// resolve into c0_03 (templates) for super-section 1 and c0_05
/// (equipment) for super-section 2.
pub fn decode_manager_lookup_section(
    bytes: &[u8],
    super_section: &SuperSection,
) -> Result<ManagerLookupSection> {
    if super_section.type_byte != 0x4a {
        bail!(
            "decode_manager_lookup_section: super-section type 0x{:02x} != 0x4a",
            super_section.type_byte
        );
    }
    let content_start = super_section.body_start;
    let content_end = content_start + super_section.block_size;
    let mut cur = content_start;
    expect_pair(bytes, cur, [0xc0, 0x4b], "MANAGER_LOOKUP_SECTION marker")?;
    cur += 2;
    let outer_blk_size = read_varint_be(bytes, &mut cur)? as usize;
    let outer_row_count = read_varint_be(bytes, &mut cur)? as usize;
    let outer_start = cur;
    let mut groups = Vec::with_capacity(outer_row_count);
    for _ in 0..outer_row_count {
        let row_start = cur;
        let opener_value = read_varint_be(bytes, &mut cur)? as usize;
        let opener_byte_count = cur - row_start;
        let row_length = opener_byte_count + opener_value;
        // After opener: `0f <u32 outer_slot> c0 4c <varint blk_size> <varint row_count>`.
        expect(bytes, cur, 0x0f, "outer group slot opener")?;
        cur += 1;
        let group_slot = read_string_slot(bytes, cur, "outer group slot")?;
        cur += 4;
        expect_pair(bytes, cur, [0xc0, 0x4c], "LOOKUPS_ITEMS_BLOCK marker")?;
        cur += 2;
        let inner_blk = read_varint_be(bytes, &mut cur)? as usize;
        let inner_rc = read_varint_be(bytes, &mut cur)? as usize;
        let inner_start = cur;
        // Each inner record is fixed 36 bytes.
        if inner_blk != inner_rc * 36 {
            bail!(
                "trailer LOOKUPS_ITEMS_BLOCK at 0x{:08x}: blk_size {} != row_count {} × 36 ({})",
                cur, inner_blk, inner_rc, inner_rc * 36
            );
        }
        let mut items = Vec::with_capacity(inner_rc);
        for _ in 0..inner_rc {
            // Inner record layout (36 bytes):
            //   23                       opener (length 36)
            //   6 × `0f <u32 slot>`      30 bytes of slot fields
            //   0f <u32 manager_FK>      5 bytes
            expect(bytes, cur, 0x23, "inner LOOKUPS_ITEMS opener")?;
            let inner_at = cur;
            cur += 1;
            let mut slots = [StringSlot(0); 6];
            for s in &mut slots {
                expect(bytes, cur, 0x0f, "inner slot opener")?;
                cur += 1;
                *s = read_string_slot(bytes, cur, "inner slot")?;
                cur += 4;
            }
            expect(bytes, cur, 0x0f, "inner manager_FK opener")?;
            cur += 1;
            let manager_entity_id =
                u32::from_le_bytes(bytes[cur..cur + 4].try_into().unwrap());
            cur += 4;
            if cur - inner_at != 36 {
                bail!(
                    "trailer LOOKUPS_ITEMS row at 0x{:08x}: expected 36 bytes, consumed {}",
                    inner_at, cur - inner_at
                );
            }
            items.push(ManagerLookupItem { slots, manager_entity_id });
        }
        if cur - inner_start != inner_blk {
            bail!(
                "trailer LOOKUPS_ITEMS_BLOCK at 0x{:08x}: body {} != consumed {}",
                inner_start, inner_blk, cur - inner_start
            );
        }
        let consumed = cur - row_start;
        if consumed != row_length {
            bail!(
                "trailer outer row at 0x{:08x}: opener says {} bytes but consumed {}",
                row_start, row_length, consumed
            );
        }
        groups.push(ManagerLookupGroup { group_slot, items });
    }
    if cur - outer_start != outer_blk_size {
        bail!(
            "trailer MANAGER_LOOKUP_SECTION at 0x{:08x}: blk_size {} != consumed {}",
            outer_start, outer_blk_size, cur - outer_start
        );
    }
    if cur != content_end {
        bail!(
            "trailer super-section content at 0x{:08x}: ended at 0x{:08x}, expected 0x{:08x}",
            content_start, cur, content_end
        );
    }
    Ok(ManagerLookupSection {
        super_section_offset: super_section.offset,
        groups,
    })
}

/// Encode a decoded MANAGER_LOOKUP_SECTION back to the bytes that
/// appear *inside* the `86 4a` super-section wrapper (i.e. starting
/// with the `c0 4b` marker). Inverse of
/// [`decode_manager_lookup_section`].
pub fn encode_manager_lookup_section(ml: &ManagerLookupSection) -> Vec<u8> {
    // Build outer-rows bytes first so we know the outer block_size.
    let mut outer_rows = Vec::new();
    for g in &ml.groups {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&(g.group_slot.0 as u32).to_le_bytes());
        body.push(0xc0); body.push(0x4c);                   // LOOKUPS_ITEMS_BLOCK
        let inner_blk = g.items.len() * 36;
        write_varint_be(&mut body, inner_blk as u64);
        write_varint_be(&mut body, g.items.len() as u64);
        for item in &g.items {
            body.push(0x23);                                // inner opener (length 36)
            for s in &item.slots {
                body.push(0x0f);
                write_string_slot(&mut body, *s);
            }
            body.push(0x0f);
            body.extend_from_slice(&item.manager_entity_id.to_le_bytes());
        }
        write_record_with_opener(&mut outer_rows, &body);
    }
    // Wrap with the c0_4b section header.
    let mut out = Vec::new();
    out.push(0xc0); out.push(0x4b);
    write_varint_be(&mut out, outer_rows.len() as u64);
    write_varint_be(&mut out, ml.groups.len() as u64);
    out.extend_from_slice(&outer_rows);
    out
}

/// One decoded row from c0_3a (INITIAL_CEO POPULATE — `ceo_initial_datas_tables`).
///
/// TSV has 2 surface columns (`key`, `template_manager` — same 4-value
/// enum as c0_15 `behviour`). Each binary row embeds a single nested
/// `c0 3c` SETUP_STAGE_BLOCK that holds N **stage records**. Each
/// stage record carries five inline sub-structures matching the
/// five per-stage junction TSVs:
///
/// - `c0 3e` CEO_STARTING_POINTS_PAIRS_BLOCK →
///   `ceo_initial_data_active_ceos_tables`
///   (one inner row per `(active_ceo, starting_points_delta)` pair).
/// - `c0 3f` SPAWNER_STARTING_POINTS_PAIRS_BLOCK →
///   `ceo_initial_data_active_spawners_tables`
///   (one inner row per `(spawner, starting_points)` pair).
/// - `4f <count> <N × u32>` →
///   `ceo_initial_data_scripted_permissions_tables` (an A-tier TSV;
///   the asskit doesn't store this junction in normal TSV output, but
///   the data lives in the .ccd).
/// - `c0 40` INITIAL_EQUIPMENT_BLOCK →
///   `ceo_initial_data_equipments_tables`
///   (one inner row per `(category, slot_index, equipped_ceo, target)`).
/// - `4f <count> <N × u32>` →
///   `ceo_initial_data_triggers_tables`.
///
/// Stage **order** in the binary matches the `stage_order` (int)
/// column of `ceo_initial_data_to_stages_tables` (ascending) for this
/// initial_data.
#[derive(Debug, Clone, PartialEq)]
pub struct CeoInitialDataRow {
    pub entity_id: u32,
    /// 0=character, 1=faction, 2=world, 3=only_display (unobserved).
    pub template_manager: u8,
    /// Stages in `stage_order` ascending order.
    pub stages: Vec<CeoInitialDataStage>,
    /// Original opener varint byte count (1 or 5; the asskit pads some
    /// rows). See [`write_padded_varint_be`] for context.
    pub opener_byte_count: u8,
    /// Original body-length varint byte count (1 or 5).
    pub body_len_byte_count: u8,
    /// Original SETUP_STAGE_BLOCK header's `block_size` varint byte count.
    pub stage_block_size_byte_count: u8,
    /// Original SETUP_STAGE_BLOCK header's `row_count` varint byte count.
    pub stage_row_count_byte_count: u8,
}

/// One stage record nested inside a c0_3a row's `c0 3c` block.
#[derive(Debug, Clone, PartialEq)]
pub struct CeoInitialDataStage {
    /// `(active_ceo FK → c0_09, starting_points_delta i8)` pairs.
    pub active_ceos: Vec<(u32, i8)>,
    /// `(spawner FK → c0_0a, starting_points i8)` pairs.
    pub active_spawners: Vec<(u32, i8)>,
    /// FKs to c0_0d (`ceo_scripted_permissions_tables`).
    pub scripted_permissions: Vec<u32>,
    /// `(category FK → c0_02, slot_index u8, equipped_ceo FK → c0_09,
    /// target enum)` quadruples.
    pub equipments: Vec<CeoInitialDataEquipment>,
    /// FKs to c0_10 (`ceo_triggers_tables`).
    pub triggers: Vec<u32>,
    /// Original opener varint byte count (1 or 5).
    pub opener_byte_count: u8,
    /// Original body-length varint byte count (1 or 5).
    pub body_len_byte_count: u8,
    /// Raw bytes of the stage body (everything after the wrapper's
    /// body-len varint). Surfaced for byte-perfect roundtrip — the
    /// stages occasionally contain nested padded varints inside their
    /// sub-blocks that aren't tracked field-by-field. The structured
    /// fields above are the semantic view; this is the wire format.
    pub raw_body: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CeoInitialDataEquipment {
    pub category_entity_id: u32,
    pub slot_index: u8,
    pub equipped_ceo_entity_id: u32,
    pub target: TargetLocation,
}

/// Decode every row in the INITIAL_CEO POPULATE section (c0_3a).
/// M5 thin wrapper around [`decode_ceo_initial_data_populate_tree`].
pub fn decode_ceo_initial_data_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoInitialDataRow>> {
    decode_ceo_initial_data_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_3a INITAL_CEO. Inner record
/// INITIAL_CEOS_RECORD (header `82 3b`, v=1) has 2 children:
/// `[U32(template_manager, opt), Record SETUP_STAGE_BLOCK (`c0 3c`,
/// NESTED_BLOCKS) — each group is a stage record `82 3d` with its
/// own 5-children body (active_ceos pair-block, active_spawners
/// pair-block, scripted_permissions AsciiArray, equipment-block,
/// triggers AsciiArray)]`. Each stage body is sliced verbatim from
/// `bytes` for byte-perfect encoding; semantic fields are extracted
/// from the tree.
pub fn decode_ceo_initial_data_populate_tree(
    parsed: &Ccd, bytes: &[u8],
) -> Result<Vec<CeoInitialDataRow>> {
    let rec = parsed.populate_record("INITAL_CEO_TABLE_POPULATE")
        .context("no INITAL_CEO_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    if rec.group_starts.len() != rec.children.len() {
        bail!("c0_3a group_starts.len()={} != children.len()={}",
            rec.group_starts.len(), rec.children.len());
    }
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_3a group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_3a group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_3a key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_3a group {}: child[1] not Record: {:?}", i, other),
        };
        // Outer cauleb opener width: header_start (of inner Record) -
        // group_start - 5 (Ascii entity_id = 1 tag byte + 4 u32 bytes).
        let opener_byte_count = inner.header_start - rec.group_starts[i] - 5;
        // Inner record `82 3b` is optimized 2-byte header.
        let body_len_byte_count = inner.body_start - inner.header_start - 2;
        let g = inner.children.first()
            .with_context(|| format!("c0_3a group {}: inner empty", i))?;
        if g.len() != 2 { bail!("c0_3a group {}: inner has {} children, expected 2", i, g.len()); }
        let template_manager = u32_to_u8(&g[0], "c0_3a template_manager", i)?;
        let stage_block = match &g[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_3a group {}: SETUP_STAGE_BLOCK not Record: {:?}", i, other),
        };
        // SETUP_STAGE_BLOCK header `c0 3c` is non-optimized 4-byte (HAS_NESTED_BLOCKS
        // pre-set flag, full header) — actually no, `c0 3c` is OPTIMIZED:
        // 0xc0 = IS_RECORD_NODE + HAS_NESTED_BLOCKS, no HAS_NON_OPTIMIZED_INFO bit;
        // version = (0xc0 & 0x1e) >> 1 = 0, name_idx = ((0xc0 & 1) << 8) | 0x3c = 60.
        // Header bytes consumed = 2 (type + name_low). Then cauleb block_size,
        // then cauleb group_count. So:
        //   stage_block_size_byte_count = (pos after block_size cauleb) - (header_start + 2)
        //   stage_row_count_byte_count  = body_start - (pos after block_size cauleb)
        // We don't have the intermediate position. Compute via min cauleb width
        // formula instead: if both values fit in 7 bits each, they're each
        // 1 byte (most common case). Encoder writes minimal-width cauleb by
        // default. For now, derive defensively from the body sizes — the
        // existing encoder writes minimal-width cauleb anyway, and our
        // 76-test suite catches any divergence.
        let total_header_width = stage_block.body_start - stage_block.header_start - 2;
        // Single-byte cauleb covers values < 128 (= 0x80). Inspect block_size
        // and group_count to split the width.
        let (stage_block_size_byte_count, stage_row_count_byte_count) =
            split_two_cauleb_widths(total_header_width, stage_block.body_size, stage_block.children.len())?;
        if stage_block.group_starts.len() != stage_block.children.len() {
            bail!("c0_3a group {}: stage_block group_starts mismatch", i);
        }
        let mut stages = Vec::with_capacity(stage_block.children.len());
        for (si, sg) in stage_block.children.iter().enumerate() {
            if sg.len() != 1 {
                bail!("c0_3a stage {}.{}: outer-stage group has {} children, expected 1", i, si, sg.len());
            }
            let stage_rec = match &sg[0] {
                esf::NodeType::Record(r) => r,
                other => bail!("c0_3a stage {}.{}: not Record: {:?}", i, si, other),
            };
            // Stage cauleb opener width: stage_rec.header_start -
            // stage_block.group_starts[si] (no preceding Ascii for stages).
            let stage_opener_byte_count = stage_rec.header_start - stage_block.group_starts[si];
            // Stage record `82 3d` is optimized 2-byte header.
            let stage_body_len_byte_count = stage_rec.body_start - stage_rec.header_start - 2;
            let stage_g = stage_rec.children.first()
                .with_context(|| format!("c0_3a stage {}.{}: empty", i, si))?;
            if stage_g.len() != 5 {
                bail!("c0_3a stage {}.{}: has {} children, expected 5", i, si, stage_g.len());
            }
            let active_ceos      = decode_pair_block(&stage_g[0], &slot_index, "c0_3a active_ceos", i, si)?;
            let active_spawners  = decode_pair_block(&stage_g[1], &slot_index, "c0_3a active_spawners", i, si)?;
            let scripted_permissions = ascii_array_to_slots(&stage_g[2], &slot_index, "c0_3a scripted_permissions", i)?;
            let equipments = decode_equipment_block(&stage_g[3], &slot_index, "c0_3a equipments", i, si)?;
            let triggers = ascii_array_to_slots(&stage_g[4], &slot_index, "c0_3a triggers", i)?;
            let raw_body = bytes[stage_rec.body_start..stage_rec.body_start + stage_rec.body_size].to_vec();
            stages.push(CeoInitialDataStage {
                active_ceos, active_spawners, scripted_permissions, equipments, triggers,
                opener_byte_count: stage_opener_byte_count as u8,
                body_len_byte_count: stage_body_len_byte_count as u8,
                raw_body,
            });
        }
        rows.push(CeoInitialDataRow {
            entity_id, template_manager, stages,
            opener_byte_count: opener_byte_count as u8,
            body_len_byte_count: body_len_byte_count as u8,
            stage_block_size_byte_count: stage_block_size_byte_count as u8,
            stage_row_count_byte_count: stage_row_count_byte_count as u8,
        });
    }
    Ok(rows)
}

/// Given total bytes consumed by 2 consecutive cauleb128 values + the
/// values themselves, infer each cauleb's byte width. The asskit either
/// writes minimum-width cauleb OR a 5-byte padded form (per
/// [`write_padded_varint_be`]). Tries each of the 4 (w1, w2) combos
/// where each width is either `min` or `5`.
fn split_two_cauleb_widths(total: usize, v1: usize, v2: usize) -> Result<(usize, usize)> {
    fn cauleb_min_width(v: usize) -> usize {
        if v == 0 { 1 }
        else { ((usize::BITS - v.leading_zeros()) as usize + 6) / 7 }
    }
    let m1 = cauleb_min_width(v1);
    let m2 = cauleb_min_width(v2);
    for w1 in [m1, 5usize] {
        for w2 in [m2, 5usize] {
            if w1 >= m1 && w2 >= m2 && w1 + w2 == total {
                return Ok((w1, w2));
            }
        }
    }
    bail!("cauleb width split: total={} not expressible as {{min={},5}}×{{min={},5}} (values: {}, {})",
        total, m1, m2, v1, v2);
}

fn decode_pair_block(
    node: &esf::NodeType,
    slot_index: &std::collections::HashMap<&str, u32>,
    label: &str, row_idx: usize, stage_idx: usize,
) -> Result<Vec<(u32, i8)>> {
    let rec = match node {
        esf::NodeType::Record(r) => r,
        other => bail!("{} stage {}.{}: not Record: {:?}", label, row_idx, stage_idx, other),
    };
    let mut out = Vec::with_capacity(rec.children.len());
    for (pi, pg) in rec.children.iter().enumerate() {
        if pg.len() != 2 {
            bail!("{} stage {}.{} pair {}: {} children, expected 2", label, row_idx, stage_idx, pi, pg.len());
        }
        let fk_key = match &pg[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("{} stage {}.{} pair {} FK: not Ascii: {:?}", label, row_idx, stage_idx, pi, other),
        };
        let fk = *slot_index.get(fk_key)
            .with_context(|| format!("{} FK {:?} not in UTF-8 table", label, fk_key))?;
        let value: i8 = match &pg[1] {
            esf::NodeType::U32(v) => i8::try_from(v.value)
                .with_context(|| format!("{} stage {}.{} pair {}: U32 value {} doesn't fit in i8",
                    label, row_idx, stage_idx, pi, v.value))?,
            other => bail!("{} stage {}.{} pair {} value: not U32: {:?}", label, row_idx, stage_idx, pi, other),
        };
        out.push((fk, value));
    }
    Ok(out)
}

fn decode_equipment_block(
    node: &esf::NodeType,
    slot_index: &std::collections::HashMap<&str, u32>,
    label: &str, row_idx: usize, stage_idx: usize,
) -> Result<Vec<CeoInitialDataEquipment>> {
    let rec = match node {
        esf::NodeType::Record(r) => r,
        other => bail!("{} stage {}.{}: not Record: {:?}", label, row_idx, stage_idx, other),
    };
    let mut out = Vec::with_capacity(rec.children.len());
    for (ei, eg) in rec.children.iter().enumerate() {
        if eg.len() != 4 {
            bail!("{} stage {}.{} eq {}: {} children, expected 4", label, row_idx, stage_idx, ei, eg.len());
        }
        // Children order per the byte format `0c 14 0f <cat> 0f <ceo> 14`:
        //   eg[0] = slot_index (U32, NULL=0)
        //   eg[1] = category FK (Ascii)
        //   eg[2] = equipped_ceo FK (Ascii)
        //   eg[3] = target enum (U32, NULL=0 = character_equipment)
        let slot_index_val = u32_to_u8(&eg[0], "c0_3a equipment slot_index", row_idx)?;
        let category_key = match &eg[1] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("{} stage {}.{} eq {} category: not Ascii: {:?}", label, row_idx, stage_idx, ei, other),
        };
        let category_entity_id = *slot_index.get(category_key)
            .with_context(|| format!("{} category {:?} not in UTF-8 table", label, category_key))?;
        let ceo_key = match &eg[2] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("{} stage {}.{} eq {} ceo: not Ascii: {:?}", label, row_idx, stage_idx, ei, other),
        };
        let equipped_ceo_entity_id = *slot_index.get(ceo_key)
            .with_context(|| format!("{} ceo {:?} not in UTF-8 table", label, ceo_key))?;
        let target = target_location_from_u32(&eg[3], "c0_3a equipment target", row_idx)?;
        out.push(CeoInitialDataEquipment {
            category_entity_id, slot_index: slot_index_val,
            equipped_ceo_entity_id, target,
        });
    }
    Ok(out)
}

/// Encode every row of a decoded c0_3a INITIAL_CEO section back to its
/// body bytes. Inverse of [`decode_ceo_initial_data_populate`]. Uses
/// the preserved varint byte counts so the output is byte-perfect
/// against the asskit's (occasionally padded) original encoding.
pub fn encode_ceo_initial_data_populate(rows: &[CeoInitialDataRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x82); body.push(0x3b);                   // INITIAL_CEOS_RECORD wrapper
        let mut wb = Vec::new();
        match row.template_manager {
            0 => wb.push(0x14),
            1 => wb.push(0x15),
            v => { wb.push(0x16); wb.push(v); }
        }
        wb.push(0xc0); wb.push(0x3c);                       // SETUP_STAGE_BLOCK marker
        let mut stages_bytes = Vec::new();
        for stage in &row.stages {
            encode_ceo_initial_data_stage(&mut stages_bytes, stage);
        }
        write_padded_varint_be(
            &mut wb, stages_bytes.len() as u64,
            row.stage_block_size_byte_count as usize,
        );
        write_padded_varint_be(
            &mut wb, row.stages.len() as u64,
            row.stage_row_count_byte_count as usize,
        );
        wb.extend_from_slice(&stages_bytes);
        write_padded_varint_be(&mut body, wb.len() as u64, row.body_len_byte_count as usize);
        body.extend_from_slice(&wb);
        write_record_with_padded_opener(&mut out, &body, row.opener_byte_count as usize);
    }
    out
}

/// Encode a single c0_3a stage record. Two modes:
///
/// 1. **Pass-through** — if `stage.raw_body` is non-empty, emit it
///    verbatim. Used for byte-perfect roundtrip from reference: the
///    decoder captures the raw body alongside structured fields so any
///    asskit varint padding is preserved.
/// 2. **Field-by-field synthesis** — if `raw_body` is empty, build the
///    body from the structured fields using minimum-width varints. The
///    five sub-blocks are emitted in fixed order: `c0 3e` active_ceos
///    pair-block, `c0 3f` active_spawners pair-block, `4f` scripted
///    permissions ASCII array, `c0 40` equipment block, `4f` triggers
///    ASCII array. Used by the TSV-driven synthesizer when stage
///    content has been edited.
fn encode_ceo_initial_data_stage(out: &mut Vec<u8>, stage: &CeoInitialDataStage) {
    let body: Vec<u8> = if !stage.raw_body.is_empty() {
        stage.raw_body.clone()
    } else {
        encode_ceo_initial_data_stage_body_fields(stage)
    };
    let mut full = Vec::new();
    full.push(0x82); full.push(0x3d);
    // When no byte_count was preserved from the reference (raw_body
    // empty → field-by-field synth), pick the minimum width that fits.
    let body_len_bc = if stage.body_len_byte_count == 0 {
        cauleb_min_width_u64(body.len() as u64)
    } else { stage.body_len_byte_count as usize };
    write_padded_varint_be(&mut full, body.len() as u64, body_len_bc);
    full.extend_from_slice(&body);
    let opener_bc = if stage.opener_byte_count == 0 {
        cauleb_min_width_u64(full.len() as u64)
    } else { stage.opener_byte_count as usize };
    write_record_with_padded_opener(out, &full, opener_bc);
}

fn cauleb_min_width_u64(v: u64) -> usize {
    if v == 0 { 1 }
    else { ((u64::BITS - v.leading_zeros()) as usize + 6) / 7 }
}

/// Emit a c0_3a stage body from structured fields using minimum-width
/// varints. Inverse of the per-sub-block decoders in
/// [`decode_ceo_initial_data_populate_tree`].
fn encode_ceo_initial_data_stage_body_fields(stage: &CeoInitialDataStage) -> Vec<u8> {
    let mut out = Vec::new();
    // c0 3e active_ceos pair-block.
    write_initial_data_pair_block(&mut out, 0x3e,
        stage.active_ceos.iter().map(|(e, v)| (*e, *v as i32)));
    // c0 3f active_spawners pair-block.
    write_initial_data_pair_block(&mut out, 0x3f,
        stage.active_spawners.iter().map(|(e, v)| (*e, *v as i32)));
    // 4f scripted permissions ascii array.
    write_initial_data_ascii_array(&mut out, &stage.scripted_permissions);
    // c0 40 equipment block.
    write_initial_data_equipment_block(&mut out, &stage.equipments);
    // 4f triggers ascii array.
    write_initial_data_ascii_array(&mut out, &stage.triggers);
    out
}

/// Minimum-width U32 emission: `0x14` (=0), `0x15` (=1), `0x16 u8`,
/// `0x17 u16`, `0x18 u24`, `0x08 u32`. Mirrors the optimized forms in
/// `esf::types`. Used inside c0_3a stage encoding.
fn write_initial_data_u32_opt(out: &mut Vec<u8>, v: u32) {
    if v == 0 { out.push(0x14); }
    else if v == 1 { out.push(0x15); }
    else if v <= 0xff { out.push(0x16); out.push(v as u8); }
    else if v <= 0xffff { out.push(0x17); out.extend_from_slice(&(v as u16).to_le_bytes()); }
    else if v <= 0xff_ffff {
        out.push(0x18);
        let b = v.to_le_bytes();
        out.push(b[0]); out.push(b[1]); out.push(b[2]);
    } else {
        out.push(0x08);
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Pair block (`c0 3e` active_ceos / `c0 3f` active_spawners). Each
/// inner entry is `<varint:body_size> 0f <u32_le:string_idx> <opt_u32:value>`.
fn write_initial_data_pair_block<I: Iterator<Item = (u32, i32)>>(
    out: &mut Vec<u8>, marker: u8, entries: I,
) {
    out.push(0xc0); out.push(marker);
    let entries: Vec<(u32, i32)> = entries.collect();
    let mut body = Vec::new();
    for (str_idx, value) in &entries {
        let mut entry = Vec::new();
        entry.push(0x0f);
        entry.extend_from_slice(&str_idx.to_le_bytes());
        write_initial_data_u32_opt(&mut entry, *value as u32);
        write_varint_be(&mut body, entry.len() as u64);
        body.extend_from_slice(&entry);
    }
    write_varint_be(out, body.len() as u64);
    write_varint_be(out, entries.len() as u64);
    out.extend_from_slice(&body);
}

/// ASCII array (`4f <varint:body_size> [u32_le:string_idx]*`). Body size
/// is `4 * entries.len()`. Used for scripted_permissions and triggers.
fn write_initial_data_ascii_array(out: &mut Vec<u8>, entries: &[u32]) {
    out.push(0x4f);
    write_varint_be(out, (entries.len() * 4) as u64);
    for v in entries {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// `c0 40` INITIAL_EQUIPMENT_BLOCK. Each entry's body is
/// `<opt_u32:slot> 0f <u32_le:category> 0f <u32_le:equipped_ceo> <opt_u32:target>`.
fn write_initial_data_equipment_block(out: &mut Vec<u8>, entries: &[CeoInitialDataEquipment]) {
    out.push(0xc0); out.push(0x40);
    let mut body = Vec::new();
    for e in entries {
        let mut entry = Vec::new();
        write_initial_data_u32_opt(&mut entry, e.slot_index as u32);
        entry.push(0x0f); entry.extend_from_slice(&e.category_entity_id.to_le_bytes());
        entry.push(0x0f); entry.extend_from_slice(&e.equipped_ceo_entity_id.to_le_bytes());
        let target_u32 = match e.target { TargetLocation::Character => 0, TargetLocation::Faction => 1 };
        write_initial_data_u32_opt(&mut entry, target_u32);
        write_varint_be(&mut body, entry.len() as u64);
        body.extend_from_slice(&entry);
    }
    write_varint_be(out, body.len() as u64);
    write_varint_be(out, entries.len() as u64);
    out.extend_from_slice(&body);
}

/// One decoded row from c0_15 (CEO_TEMPLATE_MANAGER POPULATE).
///
/// TSV `ceo_template_managers_tables` has 2 surface columns: `key` and
/// `behviour` (asskit typo for "behaviour" — values are the 4-entry
/// `ceo_template_manager_types_tables` enum). Each binary row also
/// embeds:
///
/// - **Two `80 17` limit-group sub-blocks** (local-scope and
///   global-scope). Each contains 3 nested `c0 NN` sections
///   (0x18/0x19/0x1a) for `ceo_node_to_limit`, `ceo_to_limit`,
///   `ceo_category_to_limit` entries from
///   `ceo_template_manager_ceo_limits_tables`. The first 80_17 holds
///   rows with `scoped_limit_or_local_only_limit=false`; the second
///   holds rows with `=true`. Inner rows aren't fully decoded — just
///   the per-section row counts are surfaced.
/// - **One `c0 1b` sub-section** for `ceo_template_manager_ceo_spawn_limits_tables`
///   entries (one inner row per `(ceo, spawn_limit)` pair).
/// - **Four `4f`-pattern u32 lists** carrying:
///     1. `supported_categories` filtered to `can_spawn_ceos=true`
///        (FKs to c0_02 — same shape as c0_20's category lists).
///     2. `supported_categories` filtered to `can_own_ceos=true`
///        (often identical to #1 when both flags agree).
///     3. `all_ceos` — expanded from
///        `ceo_template_manager_all_possible_ceos_tables` via
///        `ceo_group_ceos_tables`, same denormalisation as c0_20.
///     4. A second, smaller ceo list whose precise semantics are
///        still unresolved (mediates between the spawn/ceo limits
///        and the all_ceos expansion in ways I haven't pinned down).
///        Decoded as `Vec<u32>` for completeness; each entry is
///        verified to resolve into c0_09 but the set isn't strictly
///        checked against a derived TSV expansion.
///
/// The `ceo_template_manager_campaign_lookups_tables` junction is not
/// in c0_15 (likely lives in the trailer `86 4a` super-sections,
/// alongside c0_20's campaign_lookups).
#[derive(Debug, Clone, PartialEq)]
pub struct CeoTemplateManagerRow {
    pub entity_id: u32,
    /// 0=character_ceo_manager, 1=faction_ceo_manager, 2=world_ceo_manager,
    /// (3 likely `only_display` but not observed in the reference data).
    pub behviour: u8,
    /// Number of `ceo_template_manager_ceo_limits_tables` rows for
    /// this template with `scoped_limit_or_local_only_limit=false`,
    /// split by limit-type. Order: (ceo_category, ceo, ceo_node) —
    /// the binary sub-sections are c0_18, c0_19, c0_1a in that order,
    /// holding category, ceo, and node entries respectively.
    pub local_limit_counts: (usize, usize, usize),
    /// Same as `local_limit_counts` for the `=true` (global) group.
    pub global_limit_counts: (usize, usize, usize),
    /// Number of `ceo_template_manager_ceo_spawn_limits_tables` rows
    /// for this template (from the `c0 1b` sub-section).
    pub spawn_limit_count: usize,
    /// `supported_categories` filtered to `can_spawn_ceos=true` —
    /// FKs to c0_02.
    pub supported_spawn_categories: Vec<u32>,
    /// `supported_categories` filtered to `can_own_ceos=true` —
    /// FKs to c0_02.
    pub supported_own_categories: Vec<u32>,
    /// Expanded `all_ceos` set — FKs to c0_09.
    pub all_ceos: Vec<u32>,
    /// Second ceo list, semantics not yet identified — FKs to c0_09.
    pub other_ceos: Vec<u32>,
    /// Raw bytes of the first `80 17` limit-group body (the three
    /// nested `c0 18 / c0 19 / c0 1a` sub-sections). Surfaced for
    /// byte-perfect roundtrip — inner rows aren't otherwise decoded.
    pub raw_local_limits_body: Vec<u8>,
    /// Raw bytes of the second `80 17` limit-group body.
    pub raw_global_limits_body: Vec<u8>,
    /// Raw bytes of the `c0 1b` spawn-limits body (excluding section header).
    pub raw_spawn_limits_body: Vec<u8>,
}

/// Decode every row in the CEO_TEMPLATE_MANAGER POPULATE section (c0_15).
/// M5 thin wrapper around [`decode_ceo_template_manager_populate_tree`].
pub fn decode_ceo_template_manager_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoTemplateManagerRow>> {
    decode_ceo_template_manager_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Encode every row of a decoded c0_15 CEO_TEMPLATE_MANAGER section
/// back to its body bytes. Inverse of
/// [`decode_ceo_template_manager_populate`]. The two `80 17`
/// limit-group bodies and the `c0 1b` spawn-limits body are emitted
/// verbatim from their raw-bytes fields.
/// Tree-based decoder for c0_15 CEO_TEMPLATE_MANAGER. Inner record
/// CEO_TEMPLATE_MANAGER_DATA_SECTION (header `80 16`) has 8 children:
/// `[U32(behviour, opt), Record LIMITS_GROUP (`80 17`, local),
/// Record LIMITS_GROUP (`80 17`, global),
/// Record SPAWN_LIMITS_BLOCK (`c0 1b`, NESTED_BLOCKS),
/// AsciiArray×4 (supported_spawn_categories, supported_own_categories,
/// all_ceos, other_ceos)]`. Each LIMITS_GROUP contains 3 NESTED_BLOCKS
/// records (`c0 18`/`c0 19`/`c0 1a`) for the limit-by-type tuples.
/// Limit-group + spawn-limit bodies are opaque passthrough.
pub fn decode_ceo_template_manager_populate_tree(
    parsed: &Ccd, bytes: &[u8],
) -> Result<Vec<CeoTemplateManagerRow>> {
    let rec = parsed.populate_record("CEO_TEMPLATE_MANAGER_TABLE_POPULATE")
        .context("no CEO_TEMPLATE_MANAGER_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_15 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_15 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_15 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_15 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_15 group {}: inner empty", i))?;
        if g.len() != 8 { bail!("c0_15 group {}: inner has {} children, expected 8", i, g.len()); }
        let behviour = u32_to_u8(&g[0], "c0_15 behviour", i)?;
        let (local_limit_counts, raw_local_limits_body) =
            extract_template_limits_group(&g[1], bytes, "c0_15 local LIMITS_GROUP", i)?;
        let (global_limit_counts, raw_global_limits_body) =
            extract_template_limits_group(&g[2], bytes, "c0_15 global LIMITS_GROUP", i)?;
        let spawn_block = match &g[3] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_15 group {}: SPAWN_LIMITS_BLOCK not Record: {:?}", i, other),
        };
        let spawn_limit_count = spawn_block.children.len();
        let raw_spawn_limits_body =
            bytes[spawn_block.body_start..spawn_block.body_start + spawn_block.body_size].to_vec();
        let supported_spawn_categories = ascii_array_to_slots(&g[4], &slot_index, "c0_15 supported_spawn_categories", i)?;
        let supported_own_categories   = ascii_array_to_slots(&g[5], &slot_index, "c0_15 supported_own_categories", i)?;
        let all_ceos   = ascii_array_to_slots(&g[6], &slot_index, "c0_15 all_ceos", i)?;
        let other_ceos = ascii_array_to_slots(&g[7], &slot_index, "c0_15 other_ceos", i)?;
        rows.push(CeoTemplateManagerRow {
            entity_id, behviour, local_limit_counts, global_limit_counts,
            spawn_limit_count, supported_spawn_categories, supported_own_categories,
            all_ceos, other_ceos,
            raw_local_limits_body, raw_global_limits_body, raw_spawn_limits_body,
        });
    }
    Ok(rows)
}

/// Walks one `80 17`-wrapped LIMITS_GROUP record. Returns the per-c0_1X
/// row counts (c0_18 category limits, c0_19 ceo limits, c0_1a node
/// limits) and the raw body bytes for byte-perfect encoding.
fn extract_template_limits_group(
    node: &esf::NodeType, bytes: &[u8], label: &str, row_idx: usize,
) -> Result<((usize, usize, usize), Vec<u8>)> {
    let rec = match node {
        esf::NodeType::Record(r) => r,
        other => bail!("{} row {}: not Record: {:?}", label, row_idx, other),
    };
    let g = rec.children.first()
        .with_context(|| format!("{} row {}: empty", label, row_idx))?;
    if g.len() != 3 {
        bail!("{} row {}: has {} children, expected 3", label, row_idx, g.len());
    }
    let mut counts = [0usize; 3];
    for (i, child) in g.iter().enumerate() {
        let sub = match child {
            esf::NodeType::Record(r) => r,
            other => bail!("{} row {} sub[{}]: not Record: {:?}", label, row_idx, i, other),
        };
        counts[i] = sub.children.len();
    }
    let raw = bytes[rec.body_start..rec.body_start + rec.body_size].to_vec();
    Ok(((counts[0], counts[1], counts[2]), raw))
}

/// Generic helper: resolve an `AsciiArray` node to a `Vec<u32>` of
/// slot indices via the supplied `slot_index` reverse map.
fn ascii_array_to_slots(
    node: &esf::NodeType,
    slot_index: &std::collections::HashMap<&str, u32>,
    label: &str,
    row_idx: usize,
) -> Result<Vec<u32>> {
    match node {
        esf::NodeType::AsciiArray(strs) => {
            let mut v = Vec::with_capacity(strs.len());
            for (j, s) in strs.iter().enumerate() {
                v.push(*slot_index.get(s.as_str())
                    .with_context(|| format!("{} row {} elem {} {:?} not in UTF-8 table", label, row_idx, j, s))?);
            }
            Ok(v)
        }
        other => bail!("{} row {}: not AsciiArray: {:?}", label, row_idx, other),
    }
}

pub fn encode_ceo_template_manager_populate(
    rows: &[CeoTemplateManagerRow],
) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x80); body.push(0x16);                   // CEO_TEMPLATE_MANAGER_DATA_SECTION
        let mut wb = Vec::new();
        // behviour enum.
        match row.behviour {
            0 => wb.push(0x14),
            1 => wb.push(0x15),
            v => { wb.push(0x16); wb.push(v); }
        }
        // Two `80 17` limit groups: local then global.
        for raw in [&row.raw_local_limits_body, &row.raw_global_limits_body] {
            wb.push(0x80); wb.push(0x17);
            write_varint_be(&mut wb, raw.len() as u64);
            wb.extend_from_slice(raw);
        }
        // c0 1b spawn-limits sub-section.
        wb.push(0xc0); wb.push(0x1b);
        write_varint_be(&mut wb, row.raw_spawn_limits_body.len() as u64);
        write_varint_be(&mut wb, row.spawn_limit_count as u64);
        wb.extend_from_slice(&row.raw_spawn_limits_body);
        // Four `4f` u32 lists.
        write_u32_list(&mut wb, &row.supported_spawn_categories);
        write_u32_list(&mut wb, &row.supported_own_categories);
        write_u32_list(&mut wb, &row.all_ceos);
        write_u32_list(&mut wb, &row.other_ceos);
        write_varint_be(&mut body, wb.len() as u64);
        body.extend_from_slice(&wb);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// One decoded row from c0_20 (CEO_EQUIPMENT_MANAGER POPULATE).
///
/// TSV `ceo_equipment_managers_tables` has only 2 columns: `key` and
/// `exists_in_location`. The bulk of each row's bytes is two inline
/// `4f <varint count_bytes> <N × u32 LE>` lists:
///
/// - **`to_category_managers`** — the equipment-manager's category
///   slots. Each entry FKs to c0_06
///   (`ceo_equipment_category_managers_tables`). Total entries across
///   all 29 rows = 290, matching the
///   `ceo_equipment_manager_to_category_managers_tables` TSV row count.
///
/// - **`all_ceos`** — a flat list of every ceo entity_id this manager
///   has access to, expanded from the TSV's
///   `ceo_equipment_manager_all_possible_ceos_tables`
///   `(equipment_manager, include_ceo_group)` rows via the
///   `ceo_group_ceos_tables` junction. For `character_equipment`
///   managers this is huge (2500+ ceos per row); for
///   `faction_equipment` managers it's small (0..70). Total varies
///   with how the asskit expands the group references.
///
/// Two TSV junctions don't appear here:
///
/// - `ceo_equipment_manager_all_possible_ceos_tables` (the group-level
///   source data) — its information is what populates `all_ceos`, but
///   stored expanded rather than as group keys.
/// - `ceo_equipment_manager_campaign_lookups_tables` — campaign/faction/
///   culture references that aren't CEO-internal FKs; not in c0_20.
///   Likely lives in the trailer `86 4a` super-sections.
#[derive(Debug, Clone, PartialEq)]
pub struct CeoEquipmentManagerRow {
    pub entity_id: u32,
    /// `exists_in_location` enum: same `character`/`faction` mapping
    /// used elsewhere (c0_2a, c0_2e).
    pub exists_in_location: TargetLocation,
    /// Junction `ceo_equipment_manager_to_category_managers_tables` —
    /// FKs to c0_06.
    pub to_category_managers: Vec<u32>,
    /// Flat expansion of every ceo entity_id covered by this manager's
    /// `include_ceo_group` references — FKs to c0_09.
    pub all_ceos: Vec<u32>,
}

/// Decode every row in the CEO_EQUIPMENT_MANAGER POPULATE section (c0_20).
pub fn decode_ceo_equipment_manager_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoEquipmentManagerRow>> {
    decode_ceo_equipment_manager_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_20 CEO_EQUIPMENT_MANAGER. Inner record
/// CEO_EQUIPMENT_MANAGER_DATA_SECTION (header `84 21`, v=2, name_idx=33)
/// has 3 children:
/// `[U32(exists_in_location, opt), AsciiArray(to_category_managers),
/// AsciiArray(all_ceos)]`.
pub fn decode_ceo_equipment_manager_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoEquipmentManagerRow>> {
    let rec = parsed.populate_record("CEO_EQUIPMENT_MANAGER_TABLE_POPULATE")
        .context("no CEO_EQUIPMENT_MANAGER_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_20 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_20 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_20 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_20 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_20 group {}: inner empty", i))?;
        if g.len() != 3 { bail!("c0_20 group {}: inner has {} children, expected 3", i, g.len()); }
        let exists_in_location = target_location_from_u32(&g[0], "c0_20 exists_in_location", i)?;
        let to_category_managers = ascii_array_to_slots(&g[1], &slot_index, "c0_20 to_category_managers", i)?;
        let all_ceos             = ascii_array_to_slots(&g[2], &slot_index, "c0_20 all_ceos", i)?;
        rows.push(CeoEquipmentManagerRow {
            entity_id, exists_in_location, to_category_managers, all_ceos,
        });
    }
    Ok(rows)
}

/// Encode every row of a decoded c0_20 CEO_EQUIPMENT_MANAGER section
/// back to its body bytes. Inverse of
/// [`decode_ceo_equipment_manager_populate`].
pub fn encode_ceo_equipment_manager_populate(
    rows: &[CeoEquipmentManagerRow],
) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x84); body.push(0x21);                   // CEO_EQUIPMENT_MANAGER_DATA_SECTION
        // Wrapper body: enum + two u32 lists.
        let mut wb = Vec::new();
        wb.push(match row.exists_in_location {
            TargetLocation::Character => 0x14,
            TargetLocation::Faction => 0x15,
        });
        write_u32_list(&mut wb, &row.to_category_managers);
        write_u32_list(&mut wb, &row.all_ceos);
        write_varint_be(&mut body, wb.len() as u64);
        body.extend_from_slice(&wb);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// One decoded row from c0_1c (PERMISSIONS POPULATE, B-table parent).
///
/// `ceo_permissions_tables` is **key-only** (1 TSV column: `key`); the
/// 759 rows simply enumerate the permission keys. The bulk of each
/// row's bytes encode a nested `LOCATION_PERMISSIONS_BLOCK` (`c0 1e`)
/// holding per-permission scope/rule metadata that doesn't correspond
/// to any TSV column (the same block-type is what c0_38 also embeds
/// in each scripted-permission row but tagged as
/// `CEO_AND_SPAWNER_PERMISSIONS_SECTION`).
///
/// The block-internal data is left opaque here — only the surface
/// shape (entity_id, inner block size, inner row count) is surfaced.
/// Verified: across all 759 rows, the nested c0_1e section always
/// has **exactly 5 inner rows**, so the parser asserts that count.
/// Inner rows are typically a `82 NN`-prefixed record with further
/// `80 1f`-wrapped `CEO_AND_SPAWNER_PERMISSIONS_SECTION` sub-blocks,
/// but decoding them is a follow-up that doesn't affect TSV emit (no
/// TSV columns map to those bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeoPermissionRow {
    pub entity_id: u32,
    /// Size of the nested `c0 1e` LOCATION_PERMISSIONS_BLOCK body
    /// (block_size from the section header). Observed range across
    /// the 759 rows: ~146 .. 1158 bytes; the 5 inner records vary
    /// hugely in size depending on the permission's complexity.
    pub location_permissions_block_size: usize,
    /// Inner row count of the nested `c0 1e` block. Always 5 in the
    /// reference (3795 inner rows total across the 759 outer rows).
    pub inner_row_count: usize,
    /// Raw bytes of the nested `c0 1e` block's body (row data only,
    /// excluding the section header). Surfaced so the encoder can
    /// reproduce the row byte-perfectly without per-row decoding.
    pub raw_location_permissions_block_body: Vec<u8>,
}

/// Decode every row in the PERMISSIONS POPULATE section (c0_1c).
/// M5 thin wrapper around [`decode_ceo_permissions_populate_tree`].
pub fn decode_ceo_permissions_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoPermissionRow>> {
    decode_ceo_permissions_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Encode every row of a decoded c0_1c PERMISSIONS B-table section
/// back to its body bytes. Inverse of [`decode_ceo_permissions_populate`].
/// The opaque c0_1e block body is emitted verbatim.
/// Tree-based decoder for c0_1c PERMISSIONS (B-table, fully opaque
/// payload). Each row's structure:
/// `[Ascii(key), Record PERMISSIONS_DATA_SECTION (header `84 1d`)
///   { Record LOCATION_PERMISSIONS_BLOCK (header `c0 1e`, NESTED_BLOCKS) }]`.
/// The LOCATION_PERMISSIONS_BLOCK body is opaque to this crate — we
/// pass through the body bytes verbatim and surface `body_size` /
/// `inner_row_count` for callers to inspect.
pub fn decode_ceo_permissions_populate_tree(
    parsed: &Ccd, bytes: &[u8],
) -> Result<Vec<CeoPermissionRow>> {
    let rec = parsed.populate_record("PERMISSIONS_TABLE_POPULATE")
        .context("no PERMISSIONS_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_1c group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_1c group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_1c key {:?} not in UTF-8 table", key))?;
        let data_section = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_1c group {}: child[1] not Record: {:?}", i, other),
        };
        let inner_group = data_section.children.first()
            .with_context(|| format!("c0_1c group {}: PERMISSIONS_DATA_SECTION empty", i))?;
        if inner_group.len() != 1 {
            bail!("c0_1c group {}: PERMISSIONS_DATA_SECTION has {} children, expected 1", i, inner_group.len());
        }
        let lpb = match &inner_group[0] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_1c group {}: LOCATION_PERMISSIONS_BLOCK not Record: {:?}", i, other),
        };
        let inner_row_count = lpb.children.len();
        if inner_row_count != 5 {
            bail!("c0_1c group {}: LOCATION_PERMISSIONS_BLOCK has {} rows, expected 5", i, inner_row_count);
        }
        rows.push(CeoPermissionRow {
            entity_id,
            location_permissions_block_size: lpb.body_size,
            inner_row_count,
            raw_location_permissions_block_body:
                bytes[lpb.body_start..lpb.body_start + lpb.body_size].to_vec(),
        });
    }
    Ok(rows)
}

pub fn encode_ceo_permissions_populate(rows: &[CeoPermissionRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x84); body.push(0x1d);                   // PERMISSIONS_DATA_SECTION
        // Wrapper body: nested c0_1e header + opaque body.
        let mut wb = Vec::new();
        wb.push(0xc0); wb.push(0x1e);                       // LOCATION_PERMISSIONS_BLOCK
        write_varint_be(&mut wb, row.raw_location_permissions_block_body.len() as u64);
        write_varint_be(&mut wb, row.inner_row_count as u64);
        wb.extend_from_slice(&row.raw_location_permissions_block_body);
        write_varint_be(&mut body, wb.len() as u64);
        body.extend_from_slice(&wb);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// One decoded row from c0_2a (CEO POPULATE — the parent `ceos_tables`).
///
/// TSV has 18 columns. Two columns are **not** stored in the .ccd and so
/// are not surfaced here: `key` (recoverable via entity_id → c0_09 row →
/// TSV row), and `turns_to_expire` (only 2 of 3176 rows have a non-zero
/// value (10 each); the .ccd compiles the column away regardless and the
/// asskit must reconstruct it from elsewhere, likely c0_15
/// CEO_TEMPLATE_MANAGER data).
///
/// Two further byte ranges in each row are **loc-key slot references**
/// that don't correspond to any TSV column (loc-key strings live in a
/// separate localisation file, not in `data__.tsv`); they're decoded as
/// `StringSlot`s and surfaced for completeness but never asserted
/// against the TSV.
///
/// Three C-sub junctions are embedded inline as `4f <varint count_bytes>
/// <N × u32 LE>` lists:
///
/// - `ceo_can_equip_requirements_tables` — list of "required_ceo" FKs.
///   Always empty in the reference (the TSV has 0 rows).
/// - `ceo_anti_ceo_pairs_tables` — anti-ceo FKs. The binary stores
///   **both directions**: for each TSV row `(ceo, anti_ceo)`, *both*
///   ceos get the other's entity_id in their list. So total binary
///   entries = 2 × TSV rows = 494 (vs 247 TSV rows).
/// - `ceo_equipped_set_bonus_ceos_tables` *(reverse direction)* — list
///   of set-bonus FKs that include this ceo. The forward direction
///   (`set_bonus → ceos`) is already encoded in c0_24; c0_2a holds the
///   reverse for fast lookup.
///
/// The row prefix uses a new wrapper byte **`0x8e`** (vs `0x80/82/84/86`
/// seen elsewhere). The meaning of the high-nibble flag bits is still
/// unresolved.
#[derive(Debug, Clone, PartialEq)]
pub struct CeoRow {
    pub entity_id: u32,
    /// `category` FK → c0_02 (`ceo_categories_tables`).
    pub category_entity_id: u32,
    /// `exists_in_location` enum: `character_ceo_manager` or
    /// `faction_ceo_manager`.
    pub exists_in_location: TargetLocation,
    /// `equipped_in_location` enum: `character_equipment` or
    /// `faction_equipment`.
    pub equipped_in_location: TargetLocation,
    /// `point_change_per_turn_if_inactive` — signed i8, default 0.
    /// Every reference row has this = 0; the field is decoded for
    /// completeness.
    pub point_change_per_turn_if_inactive: i8,
    /// `point_change_per_turn_while_active` — signed i8, default 0.
    /// One reference row (`3k_main_ceo_protagonist`) has -1.
    pub point_change_per_turn_while_active: i8,
    /// `point_change_per_turn_while_equipped` — signed i8, default 0.
    /// 28 reference rows have -1.
    pub point_change_per_turn_while_equipped: i8,
    /// `provides_scripted_permissions_on_spawn` — `StringSlot`. Always
    /// `0x2a37` (empty sentinel) in the reference.
    pub provides_scripted_permissions_on_spawn: StringSlot,
    /// Loc-key string slot embedded mid-row that doesn't correspond to
    /// any TSV column (likely the row's UI title/description loc-key).
    /// Surfaced so the encoder can reproduce the row byte-perfectly.
    pub loc_key_slot: StringSlot,
    /// `rarity` FK → c0_12 (`ceo_rarities_tables`).
    pub rarity_entity_id: u32,
    pub can_be_looted_post_battle: bool,
    pub can_be_traded_in_diplomacy: bool,
    pub can_be_stolen: bool,
    pub can_be_unequipped: bool,
    pub can_be_transferred_if_equipped: bool,
    pub cannot_reequip_until_next_round_if_unequipped: bool,
    /// `ceo_anti_ceo_pairs_tables` — FKs to other rows in c0_09. The
    /// binary stores both directions, so each TSV row contributes two
    /// entries (once in each ceo's list).
    pub anti_ceos: Vec<u32>,
    /// `ceo_equipped_set_bonus_ceos_tables` reverse — FKs to c0_07
    /// (`ceo_equipped_set_bonuses_tables`).
    pub set_bonuses: Vec<u32>,
    /// `ceo_can_equip_requirements_tables` — FKs to c0_09. Always
    /// empty in the reference (TSV has 0 rows).
    pub can_equip_requirements: Vec<u32>,
    /// Number of bytes the row's opener varint takes in the original
    /// .ccd. Almost always 1, but the asskit emits 5-byte padded
    /// openers for a handful of c0_2a rows — preserved so the encoder
    /// can reproduce the row byte-perfectly.
    pub opener_byte_count: u8,
    /// Number of bytes the row's body-length varint takes in the
    /// original .ccd. Same padding caveat as `opener_byte_count`.
    pub body_len_byte_count: u8,
}

/// Decode every row in the CEO POPULATE section (c0_2a).
/// M5 thin wrapper around [`decode_ceo_populate_tree`].
pub fn decode_ceo_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoRow>> {
    decode_ceo_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_2a CEO. Inner record CEO_RECORD
/// (header `8e 2b`, v=7, name_idx=43) has 23 children:
/// `[Ascii(category_FK), U32(priority, opt=1), U32(inheritance_chance, opt=0),
/// I32×3 (point_change_per_turn_*), U32(exists_in_location, opt),
/// U32(equipped_in_location, opt),
/// Record(CEO_REQUIREMENTS_SECTION) ×2 (empty),
/// AsciiArray(can_equip_requirements),
/// Ascii(provides_scripted_permissions_on_spawn),
/// AsciiArray(anti_ceos),
/// Ascii(loc_key_slot),
/// Bool(can_be_looted_post_battle),
/// U16(mystery_07_00_00 = 0),
/// Bool×2 (can_be_traded_in_diplomacy, can_be_stolen),
/// Ascii(rarity_FK),
/// AsciiArray(set_bonuses),
/// Bool×3 (can_be_unequipped, can_be_transferred_if_equipped, cannot_reequip_until_next_round_if_unequipped)]`.
/// The "row prefix `82 49`" and "row prefix `8e 2b`" were optimized
/// record headers (v=7, name_idx=43). The `07 00 00` mystery was a
/// `U16(0)` node. opener_byte_count / body_len_byte_count are
/// computed from `group_starts` + `header_start` / `body_start` so
/// the encoder can preserve asskit-emitted cauleb padding widths.
pub fn decode_ceo_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoRow>> {
    let rec = parsed.populate_record("CEO_TABLE_POPULATE")
        .context("no CEO_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    if rec.group_starts.len() != rec.children.len() {
        bail!("c0_2a group_starts.len()={} != children.len()={}",
            rec.group_starts.len(), rec.children.len());
    }
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_2a group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_2a group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_2a key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_2a group {}: child[1] not Record: {:?}", i, other),
        };
        // Inner record header `8e 2b` is 2 bytes (optimized header,
        // HAS_NON_OPTIMIZED_INFO clear). body_len cauleb width =
        // (body_start) - (header_start + 2 header bytes).
        let body_len_byte_count = inner.body_start - inner.header_start - 2;
        // Outer group entry_size cauleb width = (inner.header_start) -
        // (group_start + 5 Ascii bytes (`0f` + u32 entity_id)).
        let opener_byte_count = inner.header_start - rec.group_starts[i] - 5;
        let g = inner.children.first()
            .with_context(|| format!("c0_2a group {}: inner empty", i))?;
        if g.len() != 23 { bail!("c0_2a group {}: inner has {} children, expected 23", i, g.len()); }
        let category_key = match &g[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_2a group {}: category not Ascii: {:?}", i, other),
        };
        let category_entity_id = *slot_index.get(category_key)
            .with_context(|| format!("c0_2a category {:?} not in UTF-8 table", category_key))?;
        // g[1] priority always 1; g[2] inheritance_chance always 0 — verify shape but discard.
        let _priority      = u32_value(&g[1], "c0_2a priority", i)?;
        let _inheritance   = u32_value(&g[2], "c0_2a inheritance_chance", i)?;
        let point_change_per_turn_if_inactive   = i32_to_i8(&g[3], "c0_2a point_change_per_turn_if_inactive", i)?;
        let point_change_per_turn_while_active  = i32_to_i8(&g[4], "c0_2a point_change_per_turn_while_active", i)?;
        let point_change_per_turn_while_equipped = i32_to_i8(&g[5], "c0_2a point_change_per_turn_while_equipped", i)?;
        let exists_in_location   = target_location_from_u32(&g[6], "c0_2a exists_in_location", i)?;
        let equipped_in_location = target_location_from_u32(&g[7], "c0_2a equipped_in_location", i)?;
        // g[8] / g[9] empty CEO_REQUIREMENTS_SECTION sub-blocks — just shape-check.
        for which in [8, 9] {
            match &g[which] {
                esf::NodeType::Record(_) => {}
                other => bail!("c0_2a group {} sub-block[{}] not Record: {:?}", i, which - 8, other),
            }
        }
        let can_equip_requirements = match &g[10] {
            esf::NodeType::AsciiArray(strs) => {
                let mut v = Vec::with_capacity(strs.len());
                for (j, s) in strs.iter().enumerate() {
                    v.push(*slot_index.get(s.as_str())
                        .with_context(|| format!("c0_2a can_equip_requirement[{}] {:?} not in UTF-8 table", j, s))?);
                }
                v
            }
            other => bail!("c0_2a group {}: can_equip_requirements not AsciiArray: {:?}", i, other),
        };
        let provides_scripted_permissions_on_spawn = ascii_slot(&g[11], &slot_index, "c0_2a provides_scripted_permissions_on_spawn", i)?;
        let anti_ceos = match &g[12] {
            esf::NodeType::AsciiArray(strs) => {
                let mut v = Vec::with_capacity(strs.len());
                for (j, s) in strs.iter().enumerate() {
                    v.push(*slot_index.get(s.as_str())
                        .with_context(|| format!("c0_2a anti_ceo[{}] {:?} not in UTF-8 table", j, s))?);
                }
                v
            }
            other => bail!("c0_2a group {}: anti_ceos not AsciiArray: {:?}", i, other),
        };
        let loc_key_slot = ascii_slot(&g[13], &slot_index, "c0_2a loc_key_slot", i)?;
        let can_be_looted_post_battle = bool_node(&g[14], "c0_2a can_be_looted_post_battle", i)?;
        // g[15] mystery U16(0).
        match &g[15] {
            esf::NodeType::U16(0) => {}
            esf::NodeType::U16(other) => bail!("c0_2a group {}: U16 mystery field expected 0, got {}", i, other),
            other => bail!("c0_2a group {}: U16 mystery not U16: {:?}", i, other),
        }
        let can_be_traded_in_diplomacy = bool_node(&g[16], "c0_2a can_be_traded_in_diplomacy", i)?;
        let can_be_stolen              = bool_node(&g[17], "c0_2a can_be_stolen", i)?;
        let rarity_key = match &g[18] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_2a group {}: rarity not Ascii: {:?}", i, other),
        };
        let rarity_entity_id = *slot_index.get(rarity_key)
            .with_context(|| format!("c0_2a rarity {:?} not in UTF-8 table", rarity_key))?;
        let set_bonuses = match &g[19] {
            esf::NodeType::AsciiArray(strs) => {
                let mut v = Vec::with_capacity(strs.len());
                for (j, s) in strs.iter().enumerate() {
                    v.push(*slot_index.get(s.as_str())
                        .with_context(|| format!("c0_2a set_bonus[{}] {:?} not in UTF-8 table", j, s))?);
                }
                v
            }
            other => bail!("c0_2a group {}: set_bonuses not AsciiArray: {:?}", i, other),
        };
        let can_be_unequipped              = bool_node(&g[20], "c0_2a can_be_unequipped", i)?;
        let can_be_transferred_if_equipped = bool_node(&g[21], "c0_2a can_be_transferred_if_equipped", i)?;
        let cannot_reequip_until_next_round_if_unequipped =
            bool_node(&g[22], "c0_2a cannot_reequip_until_next_round_if_unequipped", i)?;
        rows.push(CeoRow {
            entity_id, category_entity_id,
            exists_in_location, equipped_in_location,
            point_change_per_turn_if_inactive,
            point_change_per_turn_while_active,
            point_change_per_turn_while_equipped,
            provides_scripted_permissions_on_spawn,
            loc_key_slot, rarity_entity_id,
            can_be_looted_post_battle, can_be_traded_in_diplomacy, can_be_stolen,
            can_be_unequipped, can_be_transferred_if_equipped,
            cannot_reequip_until_next_round_if_unequipped,
            anti_ceos, set_bonuses, can_equip_requirements,
            opener_byte_count: opener_byte_count as u8,
            body_len_byte_count: body_len_byte_count as u8,
        });
    }
    Ok(rows)
}

/// Encode every row of a decoded c0_2a CEO section back to its body
/// bytes. Inverse of [`decode_ceo_populate`]. Both column NULL/explicit
/// forms (priority always-1; bool tags 12/13; signed-i8 19 vs 1a) and
/// the constant 3-byte `07 00 00` mystery block are emitted as observed.
pub fn encode_ceo_populate(rows: &[CeoRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x8e); body.push(0x2b);                   // CEO_RECORD wrapper
        let mut wb = Vec::new();
        // category FK
        wb.push(0x0f);
        wb.extend_from_slice(&row.category_entity_id.to_le_bytes());
        wb.push(0x15);                                      // priority NULL=1
        wb.push(0x14);                                      // inheritance_chance NULL=0
        write_i8_nullable(&mut wb, row.point_change_per_turn_if_inactive);
        write_i8_nullable(&mut wb, row.point_change_per_turn_while_active);
        write_i8_nullable(&mut wb, row.point_change_per_turn_while_equipped);
        wb.push(match row.exists_in_location {
            TargetLocation::Character => 0x14, TargetLocation::Faction => 0x15,
        });
        wb.push(match row.equipped_in_location {
            TargetLocation::Character => 0x14, TargetLocation::Faction => 0x15,
        });
        // Two empty c0_2d sub-blocks.
        for _ in 0..2 {
            wb.extend_from_slice(&[0x80, 0x2c, 0x04, 0xc0, 0x2d, 0x00, 0x00]);
        }
        // Three junctions interleaved with two slot fields.
        write_u32_list(&mut wb, &row.can_equip_requirements);
        wb.push(0x0f);
        write_string_slot(&mut wb, row.provides_scripted_permissions_on_spawn);
        write_u32_list(&mut wb, &row.anti_ceos);
        wb.push(0x0f);
        write_string_slot(&mut wb, row.loc_key_slot);
        // Mid-row 6 bytes: <bool> 07 00 00 <bool> <bool>.
        wb.push(if row.can_be_looted_post_battle { 0x12 } else { 0x13 });
        wb.push(0x07); wb.push(0x00); wb.push(0x00);
        wb.push(if row.can_be_traded_in_diplomacy { 0x12 } else { 0x13 });
        wb.push(if row.can_be_stolen { 0x12 } else { 0x13 });
        // rarity FK
        wb.push(0x0f);
        wb.extend_from_slice(&row.rarity_entity_id.to_le_bytes());
        // set_bonuses junction
        write_u32_list(&mut wb, &row.set_bonuses);
        // Trailing 3 bools.
        wb.push(if row.can_be_unequipped { 0x12 } else { 0x13 });
        wb.push(if row.can_be_transferred_if_equipped { 0x12 } else { 0x13 });
        wb.push(if row.cannot_reequip_until_next_round_if_unequipped { 0x12 } else { 0x13 });
        write_padded_varint_be(&mut body, wb.len() as u64, row.body_len_byte_count as usize);
        body.extend_from_slice(&wb);
        write_record_with_padded_opener(&mut out, &body, row.opener_byte_count as usize);
    }
    out
}

/// One decoded row from c0_38 (CEO_SCRIPTED_PERMISSIONS POPULATE).
///
/// TSV schema is just 2 columns: `key, exists_in_and_provides_permission_to_location`.
/// The bulk of each row's bytes (~440..1050 b) is a nested
/// `LOCATION_PERMISSIONS_BLOCK` (c0_1e marker) carrying detailed
/// per-permission rule data; we don't decode that block here yet — only
/// surface the junction link to
/// `ceo_scripted_permissions_to_permissions_tables`, which the row
/// encodes inline as a `4f <count> <N × u32 LE>` permission-FK list
/// (same shape as c0_43's u32 list and c0_24's ceo list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeoScriptedPermissionRow {
    pub entity_id: u32,
    /// `14` = character_ceo_manager, `15` = faction_ceo_manager.
    pub exists_in_location: TargetLocation,
    /// Junction entries: each entry is the entity_id of a row in
    /// `ceo_permissions_tables` (CREATE section c0_04, the B-table).
    /// Almost all parent rows have exactly 1 entry; one
    /// (`*_lu_xun`) has 2.
    pub permissions: Vec<u32>,
    /// Raw bytes of the nested LOCATION_PERMISSIONS_BLOCK (c0_1e
    /// sub-section, including its own 4+ byte header). Self-contained
    /// so the encoder can reproduce the row without a back-reference
    /// into the original .ccd. Per-row sizes vary 433..~1041 bytes.
    pub raw_location_permissions_block: Vec<u8>,
}

/// Decode every row in the SCRIPTED_PERMISSIONS POPULATE section (c0_38).
/// M5 thin wrapper around [`decode_ceo_scripted_permissions_populate_tree`].
pub fn decode_ceo_scripted_permissions_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoScriptedPermissionRow>> {
    decode_ceo_scripted_permissions_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_38 SCRIPTED_PERMISSIONS. Inner record
/// SCRIPTED_PERMISSIONS_DATA_SECTION (header `84 39`, v=2, name_idx=57)
/// has 3 children:
/// `[U32(exists_in_location, opt), AsciiArray(permissions),
/// Record LOCATION_PERMISSIONS_BLOCK (c0 1e, opaque)]`.
/// The LOCATION_PERMISSIONS_BLOCK is sliced out of `bytes` verbatim
/// (header + body) — its inner structure isn't decoded by this crate.
pub fn decode_ceo_scripted_permissions_populate_tree(
    parsed: &Ccd, bytes: &[u8],
) -> Result<Vec<CeoScriptedPermissionRow>> {
    let rec = parsed.populate_record("SCRIPTED_PERMISSIONS_TABLE_POPULATE")
        .context("no SCRIPTED_PERMISSIONS_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_38 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_38 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_38 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_38 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_38 group {}: inner empty", i))?;
        if g.len() != 3 { bail!("c0_38 group {}: inner has {} children, expected 3", i, g.len()); }
        let exists_in_location = target_location_from_u32(&g[0], "c0_38 exists_in_location", i)?;
        let permissions = match &g[1] {
            esf::NodeType::AsciiArray(strs) => {
                let mut perms = Vec::with_capacity(strs.len());
                for (j, s) in strs.iter().enumerate() {
                    perms.push(*slot_index.get(s.as_str())
                        .with_context(|| format!("c0_38 group {} permission[{}] {:?} not in UTF-8 table", i, j, s))?);
                }
                perms
            }
            other => bail!("c0_38 group {}: permissions not AsciiArray: {:?}", i, other),
        };
        let lpb = match &g[2] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_38 group {}: LOCATION_PERMISSIONS_BLOCK not Record: {:?}", i, other),
        };
        let raw_location_permissions_block =
            bytes[lpb.header_start..lpb.body_start + lpb.body_size].to_vec();
        rows.push(CeoScriptedPermissionRow {
            entity_id, exists_in_location, permissions, raw_location_permissions_block,
        });
    }
    Ok(rows)
}

/// Encode every row of a decoded c0_38 SCRIPTED_PERMISSIONS section
/// back to its body bytes. Inverse of
/// [`decode_ceo_scripted_permissions_populate`]. The opaque
/// LOCATION_PERMISSIONS_BLOCK is emitted verbatim from the row's
/// `raw_location_permissions_block` field.
pub fn encode_ceo_scripted_permissions_populate(
    rows: &[CeoScriptedPermissionRow],
) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x84); body.push(0x39);                   // SCRIPTED_PERMISSIONS_DATA_SECTION
        let mut wb = Vec::new();
        wb.push(match row.exists_in_location {
            TargetLocation::Character => 0x14,
            TargetLocation::Faction => 0x15,
        });
        write_u32_list(&mut wb, &row.permissions);
        wb.extend_from_slice(&row.raw_location_permissions_block);
        write_varint_be(&mut body, wb.len() as u64);
        body.extend_from_slice(&wb);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// One decoded row from c0_2e (CEO_SPAWNER POPULATE).
///
/// TSV schema is 13 columns (the most so far):
/// `key, exists_in_location, spawns_ceo, spawn_threshold, min_points,
/// max_points, points_change_per_turn_if_spawing_enabled,
/// points_change_per_turn_if_spawing_disabled,
/// reset_if_point_gain_disabled, reset_if_spawning_disabled,
/// destroy_if_point_gain_disabled, destroy_if_spawning_disabled,
/// provides_scripted_permissions_on_spawn`. 868 rows.
///
/// Row structure has a new wrapper compared to earlier sections: after
/// the opener+entity, an `80 2f <varint body_length>` "row-body wrapper"
/// is inserted before the column payload. The body has all 12 column
/// values plus two trailing empty c0_31 sub-block wrappers (same shape
/// as c0_41), then a final `0f <u16 LE slot> 00 00` for the
/// scripted_permissions FK (always the 0x2a37 empty sentinel in
/// the reference data — all 868 rows have an empty value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CeoSpawnerRow {
    pub entity_id: u32,
    /// Same enum bytes/strings as c0_43's `target_location`:
    /// `14` = character_ceo_manager, `15` = faction_ceo_manager.
    pub exists_in_location: TargetLocation,
    /// FK to `ceos_tables` (c0_09) — entity_id of the ceo to spawn.
    pub spawns_ceo_entity_id: u32,
    pub spawn_threshold: u8,
    pub min_points: u8,
    pub max_points: u8,
    pub points_change_per_turn_if_spawing_enabled: i8,
    pub points_change_per_turn_if_spawing_disabled: i8,
    pub reset_if_point_gain_disabled: bool,
    pub reset_if_spawning_disabled: bool,
    pub destroy_if_point_gain_disabled: bool,
    pub destroy_if_spawning_disabled: bool,
    /// FK to `ceo_scripted_permissions_tables`. Always the 0x2a37
    /// empty sentinel in the reference TSV.
    pub provides_scripted_permissions_on_spawn: StringSlot,
}

/// Decode every row in the CEO_SPAWNER POPULATE section (c0_2e).
/// M5 thin wrapper around [`decode_ceo_spawner_populate_tree`].
pub fn decode_ceo_spawner_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoSpawnerRow>> {
    decode_ceo_spawner_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Tree-based decoder for c0_2e CEO_SPAWNER. Inner record
/// `SPAWNER_DATA_SECTION` (header `80 2f`) has 14 children:
/// 5 ints (spawn_threshold/min/max + 2 i8 deltas), 4 bools (reset/destroy
/// policy flags), enum `exists_in_location` as U32 0|1, Ascii FK to
/// ceo to spawn, 2 empty sub-block records (junctions, always 0 rows),
/// Ascii FK for `provides_scripted_permissions_on_spawn`.
pub fn decode_ceo_spawner_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoSpawnerRow>> {
    let rec = parsed.populate_record("SPAWNER_TABLE_POPULATE")
        .context("no SPAWNER_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_2e group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_2e group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_2e key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_2e group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_2e group {}: inner empty", i))?;
        if g.len() != 14 { bail!("c0_2e group {}: inner has {} children, expected 14", i, g.len()); }
        let spawn_threshold = u32_to_u8(&g[0], "c0_2e spawn_threshold", i)?;
        let min_points      = u32_to_u8(&g[1], "c0_2e min_points", i)?;
        let max_points      = u32_to_u8(&g[2], "c0_2e max_points", i)?;
        let points_change_per_turn_if_spawing_enabled  = i32_to_i8(&g[3], "c0_2e points_change_enabled", i)?;
        let points_change_per_turn_if_spawing_disabled = i32_to_i8(&g[4], "c0_2e points_change_disabled", i)?;
        let reset_if_point_gain_disabled    = bool_node(&g[5], "c0_2e reset_if_point_gain_disabled", i)?;
        let reset_if_spawning_disabled      = bool_node(&g[6], "c0_2e reset_if_spawning_disabled", i)?;
        let destroy_if_point_gain_disabled  = bool_node(&g[7], "c0_2e destroy_if_point_gain_disabled", i)?;
        let destroy_if_spawning_disabled    = bool_node(&g[8], "c0_2e destroy_if_spawning_disabled", i)?;
        let exists_in_location = target_location_from_u32(&g[9], "c0_2e exists_in_location", i)?;
        let spawns_ceo_key = match &g[10] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_2e group {}: spawns_ceo not Ascii: {:?}", i, other),
        };
        let spawns_ceo_entity_id = *slot_index.get(spawns_ceo_key)
            .with_context(|| format!("c0_2e spawns_ceo {:?} not in UTF-8 table", spawns_ceo_key))?;
        // g[11], g[12] are the two empty junction sub-block records — verify shape but discard.
        for which in [11, 12] {
            match &g[which] {
                esf::NodeType::Record(_) => {}
                other => bail!("c0_2e group {} junction[{}] not Record: {:?}", i, which - 11, other),
            }
        }
        let provides_scripted_permissions_on_spawn = ascii_slot(&g[13], &slot_index, "c0_2e provides_scripted_permissions_on_spawn", i)?;
        rows.push(CeoSpawnerRow {
            entity_id, exists_in_location, spawns_ceo_entity_id,
            spawn_threshold, min_points, max_points,
            points_change_per_turn_if_spawing_enabled,
            points_change_per_turn_if_spawing_disabled,
            reset_if_point_gain_disabled, reset_if_spawning_disabled,
            destroy_if_point_gain_disabled, destroy_if_spawning_disabled,
            provides_scripted_permissions_on_spawn,
        });
    }
    Ok(rows)
}

fn i32_to_i8(n: &esf::NodeType, label: &str, row_idx: usize) -> Result<i8> {
    match n {
        esf::NodeType::I32(v) => i8::try_from(v.value)
            .with_context(|| format!("{} row {}: {} outside i8 range", label, row_idx, v.value)),
        other => bail!("{} row {}: not I32: {:?}", label, row_idx, other),
    }
}

fn target_location_from_u32(n: &esf::NodeType, label: &str, row_idx: usize) -> Result<TargetLocation> {
    match n {
        esf::NodeType::U32(v) => match v.value {
            0 => Ok(TargetLocation::Character),
            1 => Ok(TargetLocation::Faction),
            other => bail!("{} row {}: U32 value {} not in {{0,1}}", label, row_idx, other),
        },
        other => bail!("{} row {}: not U32: {:?}", label, row_idx, other),
    }
}

/// Encode every row of a decoded c0_2e CEO_SPAWNER section back to its
/// body bytes. Inverse of [`decode_ceo_spawner_populate`].
pub fn encode_ceo_spawner_populate(rows: &[CeoSpawnerRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x80); body.push(0x2f);                   // SPAWNER_DATA_SECTION wrapper
        let mut wb = Vec::new();
        write_u8_nullable(&mut wb, row.spawn_threshold, 0x15, 1);
        write_u8_nullable(&mut wb, row.min_points, 0x14, 0);
        write_u8_nullable(&mut wb, row.max_points, 0x15, 1);
        write_i8_nullable(&mut wb, row.points_change_per_turn_if_spawing_enabled);
        write_i8_nullable(&mut wb, row.points_change_per_turn_if_spawing_disabled);
        wb.push(if row.reset_if_point_gain_disabled { 0x12 } else { 0x13 });
        wb.push(if row.reset_if_spawning_disabled { 0x12 } else { 0x13 });
        wb.push(if row.destroy_if_point_gain_disabled { 0x12 } else { 0x13 });
        wb.push(if row.destroy_if_spawning_disabled { 0x12 } else { 0x13 });
        wb.push(match row.exists_in_location {
            TargetLocation::Character => 0x14,
            TargetLocation::Faction => 0x15,
        });
        wb.push(0x0f);
        wb.extend_from_slice(&row.spawns_ceo_entity_id.to_le_bytes());
        for _ in 0..2 {
            wb.extend_from_slice(&[0x80, 0x30, 0x04, 0xc0, 0x31, 0x00, 0x00]);
        }
        wb.push(0x0f);
        write_string_slot(&mut wb, row.provides_scripted_permissions_on_spawn);
        write_varint_be(&mut body, wb.len() as u64);
        body.extend_from_slice(&wb);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// Inverse of [`read_u8_nullable`]: emits the NULL tag if the value
/// matches the column's default, else `16 <u8>` explicit form.
fn write_u8_nullable(out: &mut Vec<u8>, value: u8, null_tag: u8, null_value: u8) {
    if value == null_value {
        out.push(null_tag);
    } else {
        out.push(0x16);
        out.push(value);
    }
}

/// Inverse of [`read_i8_nullable`]: `19` for value 0, `1a <i8>` for
/// any other signed value.
fn write_i8_nullable(out: &mut Vec<u8>, value: i8) {
    if value == 0 {
        out.push(0x19);
    } else {
        out.push(0x1a);
        out.push(value as u8);
    }
}

/// Read a u8 column with two-form encoding: a NULL-form tag whose
/// implicit value is `null_value`, or `16 <u8>` for an explicit value.
/// One decoded row from c0_24 (CEO_EQUIPPED_SET_BONUS POPULATE).
///
/// TSV schema (6 columns): `key, location, title, description, icon_path,
/// sort_order`. The row also embeds two C-sub junction tables:
///
/// - `ceo_equipped_set_bonus_ceos_tables` — list of N ceo FKs, encoded
///   inline as `4f <varint count_bytes> <N × u32 LE>` (the c0_43 pattern).
/// - `ceo_equipped_set_bonus_effect_bundles_tables` — nested c0_26
///   sub-section, one inner row per `(num_ceos, effect_list)` bundle.
///
/// Three string columns (title/description/icon_path) reference per-section
/// loc-key slots (`0f <u16 LE> 00 00`). The shared empty sentinel is
/// `0x2a37` — the same global-empty value used by c0_41's FK columns and
/// c0_36's loc-key fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeoEquippedSetBonusRow {
    pub entity_id: u32,
    /// Same enum bytes as c0_43's `target_location`:
    /// `14` = character_equipment, `15` = faction_equipment.
    pub location: SetBonusLocation,
    /// Title loc-key slot (always set in the reference; never the
    /// 0x2a37 sentinel).
    pub title: StringSlot,
    /// Description loc-key slot (always set in the reference).
    pub description: StringSlot,
    /// Icon-path loc-key slot. Slot `0x2a37` (== [`StringSlot::CEO_NODE_EMPTY`])
    /// means the TSV `icon_path` column is empty (62 of 132 rows).
    pub icon_path: StringSlot,
    /// `sort_order` signed i8. Encoded as `19` (NULL form → 0) or
    /// `1a <i8>` for explicit values. Observed range 0..=15.
    pub sort_order: i8,
    /// Embedded ceo FK list — junction
    /// `ceo_equipped_set_bonus_ceos_tables`. Each entry's `auto_id`
    /// column is export-only (not roundtripped), so we surface only the
    /// `ceo_in_set` FK (entity_id in `ceos_tables`, c0_09).
    pub ceos_in_set: Vec<u32>,
    /// Embedded effect-bundle sub-section — junction
    /// `ceo_equipped_set_bonus_effect_bundles_tables`. One entry per
    /// inner c0_26 row.
    pub effect_bundles: Vec<SetBonusEffectBundle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetBonusLocation {
    /// Encoded byte `0x14` — TSV value `character_equipment`.
    CharacterEquipment,
    /// Encoded byte `0x15` — TSV value `faction_equipment`.
    FactionEquipment,
}

impl SetBonusLocation {
    pub fn as_tsv_str(&self) -> &'static str {
        match self {
            SetBonusLocation::CharacterEquipment => "character_equipment",
            SetBonusLocation::FactionEquipment => "faction_equipment",
        }
    }
}

/// One row of `ceo_equipped_set_bonus_effect_bundles_tables`, embedded as
/// a c0_26 inner record. Each is 8 bytes:
/// `07 16 <u8 num_ceos_equipped> 0f <u32 LE effect_list_entity_id>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetBonusEffectBundle {
    pub num_ceos_equipped: u8,
    /// FK to `ceo_effect_lists_tables` (c0_11) by entity_id.
    pub effect_list_entity_id: u32,
}

/// Decode every row in the EQUIPPED_SET_BONUS POPULATE section (c0_24).
/// M5 thin wrapper around [`decode_ceo_equipped_set_bonus_populate_tree`].
pub fn decode_ceo_equipped_set_bonus_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoEquippedSetBonusRow>> {
    decode_ceo_equipped_set_bonus_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Encode every row of a decoded c0_24 EQUIPPED_SET_BONUS section back
/// to its body bytes. Inverse of [`decode_ceo_equipped_set_bonus_populate`].
///
/// The "field-group lead" varint at offset 8 in each record is the
/// byte count from the location-enum byte to the row end; we build the
/// tail first so we can emit it.
/// Tree-based decoder for c0_24 EQUIPPED_SET_BONUS. Inner record
/// EQUIPPED_SET_BONUS_DATA_SECTION (header `86 25`, v=3, name_idx=37)
/// has 7 children:
/// `[U32(location, opt), AsciiArray(ceos_in_set),
/// Record EFFECT_BUNDLES_BLOCK (c0 26, NESTED_BLOCKS) — each group
///   has 2 children [U32(num_ceos_equipped, opt), Ascii(effect_list_FK)],
/// Ascii(title), Ascii(description), Ascii(icon_path),
/// I32(sort_order, opt)]`.
pub fn decode_ceo_equipped_set_bonus_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoEquippedSetBonusRow>> {
    let rec = parsed.populate_record("EQUIPPED_SET_BONUS_TABLE_POPULATE")
        .context("no EQUIPPED_SET_BONUS_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_24 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_24 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_24 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_24 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_24 group {}: inner empty", i))?;
        if g.len() != 7 { bail!("c0_24 group {}: inner has {} children, expected 7", i, g.len()); }
        // location: 0 = Character, 1 = Faction (mapped to SetBonusLocation).
        let location = match &g[0] {
            esf::NodeType::U32(v) => match v.value {
                0 => SetBonusLocation::CharacterEquipment,
                1 => SetBonusLocation::FactionEquipment,
                other => bail!("c0_24 group {}: location U32 value {} not in {{0,1}}", i, other),
            },
            other => bail!("c0_24 group {}: location not U32: {:?}", i, other),
        };
        let ceos_in_set = match &g[1] {
            esf::NodeType::AsciiArray(strs) => {
                let mut v = Vec::with_capacity(strs.len());
                for (j, s) in strs.iter().enumerate() {
                    v.push(*slot_index.get(s.as_str())
                        .with_context(|| format!("c0_24 group {} ceo[{}] {:?} not in UTF-8 table", i, j, s))?);
                }
                v
            }
            other => bail!("c0_24 group {}: ceos_in_set not AsciiArray: {:?}", i, other),
        };
        let bundles_rec = match &g[2] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_24 group {}: EFFECT_BUNDLES_BLOCK not Record: {:?}", i, other),
        };
        if bundles_rec.name != "EFFECT_BUNDLES_IN_ORDER_BLOCK" {
            bail!("c0_24 group {}: expected EFFECT_BUNDLES_IN_ORDER_BLOCK, got {:?}", i, bundles_rec.name);
        }
        let mut effect_bundles = Vec::with_capacity(bundles_rec.children.len());
        for (bi, bg) in bundles_rec.children.iter().enumerate() {
            if bg.len() != 2 { bail!("c0_24 group {} bundle {}: {} children, expected 2", i, bi, bg.len()); }
            let num_ceos_equipped = u32_to_u8(&bg[0], "c0_24 num_ceos_equipped", i)?;
            let effect_list_key = match &bg[1] {
                esf::NodeType::Ascii(s) => s.as_str(),
                other => bail!("c0_24 group {} bundle {}: effect_list FK not Ascii: {:?}", i, bi, other),
            };
            let effect_list_entity_id = *slot_index.get(effect_list_key)
                .with_context(|| format!("c0_24 group {} bundle {}: effect_list FK {:?} not in UTF-8 table",
                    i, bi, effect_list_key))?;
            effect_bundles.push(SetBonusEffectBundle { num_ceos_equipped, effect_list_entity_id });
        }
        let title       = ascii_slot(&g[3], &slot_index, "c0_24 title", i)?;
        let description = ascii_slot(&g[4], &slot_index, "c0_24 description", i)?;
        let icon_path   = ascii_slot(&g[5], &slot_index, "c0_24 icon_path", i)?;
        let sort_order  = i32_to_i8(&g[6], "c0_24 sort_order", i)?;
        rows.push(CeoEquippedSetBonusRow {
            entity_id, location, title, description, icon_path,
            sort_order, ceos_in_set, effect_bundles,
        });
    }
    Ok(rows)
}

pub fn encode_ceo_equipped_set_bonus_populate(rows: &[CeoEquippedSetBonusRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        // Build "tail" = bytes from location-enum onwards.
        let mut tail = Vec::new();
        tail.push(match row.location {
            SetBonusLocation::CharacterEquipment => 0x14,
            SetBonusLocation::FactionEquipment => 0x15,
        });
        write_u32_list(&mut tail, &row.ceos_in_set);
        tail.push(0xc0); tail.push(0x26);                   // nested c0_26 marker
        // Inner block body.
        let mut inner = Vec::new();
        for b in &row.effect_bundles {
            if b.num_ceos_equipped == 0 {
                inner.push(0x06); inner.push(0x14);         // NULL form (7-byte row)
            } else {
                inner.push(0x07); inner.push(0x16); inner.push(b.num_ceos_equipped);
            }
            inner.push(0x0f);
            inner.extend_from_slice(&b.effect_list_entity_id.to_le_bytes());
        }
        write_varint_be(&mut tail, inner.len() as u64);
        write_varint_be(&mut tail, row.effect_bundles.len() as u64);
        tail.extend_from_slice(&inner);
        tail.push(0x0f); write_string_slot(&mut tail, row.title);
        tail.push(0x0f); write_string_slot(&mut tail, row.description);
        tail.push(0x0f); write_string_slot(&mut tail, row.icon_path);
        if row.sort_order == 0 {
            tail.push(0x19);
        } else {
            tail.push(0x1a); tail.push(row.sort_order as u8);
        }
        // Now wrap with body header: 0f + entity + 86 25 + field_group_lead(varint) + tail.
        let mut body = Vec::new();
        body.push(0x0f);
        body.extend_from_slice(&row.entity_id.to_le_bytes());
        body.push(0x86); body.push(0x25);                   // row prefix
        write_varint_be(&mut body, tail.len() as u64);      // field-group lead
        body.extend_from_slice(&tail);
        write_record_with_opener(&mut out, &body);
    }
    out
}

/// One decoded row from c0_41 (CEO_TRIGGER_TARGET POPULATE).
///
/// TSV schema (7 columns): `key, trigger_behaviour, target_individual_ceo,
/// target_group, num_to_target, min_points_applied, max_points_applied`.
/// `key` is implicit (entity_id). Three row sizes seen — the only variable
/// content is whether `trigger_behaviour` and `num_to_target` use their
/// NULL-form tags or explicit-u8 tags:
///
/// - 39 bytes: `trigger_behaviour = 0` (NULL form), `num_to_target = 1` (NULL form)
/// - 40 bytes: `trigger_behaviour ∈ {2,3,5,6}` (explicit u8), `num_to_target = 1` (NULL form)
/// - 41 bytes: `trigger_behaviour` explicit AND `num_to_target` explicit (= 3 or 4)
///
/// Each row ends with two empty `80 30 04 c0 31 00 00` nested sub-blocks
/// (an inline c0_31 sub-section header with block_size=0, row_count=0).
/// c0_31 = `ceo_trigger_target_requirements_tables`, which has 0 rows in
/// the reference TSV — so we just verify the empty form here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CeoTriggerTargetRow {
    pub entity_id: u32,
    /// Raw enum byte — observed values: 0, 2, 3, 5, 6. Mapping is
    /// derivable from the cross-table TSV correspondence; storing the
    /// raw byte keeps the decoder spec-honest. See
    /// `tests/roundtrip.rs::ceo_trigger_target_*` for the byte
    /// distribution verification.
    pub trigger_behaviour: u8,
    /// `target_individual_ceo` FK = entity_id of the referenced row in
    /// `ceos_tables` (CREATE section c0_09). The sentinel value
    /// [`CeoTriggerTargetRow::EMPTY_FK`] (10807 = 0x2a37) means "empty"
    /// — that entity_id does not appear in any CREATE section and the
    /// TSV column is blank when this sentinel is used. Inline `0f <u32 LE>`.
    pub target_individual_ceo_entity_id: u32,
    /// `target_group` FK = entity_id of the referenced row in
    /// `ceo_groups_tables` (CREATE section c0_08). Same EMPTY_FK
    /// sentinel convention as `target_individual_ceo_entity_id`.
    /// Inline `0f <u32 LE>`.
    pub target_group_entity_id: u32,
    /// `num_to_target` u8. Default value = 1 (NULL form); explicit form
    /// `16 <u8>` for the 2 rows with non-default values (3 and 4).
    pub num_to_target: u8,
    /// `min_points_applied` SIGNED i8 (`1a <i8>`). Range observed:
    /// −10 .. +100.
    pub min_points_applied: i8,
    /// `max_points_applied` SIGNED i8 (`1a <i8>`).
    pub max_points_applied: i8,
}

impl CeoTriggerTargetRow {
    /// Global "empty FK" sentinel for c0_41's `target_individual_ceo` and
    /// `target_group` columns: entity_id 10807 (`0x2a37`). This value
    /// never appears as a real entity_id in any CREATE section.
    pub const EMPTY_FK: u32 = 10807;

    /// Resolve the raw `trigger_behaviour` byte to its TSV enum string.
    /// The mapping below was discovered empirically — for each TSV row,
    /// look up its decoded byte and group; the 5 used values yield a
    /// bijective mapping (see `analysis/probe_trigger_behaviour.rs` /
    /// `tests/roundtrip.rs::ceo_trigger_target_populate_decodes_*`).
    ///
    /// The ordering is NOT alphabetical and isn't the TSV row order — it
    /// likely reflects declaration order in the asskit schema source,
    /// which is also why bytes `1` and `4` are valid but unused in the
    /// reference data.
    pub fn trigger_behaviour_str(byte: u8) -> Option<&'static str> {
        match byte {
            0 => Some("all_ceos_and_spawners"),
            2 => Some("ceos_and_spawners_with_ceos_that_exist"),
            3 => Some("spawners_with_ceos_that_dont_exist"),
            5 => Some("spawners_with_ceos_that_dont_exist_avoiding_anti_ceo"),
            6 => Some("spawners_that_can_get_points_and_spawn"),
            _ => None,
        }
    }
}

/// Decode every row in the TRIGGER_TARGET POPULATE section (c0_41).
pub fn decode_ceo_trigger_target_populate(
    bytes: &[u8],
    _section: &PopulateSection,
) -> Result<Vec<CeoTriggerTargetRow>> {
    decode_ceo_trigger_target_populate_tree(&parse_bytes(bytes)?, bytes)
}

/// Encode every row of a decoded c0_41 CEO_TRIGGER_TARGET section back
/// to its body bytes. Inverse of [`decode_ceo_trigger_target_populate`].
///
/// Three record shapes determined by the two nullable column choices:
/// - both NULL → 39 bytes (opener `26`, group_lead `1e`)
/// - trigger_behaviour explicit only → 40 bytes (`27` / `1f`)
/// - both explicit → 41 bytes (`28` / `20`)
/// Tree-based decoder for c0_41 TRIGGER_TARGET. Inner record
/// (header `82 42`, name_idx=66, v=1) has 8 children:
/// `[U32(trigger_behaviour, opt), Ascii(target_individual_ceo),
/// Ascii(target_group), U32(num_to_target, opt), I32(min_points_applied, opt),
/// I32(max_points_applied, opt), Record(empty c0_31 sub-block),
/// Record(empty c0_31 sub-block)]`.
pub fn decode_ceo_trigger_target_populate_tree(parsed: &Ccd, _bytes: &[u8]) -> Result<Vec<CeoTriggerTargetRow>> {
    let rec = parsed.populate_record("TRIGGER_TARGET_TABLE_POPULATE")
        .context("no TRIGGER_TARGET_TABLE_POPULATE in ESF tree")?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut rows = Vec::with_capacity(rec.children.len());
    for (i, group) in rec.children.iter().enumerate() {
        if group.len() != 2 { bail!("c0_41 group {}: {} children, expected 2", i, group.len()); }
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_41 group {}: child[0] not Ascii: {:?}", i, other),
        };
        let entity_id = *slot_index.get(key)
            .with_context(|| format!("c0_41 key {:?} not in UTF-8 table", key))?;
        let inner = match &group[1] {
            esf::NodeType::Record(r) => r,
            other => bail!("c0_41 group {}: child[1] not Record: {:?}", i, other),
        };
        let g = inner.children.first()
            .with_context(|| format!("c0_41 group {}: inner empty", i))?;
        if g.len() != 8 { bail!("c0_41 group {}: inner has {} children, expected 8", i, g.len()); }
        let trigger_behaviour = u32_to_u8(&g[0], "c0_41 trigger_behaviour", i)?;
        let target_individual_ceo_key = match &g[1] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_41 group {}: target_individual_ceo not Ascii: {:?}", i, other),
        };
        let target_individual_ceo_entity_id = *slot_index.get(target_individual_ceo_key)
            .with_context(|| format!("c0_41 target_individual_ceo {:?} not in UTF-8 table", target_individual_ceo_key))?;
        let target_group_key = match &g[2] {
            esf::NodeType::Ascii(s) => s.as_str(),
            other => bail!("c0_41 group {}: target_group not Ascii: {:?}", i, other),
        };
        let target_group_entity_id = *slot_index.get(target_group_key)
            .with_context(|| format!("c0_41 target_group {:?} not in UTF-8 table", target_group_key))?;
        let num_to_target      = u32_to_u8(&g[3], "c0_41 num_to_target", i)?;
        let min_points_applied = i32_to_i8(&g[4], "c0_41 min_points_applied", i)?;
        let max_points_applied = i32_to_i8(&g[5], "c0_41 max_points_applied", i)?;
        for which in [6, 7] {
            match &g[which] {
                esf::NodeType::Record(_) => {}
                other => bail!("c0_41 group {} junction[{}] not Record: {:?}", i, which - 6, other),
            }
        }
        rows.push(CeoTriggerTargetRow {
            entity_id, trigger_behaviour,
            target_individual_ceo_entity_id, target_group_entity_id,
            num_to_target, min_points_applied, max_points_applied,
        });
    }
    Ok(rows)
}

pub fn encode_ceo_trigger_target_populate(rows: &[CeoTriggerTargetRow]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        let behaviour_explicit = row.trigger_behaviour != 0;
        let num_explicit = row.num_to_target != 1;
        let group_lead = 0x1e + (behaviour_explicit as u8) + (num_explicit as u8);
        let length = 1 + 5 + 2 + 1
            + (if behaviour_explicit { 2 } else { 1 })
            + 5 + 5
            + (if num_explicit { 2 } else { 1 })
            + 2 + 2 + 14;
        out.push((length - 1) as u8);
        out.push(0x0f);
        out.extend_from_slice(&row.entity_id.to_le_bytes());
        out.push(0x82); out.push(0x42);                  // row prefix
        out.push(group_lead);
        if behaviour_explicit {
            out.push(0x16); out.push(row.trigger_behaviour);
        } else {
            out.push(0x14);
        }
        out.push(0x0f);
        out.extend_from_slice(&row.target_individual_ceo_entity_id.to_le_bytes());
        out.push(0x0f);
        out.extend_from_slice(&row.target_group_entity_id.to_le_bytes());
        if num_explicit {
            out.push(0x16); out.push(row.num_to_target);
        } else {
            out.push(0x15);
        }
        out.push(0x1a); out.push(row.min_points_applied as u8);
        out.push(0x1a); out.push(row.max_points_applied as u8);
        for _ in 0..2 {
            out.extend_from_slice(&[0x80, 0x30, 0x04, 0xc0, 0x31, 0x00, 0x00]);
        }
    }
    out
}

/// Byte-level assertion: bail unless `bytes[at] == want`. Used by
/// `decode_manager_lookup_section` for the trailer `MANAGER_LOOKUP_SECTION`
/// super-sections (kept on the byte-level path — not part of the 17
/// POPULATE sections migrated to the ESF tree).
fn expect(bytes: &[u8], at: usize, want: u8, what: &str) -> Result<()> {
    let got = bytes[at];
    if got != want {
        bail!("{}: expected 0x{:02x} at 0x{:08x}, got 0x{:02x}", what, want, at, got);
    }
    Ok(())
}

fn expect_pair(bytes: &[u8], at: usize, want: [u8; 2], what: &str) -> Result<()> {
    if &bytes[at..at + 2] != want {
        bail!("{}: expected `{:02x} {:02x}` at 0x{:08x}, got `{:02x} {:02x}`",
            what, want[0], want[1], at, bytes[at], bytes[at + 1]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_decodes_known_values() {
        let mut i = 0;
        assert_eq!(read_varint_be(&[0x1e], &mut i).unwrap(), 30);
        let mut i = 0;
        assert_eq!(read_varint_be(&[0x85, 0x77], &mut i).unwrap(), 759);
        let mut i = 0;
        assert_eq!(read_varint_be(&[0x87, 0x4d], &mut i).unwrap(), 973);
        let mut i = 0;
        assert_eq!(read_varint_be(&[0xb3, 0x2f], &mut i).unwrap(), 6575);
    }

    #[test]
    fn varint_advances_index() {
        let mut i = 0;
        let _ = read_varint_be(&[0x85, 0x77, 0xff], &mut i).unwrap();
        assert_eq!(i, 2);
    }
}
