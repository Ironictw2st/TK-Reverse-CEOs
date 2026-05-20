use ccd_reverse;

fn main() {
    let ref_bytes = std::fs::read("reference/ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).unwrap();
    let section = parsed.populate_by_table_idx(0x27).unwrap();
    let decoded = ccd_reverse::decode_ceo_group_populate(&ref_bytes, section).unwrap();
    let groups_tsv_text = std::fs::read_to_string("reference/ceo_db/ceo_groups_tables/data__.tsv").unwrap();
    let groups_tsv: Vec<Vec<&str>> = groups_tsv_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();
    let ceos_tsv_text = std::fs::read_to_string("reference/ceo_db/ceos_tables/data__.tsv").unwrap();
    let ceos_tsv: Vec<Vec<&str>> = ceos_tsv_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();

    // Find the group "starting_ancillaries_faction" in decoded rows.
    let target_group = "3k_main_ceo_group_ancillary_trigger_starting_ancillaries_faction";
    for row in &decoded {
        let val = parsed.tsv_row_for(0x08, row.entity_id).unwrap();
        let key = groups_tsv[(val - 1) as usize][0];
        if key != target_group { continue; }
        println!("group=`{}`, ceos.len()={}", key, row.ceos.len());
        // Find dual_axes_exceptional
        for e in &row.ceos {
            let cv = parsed.tsv_row_for(0x09, e.ceo_entity_id).unwrap();
            let ck = ceos_tsv[(cv - 1) as usize][0];
            if ck.contains("dual_axes_exceptional") || ck.contains("halberd_refined") || ck.contains("ceremonial_sword_refined") {
                println!("  ceo=`{}`  weight={}", ck, e.trigger_weighting);
            }
        }
        break;
    }
}
