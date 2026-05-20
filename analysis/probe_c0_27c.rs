use ccd_reverse;

fn main() {
    let ref_bytes = std::fs::read("reference/ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).unwrap();
    let section = parsed.populate_by_table_idx(0x27).unwrap();
    let decoded = ccd_reverse::decode_ceo_group_populate(&ref_bytes, section).unwrap();
    let groups_text = std::fs::read_to_string("reference/ceo_db/ceo_groups_tables/data__.tsv").unwrap();
    let groups_tsv: Vec<Vec<&str>> = groups_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();
    let ceos_text = std::fs::read_to_string("reference/ceo_db/ceos_tables/data__.tsv").unwrap();
    let ceos_tsv: Vec<Vec<&str>> = ceos_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();

    // Find the first multi-ceo group in binary order.
    for row in &decoded {
        if row.ceos.len() < 3 { continue; }
        let val = parsed.tsv_row_for(0x08, row.entity_id).unwrap();
        let key = groups_tsv[(val - 1) as usize][0];
        println!("=== group `{}` (binary order, {} ceos) ===", key, row.ceos.len());
        for (i, e) in row.ceos.iter().take(15).enumerate() {
            let cv = parsed.tsv_row_for(0x09, e.ceo_entity_id).unwrap();
            let ck = ceos_tsv[(cv - 1) as usize][0];
            println!("  [{}] entity={} weight={} ceo=`{}`", i, e.ceo_entity_id, e.trigger_weighting, ck);
        }
        break;
    }
}
