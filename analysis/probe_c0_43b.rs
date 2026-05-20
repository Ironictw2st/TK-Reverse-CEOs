use ccd_reverse;

fn main() {
    let ref_bytes = std::fs::read("reference/ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).unwrap();
    let targets_tsv = std::fs::read_to_string("reference/ceo_db/ceo_trigger_targets_tables/data__.tsv").unwrap();
    let target_rows: Vec<Vec<&str>> = targets_tsv.lines().skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').collect())
        .collect();
    for &eid in &[10590u32, 10565, 10622] {
        let val = parsed.tsv_row_for(0x0f, eid).unwrap();
        let key = target_rows[(val - 1) as usize][0];
        println!("entity {} → trigger_target `{}`", eid, key);
    }
}
