use ccd_reverse;

fn dotnet4_x86_string_hash(s: &str) -> i32 {
    let chars: Vec<u16> = s.encode_utf16().collect();
    let mut hash1: i32 = (5381i32 << 16) + 5381;
    let mut hash2: i32 = hash1;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i] as i32;
        hash1 = hash1.wrapping_shl(5).wrapping_add(hash1) ^ c;
        if i + 1 < chars.len() {
            let c2 = chars[i + 1] as i32;
            hash2 = hash2.wrapping_shl(5).wrapping_add(hash2) ^ c2;
        }
        i += 2;
    }
    hash1.wrapping_add(hash2.wrapping_mul(1566083941))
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
        println!("=== Binary order + hash ===");
        let mut data: Vec<(usize, i32, &str)> = row.spawners.iter().enumerate().map(|(i, &sid)| {
            let sv = parsed.tsv_row_for(0x0a, sid).unwrap();
            let sk: &str = &spawners_tsv[(sv - 1) as usize][0];
            (i, dotnet4_x86_string_hash(sk), sk)
        }).collect();
        for (i, h, k) in &data { println!("  bin[{:2}] hash=0x{:08x} (i32={:11}) key={}", i, *h as u32, h, k); }
        data.sort_by_key(|&(_, h, _)| h);
        println!("\nIf sorted by hash ASC:");
        for (binpos, h, k) in &data { println!("  bin_was[{:2}] hash=0x{:08x} key={}", binpos, *h as u32, k); }
        break;
    }
}
