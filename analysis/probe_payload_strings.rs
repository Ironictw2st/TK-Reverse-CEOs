fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let section = parsed.populate_by_table_idx(0x43).unwrap();
    let rows = ccd_reverse::decode_ceo_trigger_populate(&bytes, section).unwrap();
    let ref_rows = ccd_reverse::read_reference_rows(
        std::path::Path::new(r"Z:\TKCeo\reference\ceo_db"),
        "ceo_triggers_tables").unwrap();
    let create = parsed.create_by_table_idx(0x10).unwrap();
    let val_to_row: std::collections::HashMap<u32, &ccd_reverse::CeoTriggerRow>
        = create.records.iter().filter_map(|r| rows.iter().find(|d| d.entity_id == r.entity_id).map(|d| (r.val, d))).collect();
    let mut matches = 0;
    let mut mismatches = 0;
    let mut sample_mismatch: Option<(u32, String, String)> = None;
    for val in 1..=ref_rows.len() as u32 {
        let row = val_to_row[&val];
        let ref_row = &ref_rows[(val - 1) as usize];
        let pool_str = parsed.string_pool.get(row.payload_description.0 as u32).unwrap_or("<missing>");
        if pool_str == ref_row[2] {
            matches += 1;
        } else {
            mismatches += 1;
            if sample_mismatch.is_none() {
                sample_mismatch = Some((val, pool_str.to_string(), ref_row[2].clone()));
            }
        }
    }
    println!("c0_43 payload_description: pool resolves correctly for {}/{} rows", matches, ref_rows.len());
    if let Some((v, got, want)) = sample_mismatch {
        println!("  sample mismatch val={}: pool says {:?}, ref says {:?}", v, got, want);
    }
}
