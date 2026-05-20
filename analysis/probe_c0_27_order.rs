use ccd_reverse;
use std::collections::HashMap;

fn main() {
    let ref_bytes = std::fs::read("reference/ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).unwrap();
    let section = parsed.populate_by_table_idx(0x27).unwrap();
    let decoded = ccd_reverse::decode_ceo_group_populate(&ref_bytes, section).unwrap();

    let groups_text = std::fs::read_to_string("reference/ceo_db/ceo_groups_tables/data__.tsv").unwrap();
    let groups_tsv: Vec<Vec<&str>> = groups_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();
    let spawners_text = std::fs::read_to_string("reference/ceo_db/ceo_spawners_tables/data__.tsv").unwrap();
    let spawners_tsv: Vec<Vec<&str>> = spawners_text.lines().skip(2).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();

    // Build spawner_key -> record_timestamp from source XML.
    let xml = std::fs::read_to_string(
        "C:/Program Files (x86)/Steam/steamapps/common/Total War THREE KINGDOMS/assembly_kit/raw_data/db/ceo_spawners.xml"
    ).unwrap();
    let mut ts_by_key: HashMap<String, u64> = HashMap::new();
    let mut uuid_by_key: HashMap<String, String> = HashMap::new();
    for line in xml.lines() {
        if let Some(start) = line.find("<ceo_spawners record_uuid=\"{") {
            let after = &line[start + "<ceo_spawners record_uuid=\"{".len()..];
            let uuid_end = after.find("}\"").unwrap();
            let uuid = &after[..uuid_end];
            let ts_start = line.find("record_timestamp=\"").unwrap() + "record_timestamp=\"".len();
            let ts_end = line[ts_start..].find('"').unwrap();
            let ts: u64 = line[ts_start..ts_start + ts_end].parse().unwrap();
            let key_start = line.find("record_key=\"").unwrap() + "record_key=\"".len();
            let key_end = line[key_start..].find('"').unwrap();
            let key = &line[key_start..key_start + key_end];
            ts_by_key.insert(key.to_string(), ts);
            uuid_by_key.insert(key.to_string(), uuid.to_string());
        }
    }

    for row in &decoded {
        let val = parsed.tsv_row_for(0x08, row.entity_id).unwrap();
        let key = groups_tsv[(val - 1) as usize][0];
        if key != "3k_main_ceo_group_trait_physical_all" { continue; }
        println!("=== Binary order with metadata ===");
        for (i, &sid) in row.spawners.iter().enumerate() {
            let sv = parsed.tsv_row_for(0x0a, sid).unwrap();
            let sk: &str = &spawners_tsv[(sv - 1) as usize][0];
            let ts = ts_by_key.get(sk).copied().unwrap_or(0);
            let uuid = uuid_by_key.get(sk).cloned().unwrap_or_default();
            println!("  [{:2}] ts={} uuid={} key=`{}`", i, ts, uuid, sk);
        }
        break;
    }
}
