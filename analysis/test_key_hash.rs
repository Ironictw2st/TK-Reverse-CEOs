// Test whether the CEO_CATEGORY opcode block's per-row scalar value is the
// rank of a hash of the row key.
//
// Expected permutation (idx → value), extracted with `dump_opcodes` from the
// 30-record `c0 02` block:
//
//   idx:  1  2  3  4  5  6  7  8  9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30
//   val: 14  5  8  1 24  9 13 15 30  3 18 29 10  7 20  2 16 19 21 25 12  4 22 26 27 28 11 23  6 17
//
// (NULL records encode value 1; idx=4 is the NULL.)
//
// idx corresponds to TSV row order (the TSV is alphabetically sorted by key).
// So for each TSV row at position `idx`, the opcode emits `val` — a 1-based
// rank among the 30 rows. If `val` is the rank of `hash(key)`, we should be
// able to find a hash function `h` such that sorting the 30 keys by `h(key)`
// reproduces this rank assignment.
//
// Candidates tried below: DJB2, sdbm, FNV-1a 32-bit/64-bit, byte sum,
// Total War's "format hash" (used in pack files: case-folded, mul by 31 + c),
// raw bytewise lexicographic compare. Each prints "MATCH" or the mismatched
// positions.

use std::fs;
use std::path::PathBuf;

const EXPECTED: [u8; 30] = [
    14, 5, 8, 1, 24, 9, 13, 15, 30, 3, 18, 29, 10, 7, 20, 2, 16, 19, 21, 25, 12, 4, 22, 26, 27, 28,
    11, 23, 6, 17,
];

fn read_keys() -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("reference/ceo_db/ceo_categories_tables/data__.tsv");
    let s = fs::read_to_string(&path).expect("read tsv");
    s.lines()
        .skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').next().unwrap().to_string())
        .collect()
}

// --- candidate hash functions ---

fn djb2(s: &str) -> u64 {
    let mut h: u64 = 5381;
    for b in s.bytes() {
        h = h.wrapping_mul(33).wrapping_add(b as u64);
    }
    h
}

fn djb2_xor(s: &str) -> u64 {
    let mut h: u64 = 5381;
    for b in s.bytes() {
        h = h.wrapping_mul(33) ^ (b as u64);
    }
    h
}

fn sdbm(s: &str) -> u64 {
    let mut h: u64 = 0;
    for b in s.bytes() {
        h = (b as u64)
            .wrapping_add(h.wrapping_shl(6))
            .wrapping_add(h.wrapping_shl(16))
            .wrapping_sub(h);
    }
    h
}

fn fnv1a_32(s: &str) -> u64 {
    let mut h: u32 = 0x811c9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h as u64
}

fn fnv1a_64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

// Total War pack-file string hash. The common variant case-folds to lowercase
// and uses `h = (h * 31) ^ c` (Java-string-hash-ish).
fn tw_pack_hash(s: &str) -> u64 {
    let mut h: u32 = 0;
    for b in s.bytes() {
        let c = if (b'A'..=b'Z').contains(&b) {
            b + 32
        } else {
            b
        };
        h = h.wrapping_mul(31).wrapping_add(c as u32);
    }
    h as u64
}

// Variant: java-style with XOR
fn tw_pack_hash_xor(s: &str) -> u64 {
    let mut h: u32 = 0;
    for b in s.bytes() {
        let c = if (b'A'..=b'Z').contains(&b) {
            b + 32
        } else {
            b
        };
        h = h.wrapping_mul(31) ^ (c as u32);
    }
    h as u64
}

fn byte_sum(s: &str) -> u64 {
    s.bytes().map(|b| b as u64).sum()
}

fn length(s: &str) -> u64 {
    s.len() as u64
}

// --- comparison harness ---

fn rank_by<F: Fn(&str) -> u64>(keys: &[String], h: F) -> Vec<u8> {
    let mut indexed: Vec<(usize, u64, &String)> =
        keys.iter().enumerate().map(|(i, k)| (i, h(k), k)).collect();
    indexed.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(b.2)));
    let mut rank_of = vec![0u8; keys.len()];
    for (rank0, (orig_idx, _, _)) in indexed.iter().enumerate() {
        rank_of[*orig_idx] = (rank0 + 1) as u8;
    }
    rank_of
}

fn rank_lex(keys: &[String]) -> Vec<u8> {
    let mut idx: Vec<usize> = (0..keys.len()).collect();
    idx.sort_by(|&a, &b| keys[a].as_bytes().cmp(keys[b].as_bytes()));
    let mut rank_of = vec![0u8; keys.len()];
    for (rank0, orig) in idx.iter().enumerate() {
        rank_of[*orig] = (rank0 + 1) as u8;
    }
    rank_of
}

fn try_candidate(name: &str, ranks: &[u8]) {
    if ranks == EXPECTED {
        println!("    ✅ MATCH:  {}", name);
        return;
    }
    let mut mism = vec![];
    for (i, (got, want)) in ranks.iter().zip(EXPECTED.iter()).enumerate() {
        if got != want {
            mism.push((i + 1, *got, *want));
        }
    }
    println!(
        "    ❌ {:<24}  {} of 30 positions mismatch  (first: idx={} got={} want={})",
        name,
        mism.len(),
        mism[0].0,
        mism[0].1,
        mism[0].2
    );
}

fn main() {
    let keys = read_keys();
    assert_eq!(keys.len(), 30, "expected 30 ceo_categories keys");
    println!("Loaded {} keys.", keys.len());
    println!("\n=== Hash candidates (rank by hash value, ascending) ===");
    try_candidate("DJB2 (mul+add)", &rank_by(&keys, djb2));
    try_candidate("DJB2 (mul+xor)", &rank_by(&keys, djb2_xor));
    try_candidate("sdbm", &rank_by(&keys, sdbm));
    try_candidate("FNV-1a 32-bit", &rank_by(&keys, fnv1a_32));
    try_candidate("FNV-1a 64-bit", &rank_by(&keys, fnv1a_64));
    try_candidate("TW pack (mul31+add, lowercase)", &rank_by(&keys, tw_pack_hash));
    try_candidate("TW pack (mul31+xor, lowercase)", &rank_by(&keys, tw_pack_hash_xor));
    try_candidate("byte sum", &rank_by(&keys, byte_sum));
    try_candidate("length", &rank_by(&keys, length));

    // Hashes of the localization key form (ceo_categories_title_<key>) instead
    // of the bare key — that string is also in the .ccd post-pool.
    let loc_keys: Vec<String> = keys.iter()
        .map(|k| format!("ceo_categories_title_{}", k))
        .collect();
    println!("\n=== Hash candidates applied to loc-key form ===");
    try_candidate("DJB2 of loc-key", &rank_by(&loc_keys, djb2));
    try_candidate("FNV-1a 32 of loc-key", &rank_by(&loc_keys, fnv1a_32));
    try_candidate("TW pack of loc-key", &rank_by(&loc_keys, tw_pack_hash));

    // The bare-key u32 prefix and loc-key u32 prefix observed in the post-pool,
    // indexed by TSV row order (1..30 → entry 0..29).
    let bare_prefix: [u32; 30] = [
        10456, 7998, 9972, 16306, 14278, 15965, 16446, 9496, 4022, 18512,
        3001, 19752, 11975, 6581, 14140, 7024, 16300, 14592, 16858, 9246,
        15975, 17246, 10121, 6789, 15498, 229, 6161, 523, 2191, 3906,
    ];
    let loc_prefix: [u32; 30] = [
        6895, 16270, 13443, 13132, 4847, 889, 2467, 7736, 1028, 212,
        3117, 12139, 1537, 9963, 7084, 10293, 1896, 6037, 5574, 17680,
        2675, 6424, 10248, 2429, 19332, 1728, 18927, 3946, 3722, 9139,
    ];
    let loc_offset: [u64; 30] = [
        0x003ac154, 0x0030e9fd, 0x003d0b36, 0x003265e5, 0x003bac6d, 0x003df38e,
        0x0037c21c, 0x0034251d, 0x0033a507, 0x0032fabc, 0x003edcfa, 0x003caa53,
        0x00353375, 0x003cd5a0, 0x003a4941, 0x003e6d04, 0x003ff15c, 0x002dab2c,
        0x00301341, 0x002dcd44, 0x003c44f4, 0x0032cab9, 0x00349e23, 0x003547fb,
        0x00399456, 0x003915bc, 0x002e0c27, 0x0034aef9, 0x0034f85c, 0x0040b7ca,
    ];
    let bare_offset: [u64; 30] = [
        0x0037b8aa, 0x003b3f7e, 0x0037738b, 0x00380092, 0x0038b342, 0x003fea47,
        0x003b7084, 0x00370e5f, 0x003c10ec, 0x0032be5c, 0x003637e5, 0x002fbba7,
        0x003ccb48, 0x003010ed, 0x002e4b40, 0x003c0e9b, 0x0033b4d8, 0x003e7571,
        0x002f2d4e, 0x002fe872, 0x0038ed98, 0x002f2780, 0x003eb3e4, 0x0033a863,
        0x0033e8a6, 0x0031d70d, 0x00357139, 0x003ddd53, 0x003c9b94, 0x0034beab,
    ];

    fn rank_u32(values: &[u32]) -> Vec<u8> {
        let mut idx: Vec<usize> = (0..values.len()).collect();
        idx.sort_by_key(|&i| values[i]);
        let mut rank_of = vec![0u8; values.len()];
        for (rank0, orig) in idx.iter().enumerate() {
            rank_of[*orig] = (rank0 + 1) as u8;
        }
        rank_of
    }
    fn rank_u64(values: &[u64]) -> Vec<u8> {
        let mut idx: Vec<usize> = (0..values.len()).collect();
        idx.sort_by_key(|&i| values[i]);
        let mut rank_of = vec![0u8; values.len()];
        for (rank0, orig) in idx.iter().enumerate() {
            rank_of[*orig] = (rank0 + 1) as u8;
        }
        rank_of
    }

    println!("\n=== Post-pool-derived orderings ===");
    try_candidate("bare-key u32 prefix asc", &rank_u32(&bare_prefix));
    try_candidate("loc-key  u32 prefix asc", &rank_u32(&loc_prefix));
    try_candidate("loc-key  offset    asc", &rank_u64(&loc_offset));
    try_candidate("bare-key offset    asc", &rank_u64(&bare_offset));

    println!("\n=== Other ordering candidates ===");
    try_candidate("lexicographic (memcmp)", &rank_lex(&keys));

    // Reverse-lex
    let mut idx: Vec<usize> = (0..keys.len()).collect();
    idx.sort_by(|&a, &b| keys[b].as_bytes().cmp(keys[a].as_bytes()));
    let mut rev = vec![0u8; keys.len()];
    for (rank0, orig) in idx.iter().enumerate() {
        rev[*orig] = (rank0 + 1) as u8;
    }
    try_candidate("reverse lexicographic", &rev);

    // For documentation: also dump the expected rank-1 and rank-30 keys.
    println!("\nFor reference:");
    let rank1 = EXPECTED.iter().position(|&v| v == 1).unwrap();
    let rank30 = EXPECTED.iter().position(|&v| v == 30).unwrap();
    println!("  rank 1  (smallest):  TSV row {}  =  {}", rank1 + 1, keys[rank1]);
    println!("  rank 30 (largest):   TSV row {}  =  {}", rank30 + 1, keys[rank30]);
}
