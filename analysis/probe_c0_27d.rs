use ccd_reverse;

fn main() {
    let ref_bytes = std::fs::read("reference/ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).unwrap();
    let section = parsed.populate_by_table_idx(0x27).unwrap();
    let decoded = ccd_reverse::decode_ceo_group_populate(&ref_bytes, section).unwrap();
    let groups_text = std::fs::read_to_string("reference/ceo_db/ceo_groups_tables/data__.tsv").unwrap();
    let groups_tsv: Vec<Vec<&str>> = groups_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();
    let spawners_text = std::fs::read_to_string("reference/ceo_db/ceo_spawners_tables/data__.tsv").unwrap();
    let spawners_tsv: Vec<Vec<&str>> = spawners_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();

    for row in &decoded {
        let val = parsed.tsv_row_for(0x08, row.entity_id).unwrap();
        let key = groups_tsv[(val - 1) as usize][0];
        if key != "3k_main_ceo_group_trait_physical_all" { continue; }
        println!("=== group `{}` ({} spawners) ===", key, row.spawners.len());
        for (i, &sid) in row.spawners.iter().enumerate() {
            let sv = parsed.tsv_row_for(0x0a, sid).unwrap();
            let sk = &spawners_tsv[(sv - 1) as usize][0];
            println!("  [{}] entity={} `{}`", i, sid, sk);
        }
        break;
    }
}
