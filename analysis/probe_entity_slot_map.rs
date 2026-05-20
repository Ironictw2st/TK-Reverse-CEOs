// For each CREATE section, build an entity_id → slot_id map by
// joining decoded (entity_id, val) records with reference TSV keys
// and searching for those keys in the string pool. Look for patterns.
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();

    // Reverse index: key_string → slot_id.
    let mut key_to_slot: std::collections::HashMap<&str, u32> = Default::default();
    for s in &parsed.string_pool.strings {
        key_to_slot.insert(s.value.as_str(), s.slot_id);
    }
    println!("pool: {} entries; reverse index size {}",
        parsed.string_pool.strings.len(), key_to_slot.len());

    // Pick a few CREATE sections to investigate.
    for (table_idx, table_name) in [
        (0x12u8, "ceo_rarities_tables"),
        (0x02, "ceo_categories_tables"),
        (0x07, "ceo_equipped_set_bonuses_tables"),
        (0x11, "ceo_effect_lists_tables"),
    ] {
        let ref_keys = ccd_reverse::read_reference_keys(
            &std::path::PathBuf::from(r"Z:\TKCeo\reference\ceo_db"),
            table_name,
        ).unwrap();
        let create = parsed.create_by_table_idx(table_idx).unwrap();
        let mut entity_slot: Vec<(u32, u32, u32)> = Vec::new(); // (entity, val, slot)
        let mut missing = 0;
        for r in &create.records {
            let key = &ref_keys[(r.val - 1) as usize];
            if let Some(&slot) = key_to_slot.get(key.as_str()) {
                entity_slot.push((r.entity_id, r.val, slot));
            } else {
                missing += 1;
            }
        }
        entity_slot.sort_by_key(|t| t.0);
        println!("\n=== c0_{:02x} {} ({} rows, {} keys not in pool) ===",
            table_idx, table_name, create.records.len(), missing);
        for (e, v, s) in entity_slot.iter().take(8) {
            println!("  entity={:5}  val={:5}  slot={}", e, v, s);
        }
        // Check if slots are contiguous when sorted by entity_id.
        let mut by_entity = entity_slot.clone();
        by_entity.sort_by_key(|t| t.0);
        let mut by_val = entity_slot.clone();
        by_val.sort_by_key(|t| t.1);
        // Are slots sorted when entities sorted?
        let slots_in_entity_order: Vec<u32> = by_entity.iter().map(|t| t.2).collect();
        let slots_in_val_order: Vec<u32> = by_val.iter().map(|t| t.2).collect();
        let entity_sorted = slots_in_entity_order.windows(2).all(|w| w[0] < w[1]);
        let val_sorted = slots_in_val_order.windows(2).all(|w| w[0] < w[1]);
        println!("  slots monotonic with entity_id? {}, with val? {}", entity_sorted, val_sorted);
        if let (Some(min), Some(max)) = (slots_in_entity_order.iter().min(), slots_in_entity_order.iter().max()) {
            println!("  slot range: {} .. {}  (span {}, table rows {})",
                min, max, max - min, entity_slot.len());
        }
    }
}
