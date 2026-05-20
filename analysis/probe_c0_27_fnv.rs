use ccd_reverse;

fn msvc_fnv1a_64(s: &str) -> u64 {
    let mut hash: u64 = 14695981039346656037;
    for &b in s.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    hash
}

fn djbx33a(s: &str) -> u32 {
    let mut hash: u32 = 5381;
    for &b in s.as_bytes() {
        hash = hash.wrapping_mul(33) ^ (b as u32);
    }
    hash
}

fn java_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for c in s.chars() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h
}

fn try_sort(name: &str, entries: &[(usize, &str)], hash_fn: &dyn Fn(&str) -> u64) {
    let expected: Vec<usize> = (0..entries.len()).collect();
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|&(_, k)| hash_fn(k));
    let order: Vec<usize> = sorted.iter().map(|&(i, _)| i).collect();
    if order == expected {
        println!("MATCH! hash={name} (unmodulated, ascending)");
        return;
    }
    for cap in [31u64, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73, 79, 83, 89, 97, 101] {
        let mut sorted = entries.to_vec();
        sorted.sort_by_key(|&(i, k)| (hash_fn(k) % cap, i));
        let order: Vec<usize> = sorted.iter().map(|&(i, _)| i).collect();
        if order == expected {
            println!("MATCH! hash={name} cap={cap}");
            return;
        }
    }
}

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
        let entries: Vec<(usize, &str)> = row.spawners.iter().enumerate().map(|(i, &sid)| {
            let sv = parsed.tsv_row_for(0x0a, sid).unwrap();
            let sk: &str = &spawners_tsv[(sv - 1) as usize][0];
            (i, sk)
        }).collect();
        try_sort("fnv1a-64", &entries, &|s| msvc_fnv1a_64(s));
        try_sort("djbx33a",  &entries, &|s| djbx33a(s) as u64);
        try_sort("java",     &entries, &|s| java_hash(s) as u32 as u64);
        println!("Done. (No 'MATCH!' line above means none of the tested hashes match.)");
        break;
    }
}
