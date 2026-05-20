use ccd_reverse;

fn main() {
    let ref_bytes = std::fs::read("reference/ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).unwrap();
    let section = parsed.populate_by_table_idx(0x43).unwrap();
    let decoded = ccd_reverse::decode_ceo_trigger_populate(&ref_bytes, section).unwrap();
    let create = parsed.create_by_table_idx(0x10).unwrap();
    let triggers_tsv = std::fs::read_to_string("reference/ceo_db/ceo_triggers_tables/data__.tsv").unwrap();
    let trigger_rows: Vec<Vec<&str>> = triggers_tsv.lines().skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').collect())
        .collect();
    let targets_tsv = std::fs::read_to_string("reference/ceo_db/ceo_trigger_targets_tables/data__.tsv").unwrap();
    let target_rows: Vec<Vec<&str>> = targets_tsv.lines().skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').collect())
        .collect();
    for row in &decoded {
        if row.refs.len() > 1 {
            let val = create.records.iter().find(|c| c.entity_id == row.entity_id).map(|c| c.val).unwrap();
            let key = trigger_rows[(val - 1) as usize][0];
            let keys: Vec<String> = row.refs.iter().map(|&eid| {
                parsed.tsv_row_for(0x0f, eid).map(|v| target_rows[(v - 1) as usize][0].to_string())
                    .unwrap_or_else(|| format!("ENT={}", eid))
            }).collect();
            println!("trigger entity_id={}, key=`{}`", row.entity_id, key);
            println!("  refs (in binary order): {:?}", row.refs);
            println!("  resolved keys: {:?}", keys);
            println!();
        }
    }
}
