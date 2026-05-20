// Exhaustive search for ANY contiguous u16 or u32 list of slot_ids
// matching the entity_id → slot mapping for c0_02 (the smallest
// table with 30 entries; if any encoding exists, it should find it).
//
// Also tries `(low_u16, high_u16=0)` 4-byte form (the in-row slot ref
// shape) and varint-encoded sequences.
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let mut key_to_slot: std::collections::HashMap<&str, u32> = Default::default();
    for s in &parsed.string_pool.strings {
        key_to_slot.insert(s.value.as_str(), s.slot_id);
    }
    let ref_db = std::path::PathBuf::from(r"Z:\TKCeo\reference\ceo_db");
    let keys = ccd_reverse::read_reference_keys(&ref_db, "ceo_categories_tables").unwrap();
    let create = parsed.create_by_table_idx(0x02).unwrap();
    let mut by_entity: Vec<(u32, u32)> = create.records.iter()
        .map(|r| (r.entity_id, key_to_slot[keys[(r.val - 1) as usize].as_str()]))
        .collect();
    by_entity.sort_by_key(|t| t.0);
    println!("c0_02 entity_id → slot (sorted by entity_id):");
    for (e, s) in by_entity.iter().take(5) { println!("  {} → {}", e, s); }

    // Try ALL window sizes from 4 to 60 bytes starting from a SHORT
    // prefix of the entity-sorted slot list. The first few slots of c0_02
    // (sorted by entity_id) are: 6581, 14278, 9496, 10456, ...
    let prefix_3: Vec<u32> = by_entity.iter().take(3).map(|t| t.1).collect();

    // u32 LE encoding of 3 slots:
    let n3_u32: Vec<u8> = prefix_3.iter().flat_map(|s| s.to_le_bytes()).collect();
    // u16 LE encoding of 3 slots:
    let n3_u16: Vec<u8> = prefix_3.iter().flat_map(|s| (*s as u16).to_le_bytes()).collect();
    // `<u16 slot> 00 00` encoding (4 bytes each):
    let n3_slot4: Vec<u8> = prefix_3.iter().flat_map(|s| {
        let mut b = (*s as u16).to_le_bytes().to_vec();
        b.push(0); b.push(0);
        b
    }).collect();
    // BE varint encoding:
    fn varint_be(mut v: u64) -> Vec<u8> {
        let mut out = vec![];
        let mut bs = vec![];
        loop {
            bs.push((v & 0x7f) as u8);
            v >>= 7;
            if v == 0 { break; }
        }
        for i in (0..bs.len()).rev() {
            let mut b = bs[i];
            if i != 0 { b |= 0x80; }
            out.push(b);
        }
        out
    }
    let n3_varint: Vec<u8> = prefix_3.iter().flat_map(|s| varint_be(*s as u64)).collect();

    for (name, needle) in [
        ("3-slot u32 LE", n3_u32),
        ("3-slot u16 LE", n3_u16),
        ("3-slot <u16 slot> 00 00", n3_slot4),
        ("3-slot BE varint", n3_varint),
    ] {
        let mut hits = vec![];
        for i in 0..=bytes.len().saturating_sub(needle.len()) {
            if bytes[i..i + needle.len()] == needle[..] {
                hits.push(i);
            }
        }
        println!("  {} ({} bytes): {} hits {:?}",
            name, needle.len(), hits.len(),
            hits.iter().take(5).map(|h| format!("0x{:08x}", h)).collect::<Vec<_>>());
    }

    // ALSO check the val-sorted ordering (entity_id 1 → val 14 → slot ?).
    // For c0_02, val 1 corresponds to which entity? Build val → slot.
    let mut by_val: Vec<(u32, u32)> = create.records.iter()
        .map(|r| (r.val, key_to_slot[keys[(r.val - 1) as usize].as_str()]))
        .collect();
    by_val.sort_by_key(|t| t.0);
    println!("\nc0_02 val → slot (sorted by val = TSV row):");
    for (v, s) in by_val.iter().take(5) { println!("  val={} → slot={}", v, s); }
    let prefix_v3: Vec<u32> = by_val.iter().take(3).map(|t| t.1).collect();
    let nv_u32: Vec<u8> = prefix_v3.iter().flat_map(|s| s.to_le_bytes()).collect();
    let nv_u16: Vec<u8> = prefix_v3.iter().flat_map(|s| (*s as u16).to_le_bytes()).collect();
    for (name, needle) in [("val-order 3-slot u32 LE", nv_u32), ("val-order 3-slot u16 LE", nv_u16)] {
        let mut hits = vec![];
        for i in 0..=bytes.len().saturating_sub(needle.len()) {
            if bytes[i..i + needle.len()] == needle[..] {
                hits.push(i);
            }
        }
        println!("  {} ({} bytes): {} hits {:?}",
            name, needle.len(), hits.len(),
            hits.iter().take(5).map(|h| format!("0x{:08x}", h)).collect::<Vec<_>>());
    }
}
