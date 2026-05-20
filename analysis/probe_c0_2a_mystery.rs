// Scan all c0_2a rows and find any that have something OTHER than the
// `<bool> 07 00 00 <bool> <bool>` mystery pattern in the middle.
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let s = parsed.populate_by_table_idx(0x2a).unwrap();
    let mut i = s.records_offset;
    let end = s.records_offset + s.block_size;
    let mut idx = 0;

    // Bucket the 3-byte mystery values seen across all rows.
    use std::collections::HashMap;
    let mut mystery_buckets: HashMap<[u8;3], u32> = HashMap::new();
    let mut non_match_count = 0u32;

    while i < end {
        let row_start = i;
        let mut cur = i;
        let (opener_val, opener_bytes) = read_varint(&bytes, &mut cur);
        let length = opener_bytes + opener_val as usize;
        // Heuristic: scan body backwards to find the trailing pattern
        // `0f <u32> 4f 00 <byte> <byte> <byte>` which is rarity + empty
        // list + 3 trailing bools. The 6-byte block we want is just
        // before the rarity ref's `0f`.
        let row_end = row_start + length;
        // Find the last `0f` u32 ref before the trailing `4f 00 XX YY ZZ`.
        // Trailing 5 bytes = 4f 00 b1 b2 b3, so the rarity is at row_end-5-5 = row_end-10.
        let rarity_off = row_end - 10;
        if bytes[rarity_off] == 0x0f {
            // Mystery block is 6 bytes ending right before rarity_off.
            let mb_start = rarity_off - 6;
            let m3 = [bytes[mb_start+1], bytes[mb_start+2], bytes[mb_start+3]];
            *mystery_buckets.entry(m3).or_insert(0) += 1;
        } else {
            // Print a few non-matching rows to see what differs.
            non_match_count += 1;
            if non_match_count <= 5 {
                println!("non-matching row #{} at 0x{:08x}, len={}, last 20 bytes:",
                    idx, row_start, length);
                let start = row_end.saturating_sub(20);
                print!("  ");
                for b in &bytes[start..row_end] { print!("{:02x} ", b); }
                println!();
            }
        }
        i = row_end;
        idx += 1;
    }
    println!("total rows: {}", idx);
    println!("mystery 3-byte distribution:");
    let mut buckets: Vec<_> = mystery_buckets.iter().collect();
    buckets.sort_by_key(|(_, c)| std::cmp::Reverse(**c));
    for (b, c) in buckets.iter().take(10) {
        println!("  {:02x} {:02x} {:02x}: {} rows", b[0], b[1], b[2], c);
    }
}

fn read_varint(bytes: &[u8], i: &mut usize) -> (u64, usize) {
    let start = *i;
    let mut v: u64 = 0;
    loop {
        let b = bytes[*i];
        v = (v << 7) | (b & 0x7f) as u64;
        *i += 1;
        if (b & 0x80) == 0 { break; }
    }
    (v, *i - start)
}
