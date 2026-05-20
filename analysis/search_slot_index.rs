// Search the .ccd file for a contiguous list of slot_ids that could be
// an entity_id → key slot index. For each CREATE table, we know:
//   entity_id N → slot_id S (via reference-TSV bootstrap + pool search)
// If the .ccd stores a flat array of slot_ids ordered by entity_id,
// it'd be a `count × 4` byte block. Search for the byte pattern.
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();

    let mut key_to_slot: std::collections::HashMap<&str, u32> = Default::default();
    for s in &parsed.string_pool.strings {
        key_to_slot.insert(s.value.as_str(), s.slot_id);
    }

    let ref_db = std::path::PathBuf::from(r"Z:\TKCeo\reference\ceo_db");

    // Build slot-list per CREATE table, in 3 orderings.
    for (table_idx, table_name) in [
        (0x02u8, "ceo_categories_tables"),
        (0x12, "ceo_rarities_tables"),
        (0x05, "ceo_equipment_managers_tables"),  // 29 rows, manageable
    ] {
        let keys = ccd_reverse::read_reference_keys(&ref_db, table_name).unwrap();
        let create = parsed.create_by_table_idx(table_idx).unwrap();
        let mut by_entity: Vec<(u32, u32)> = create.records.iter()
            .map(|r| (r.entity_id, key_to_slot[keys[(r.val - 1) as usize].as_str()]))
            .collect();
        by_entity.sort_by_key(|t| t.0);
        let mut by_val: Vec<(u32, u32)> = create.records.iter()
            .map(|r| (r.val, key_to_slot[keys[(r.val - 1) as usize].as_str()]))
            .collect();
        by_val.sort_by_key(|t| t.0);

        // The "by entity" needle: 4-byte u32 slot per entity, sorted by entity_id ascending.
        let mut needle_by_entity: Vec<u8> = Vec::new();
        for (_, slot) in &by_entity {
            needle_by_entity.extend_from_slice(&slot.to_le_bytes());
        }
        let mut needle_by_val: Vec<u8> = Vec::new();
        for (_, slot) in &by_val {
            needle_by_val.extend_from_slice(&slot.to_le_bytes());
        }

        let hits_entity: Vec<usize> = find_all(&bytes, &needle_by_entity);
        let hits_val: Vec<usize> = find_all(&bytes, &needle_by_val);
        println!("c0_{:02x} {} ({} rows): by_entity u32 needle hits={:?}, by_val u32 hits={:?}",
            table_idx, table_name, create.records.len(), hits_entity, hits_val);

        // Try slots as u16 LE (no padding).
        let needle_u16_e: Vec<u8> = by_entity.iter()
            .flat_map(|(_, s)| (*s as u16).to_le_bytes()).collect();
        let needle_u16_v: Vec<u8> = by_val.iter()
            .flat_map(|(_, s)| (*s as u16).to_le_bytes()).collect();
        let hits_u16_e = find_all(&bytes, &needle_u16_e);
        let hits_u16_v = find_all(&bytes, &needle_u16_v);
        println!("  u16-only by_entity hits={:?}, by_val hits={:?}",
            hits_u16_e, hits_u16_v);

        // Try entity_id → slot pairs (`<u32 entity> <u32 slot>`).
        let needle_pair: Vec<u8> = by_entity.iter()
            .flat_map(|(e, s)| {
                let mut b = e.to_le_bytes().to_vec();
                b.extend_from_slice(&s.to_le_bytes());
                b
            }).collect();
        let hits_pair = find_all(&bytes, &needle_pair);
        println!("  (entity, slot) pair u32 hits={:?}", hits_pair);

        // What about (slot, entity) pairs sorted by slot?
        let mut by_slot: Vec<(u32, u32)> = create.records.iter()
            .map(|r| (key_to_slot[keys[(r.val - 1) as usize].as_str()], r.entity_id))
            .collect();
        by_slot.sort_by_key(|t| t.0);
        let needle_slot_entity: Vec<u8> = by_slot.iter()
            .flat_map(|(s, e)| {
                let mut b = s.to_le_bytes().to_vec();
                b.extend_from_slice(&e.to_le_bytes());
                b
            }).collect();
        let hits_se = find_all(&bytes, &needle_slot_entity);
        println!("  (slot, entity) pair sorted-by-slot u32 hits={:?}", hits_se);
    }
}

fn find_all(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut hits = Vec::new();
    if needle.is_empty() || needle.len() > haystack.len() {
        return hits;
    }
    for i in 0..=(haystack.len() - needle.len()) {
        if haystack[i..i + needle.len()] == needle[..] {
            hits.push(i);
        }
    }
    hits
}
