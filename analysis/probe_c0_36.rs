use ccd_reverse;

fn main() {
    let ref_bytes = std::fs::read("reference/ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).unwrap();
    let effect_lists_tsv_text = std::fs::read_to_string("reference/ceo_db/ceo_effect_lists_tables/data__.tsv").unwrap();
    let tsv: Vec<Vec<&str>> = effect_lists_tsv_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();
    let create = parsed.create_by_table_idx(0x11).unwrap();
    for target in ["3k_cp01_ceo_node_guo_jias_armour_unique_01", "3k_cp01_ceo_node_huang_gais_armour_unique_01"] {
        let val = (1..=tsv.len() as u32).find(|&v| tsv[(v-1) as usize][0] == target);
        match val {
            Some(v) => {
                let eid = create.records.iter().find(|r| r.val == v).map(|r| r.entity_id);
                println!("{} → val={}, entity_id={:?}", target, v, eid);
            }
            None => println!("{} → NOT IN c0_11 TSV", target),
        }
    }
}
