// Experiment: emit ceo_equipment_category_managers_tables TSV using
// only data we can derive from the .ccd (decoded rows + string pool).
// No reference-TSV bootstrap. Compare against reference and report
// what survives, what's lost.
//
// Schema reminder (11 columns):
//   key, category, minimum_slots, maximum_slots,
//   slots_can_be_empty, slots_allow_equipped_inactive_ceos,
//   slot_ceos_are_permanent_once_equipped, slot_ceos_are_selectable,
//   ceo_source_location_1, ceo_source_location_2, ceo_source_location_3

fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();

    let create = parsed.create_by_table_idx(0x06).unwrap();
    let section = parsed.populate_by_table_idx(0x22).unwrap();
    let rows = ccd_reverse::decode_ceo_equipment_category_manager_populate(&bytes, section).unwrap();

    // val → decoded row (so we emit in TSV order, 1..N).
    let val_to_row: std::collections::HashMap<u32, &ccd_reverse::CeoEquipmentCategoryManagerRow>
        = create.records.iter()
            .filter_map(|r| rows.iter().find(|d| d.entity_id == r.entity_id).map(|d| (r.val, d)))
            .collect();

    println!("=== autonomous c0_22 emission (only .ccd + pool, no reference TSV) ===\n");

    // For each row, emit what we can.
    for val in 1..=create.records.len() as u32 {
        let row = val_to_row[&val];

        // key: no entity_id → key index in the .ccd → cannot derive.
        let key = "???";

        // category: FK = entity_id of a ceo_categories row. We CAN
        // resolve to "val_in_c0_02", but the *key* of that category
        // row is also unrecoverable. Emit `category_val:N`.
        let category = match parsed.tsv_row_for(0x02, row.category_entity_id) {
            Some(v) => format!("category_val:{}", v),
            None => format!("entity:{}?", row.category_entity_id),
        };

        // Bools and ints: directly decoded.
        let minimum_slots = row.min_slots.to_string();
        let maximum_slots = row.max_slots.to_string();
        let b1 = if row.slots_can_be_empty { "true" } else { "false" };
        let b2 = if row.slots_allow_equipped_inactive_ceos { "true" } else { "false" };
        let b3 = if row.slot_ceos_are_permanent_once_equipped { "true" } else { "false" };
        let b4 = if row.slot_ceos_are_selectable { "true" } else { "false" };

        // Locations: from the 2-bit bitmask. Reference TSV emits
        // faction FIRST when both bits are set (asskit convention),
        // then character. For mask=0b01 only emit character; for
        // mask=0b10 only emit faction.
        let mut locations: Vec<&str> = vec![];
        if row.location_mask & 0b10 != 0 { locations.push("faction_ceo_manager"); }
        if row.location_mask & 0b01 != 0 { locations.push("character_ceo_manager"); }
        let l1 = locations.get(0).copied().unwrap_or("");
        let l2 = locations.get(1).copied().unwrap_or("");
        let l3 = locations.get(2).copied().unwrap_or("");
        let _ = l3;

        println!("val={:2} {}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            val, key, category, minimum_slots, maximum_slots,
            b1, b2, b3, b4, l1, l2, l3);
    }

    // Now diff against reference (only to score the experiment, NOT used
    // as bootstrap).
    println!("\n=== diff against reference ===\n");
    let ref_text = std::fs::read_to_string(
        r"Z:\TKCeo\reference\ceo_db\ceo_equipment_category_managers_tables\data__.tsv"
    ).unwrap();
    let ref_rows: Vec<Vec<String>> = ref_text.lines().skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').map(|s| s.to_string()).collect())
        .collect();

    let mut col_matches = vec![0u32; 11];
    for val in 1..=30u32 {
        let row = val_to_row[&val];
        let ref_row = &ref_rows[(val - 1) as usize];

        // Compare each column where we have a decoded value.
        // key (col 0): "???" vs ref — never matches.
        // category (col 1): we emit `category_val:N`, ref has key — never matches.
        // min_slots / max_slots: integers — should match.
        if row.min_slots.to_string() == ref_row[2] { col_matches[2] += 1; }
        if row.max_slots.to_string() == ref_row[3] { col_matches[3] += 1; }
        // bools.
        let exp_b1 = ref_row[4].as_str();
        let got_b1 = if row.slots_can_be_empty { "true" } else { "false" };
        if got_b1 == exp_b1 { col_matches[4] += 1; }
        let got_b2 = if row.slots_allow_equipped_inactive_ceos { "true" } else { "false" };
        if got_b2 == ref_row[5] { col_matches[5] += 1; }
        let got_b3 = if row.slot_ceos_are_permanent_once_equipped { "true" } else { "false" };
        if got_b3 == ref_row[6] { col_matches[6] += 1; }
        let got_b4 = if row.slot_ceos_are_selectable { "true" } else { "false" };
        if got_b4 == ref_row[7] { col_matches[7] += 1; }
        // locations: same ordering convention as above (faction first).
        let mut locs: Vec<&str> = vec![];
        if row.location_mask & 0b10 != 0 { locs.push("faction_ceo_manager"); }
        if row.location_mask & 0b01 != 0 { locs.push("character_ceo_manager"); }
        for i in 0..3 {
            let got = locs.get(i).copied().unwrap_or("");
            if got == ref_row[8 + i] { col_matches[8 + i] += 1; }
        }
    }

    let col_names = ["key", "category", "min_slots", "max_slots",
        "slots_can_be_empty", "slots_allow_equipped_inactive_ceos",
        "slot_ceos_are_permanent_once_equipped", "slot_ceos_are_selectable",
        "ceo_source_location_1", "ceo_source_location_2", "ceo_source_location_3"];
    // Show the 6 mismatched location rows.
    println!("\n=== location mismatches ===");
    for val in 1..=30u32 {
        let row = val_to_row[&val];
        let ref_row = &ref_rows[(val - 1) as usize];
        let mut locs: Vec<&str> = vec![];
        if row.location_mask & 0b10 != 0 { locs.push("faction_ceo_manager"); }
        if row.location_mask & 0b01 != 0 { locs.push("character_ceo_manager"); }
        let got1 = locs.get(0).copied().unwrap_or("");
        let got2 = locs.get(1).copied().unwrap_or("");
        if got1 != ref_row[8] || got2 != ref_row[9] {
            println!("  val={:2} mask=0b{:02b}  emit:[{:?}, {:?}]  ref:[{:?}, {:?}, {:?}]",
                val, row.location_mask, got1, got2,
                ref_row[8], ref_row[9], ref_row[10]);
        }
    }
    println!();

    for (i, name) in col_names.iter().enumerate() {
        let m = col_matches[i];
        let status = match (i, m) {
            (0, _) | (1, _) => "UNRECOVERABLE (key/FK; no entity_id→key index)".to_string(),
            (_, 30) => format!("✓ {}/30 match", m),
            (_, _) => format!("✗ {}/30 match", m),
        };
        println!("  col {:>2} {:42}  {}", i, name, status);
    }
}
