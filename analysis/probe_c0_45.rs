use ccd_reverse;

fn main() {
    let ref_bytes = std::fs::read("reference/ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).unwrap();
    let section = parsed.populate_by_table_idx(0x45).unwrap();
    let decoded = ccd_reverse::decode_ceo_effect_list_populate(&ref_bytes, section).unwrap();
    // Print the first 3 rows' entries.
    let create = parsed.create_by_table_idx(0x11).unwrap();
    let tsv = std::fs::read_to_string("reference/ceo_db/ceo_effect_lists_tables/data__.tsv").unwrap();
    let tsv_rows: Vec<Vec<&str>> = tsv.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();
    for row in &decoded[0..3.min(decoded.len())] {
        let val = create.records.iter().find(|c| c.entity_id == row.entity_id).map(|c| c.val).unwrap();
        let key = tsv_rows[(val - 1) as usize][0];
        println!("entity_id={}, key=`{}`, effects.len()={}", row.entity_id, key, row.effects.len());
        for (i, e) in row.effects.iter().enumerate() {
            let effect_str = parsed.string_pool.get(e.effect.0 as u32).unwrap_or("?");
            let scope_str  = parsed.string_pool.get(e.effect_scope.0 as u32).unwrap_or("?");
            let mode_str   = parsed.string_pool.get(e.mode.0 as u32).unwrap_or("(empty)");
            println!("  [{}] effect={} ({:04x}) value={} scope={} ({:04x}) mode={} ({:04x})", i,
                effect_str, e.effect.0, e.value, scope_str, e.effect_scope.0, mode_str, e.mode.0);
        }
    }
}
