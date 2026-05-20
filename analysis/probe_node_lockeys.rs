fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let section = parsed.populate_by_table_idx(0x36).unwrap();
    let rows = ccd_reverse::decode_ceo_node_populate(&bytes, section).unwrap();
    let create = parsed.create_by_table_idx(0x0c).unwrap();
    let ref_keys = ccd_reverse::read_reference_keys(
        std::path::Path::new(r"Z:\TKCeo\reference\ceo_db"),
        "ceo_nodes_tables").unwrap();
    // Build val → entity_id map
    let val_to_entity: std::collections::HashMap<u32, u32> = create.records.iter()
        .map(|r| (r.val, r.entity_id)).collect();
    let entity_to_row: std::collections::HashMap<u32, &ccd_reverse::CeoNodeRow> =
        rows.iter().map(|r| (r.entity_id, r)).collect();

    // Check rows 1..6: do their title slots contain the right loc-key?
    println!("Sampling c0_36 title slot → pool string vs expected loc-key:");
    for val in 1..=6u32 {
        let entity = val_to_entity[&val];
        let row = entity_to_row[&entity];
        let key = &ref_keys[(val - 1) as usize];
        let expected = format!("ceo_nodes_title_{}", key);
        let pool_str = parsed.string_pool.get(row.title.0 as u32).unwrap_or("<missing>");
        let ok = if pool_str == expected { "✓" } else { "✗" };
        println!("  val={} key={}\n    title slot=0x{:04x}\n    pool[{}] = {:?}\n    expected   {:?}\n    match {}",
            val, key, row.title.0, row.title.0, pool_str, expected, ok);
    }
}
