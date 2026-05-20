// Discover the c0_41 trigger_behaviour byte → TSV enum-string mapping.
use std::collections::BTreeMap;

fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let sec = parsed.populate_by_table_idx(0x41).unwrap();
    let rows = ccd_reverse::decode_ceo_trigger_target_populate(&bytes, sec).unwrap();

    let tsv_lines: Vec<Vec<String>> = std::fs::read_to_string(
        r"Z:\TKCeo\reference\ceo_db\ceo_trigger_targets_tables\data__.tsv")
        .unwrap()
        .lines().skip(2)
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect();

    let mut map: BTreeMap<u8, BTreeMap<String, usize>> = BTreeMap::new();
    for row in &rows {
        let rn = parsed.tsv_row_for(0x0f, row.entity_id).unwrap();
        let tsv = &tsv_lines[(rn - 1) as usize];
        *map.entry(row.trigger_behaviour).or_default().entry(tsv[1].clone()).or_insert(0) += 1;
    }
    for (b, m) in &map {
        println!("byte {:>3}:", b);
        for (k, n) in m { println!("    {:>3} × {}", n, k); }
    }
}
