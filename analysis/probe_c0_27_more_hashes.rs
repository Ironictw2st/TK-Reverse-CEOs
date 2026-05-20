use ccd_reverse;

// MurmurHash3 x86 32-bit
fn murmur3_32(s: &str, seed: u32) -> u32 {
    let data = s.as_bytes();
    let nblocks = data.len() / 4;
    let mut h1 = seed;
    let c1: u32 = 0xcc9e2d51;
    let c2: u32 = 0x1b873593;
    for i in 0..nblocks {
        let k1 = u32::from_le_bytes([data[i*4], data[i*4+1], data[i*4+2], data[i*4+3]]);
        let mut k1 = k1.wrapping_mul(c1);
        k1 = k1.rotate_left(15).wrapping_mul(c2);
        h1 ^= k1;
        h1 = h1.rotate_left(13).wrapping_mul(5).wrapping_add(0xe6546b64);
    }
    let mut k1: u32 = 0;
    let tail = nblocks * 4;
    if data.len() & 3 >= 3 { k1 ^= (data[tail+2] as u32) << 16; }
    if data.len() & 3 >= 2 { k1 ^= (data[tail+1] as u32) <<  8; }
    if data.len() & 3 >= 1 {
        k1 ^= data[tail] as u32;
        k1 = k1.wrapping_mul(c1).rotate_left(15).wrapping_mul(c2);
        h1 ^= k1;
    }
    h1 ^= data.len() as u32;
    h1 ^= h1 >> 16;
    h1 = h1.wrapping_mul(0x85ebca6b);
    h1 ^= h1 >> 13;
    h1 = h1.wrapping_mul(0xc2b2ae35);
    h1 ^= h1 >> 16;
    h1
}

// CRC32 (IEEE)
fn crc32_ieee(s: &str) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0u32;
        while i < 256 {
            let mut c = i;
            let mut j = 0;
            while j < 8 {
                c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
                j += 1;
            }
            t[i as usize] = c;
            i += 1;
        }
        t
    };
    let mut crc: u32 = 0xFFFFFFFF;
    for &b in s.as_bytes() {
        crc = TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

// Boost-style hash_combine starting from 0
fn boost_string_hash(s: &str) -> usize {
    let mut h: usize = 0;
    for &b in s.as_bytes() {
        h ^= (b as usize).wrapping_add(0x9e3779b9).wrapping_add(h << 6).wrapping_add(h >> 2);
    }
    h
}

// Simple sum-then-multiply — sometimes used as a quick hash
fn xor_byte_sum(s: &str) -> u32 {
    let mut h: u32 = 0;
    for &b in s.as_bytes() { h = h.wrapping_mul(31).wrapping_add(b as u32); }
    h
}

fn try_sort(name: &str, entries: &[(usize, &str)], hash_fn: &dyn Fn(&str) -> u64) {
    let expected: Vec<usize> = (0..entries.len()).collect();
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|&(_, k)| hash_fn(k));
    let order: Vec<usize> = sorted.iter().map(|&(i, _)| i).collect();
    if order == expected {
        println!("MATCH! hash={name} (unmodulated)");
        return;
    }
    for cap in [31u64, 32, 37, 41, 43, 47, 53, 59, 61, 64, 67, 71, 73, 79, 83, 89, 97, 101, 103, 107, 109, 113, 127, 128] {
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
        for seed in [0u32, 1, 42, 0xdeadbeef] {
            try_sort(&format!("murmur3_32 seed=0x{seed:x}"), &entries, &|s| murmur3_32(s, seed) as u64);
        }
        try_sort("crc32-ieee",      &entries, &|s| crc32_ieee(s) as u64);
        try_sort("boost_string",    &entries, &|s| boost_string_hash(s) as u64);
        try_sort("xor_byte_sum",    &entries, &|s| xor_byte_sum(s) as u64);
        println!("Done.");
        break;
    }
}
