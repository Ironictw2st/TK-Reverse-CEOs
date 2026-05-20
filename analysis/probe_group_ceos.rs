use std::collections::{BTreeMap, HashSet};
fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let sec = parsed.populate_by_table_idx(0x27).unwrap();
    let rows = ccd_reverse::decode_ceo_group_populate(&bytes, sec).unwrap();
    let groups_tsv: Vec<Vec<String>> = std::fs::read_to_string(
        r"Z:\TKCeo\reference\ceo_db\ceo_groups_tables\data__.tsv")
        .unwrap().lines().skip(2)
        .map(|l| l.split('\t').map(str::to_string).collect()).collect();
    let target = "3k_main_ceo_group_ancillary_trigger_starting_ancillaries_faction";
    for row in &rows {
        let rn = parsed.tsv_row_for(0x08, row.entity_id).unwrap();
        let key = &groups_tsv[(rn - 1) as usize][0];
        if key == target {
            println!(
                "group `{}` has {} ceo entries in binary, {} distinct ceo entity_ids",
                key,
                row.ceos.len(),
                row.ceos.iter().map(|e| e.ceo_entity_id).collect::<HashSet<_>>().len()
            );
            let mut by_weight: BTreeMap<u32, usize> = BTreeMap::new();
            for e in &row.ceos {
                *by_weight.entry(e.trigger_weighting.to_bits()).or_insert(0) += 1;
            }
            for (b, n) in by_weight {
                println!("  weight {} : {} entries", f32::from_bits(b), n);
            }
            return;
        }
    }
    println!("not found");
}
