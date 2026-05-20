// Probe c0_1c rows: extract row length and inner c0_1e row count for each.
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let s = parsed.populate_by_table_idx(0x1c).unwrap();
    let mut i = s.records_offset;
    let end = s.records_offset + s.block_size;
    let mut idx = 0;
    let mut min_len = usize::MAX;
    let mut max_len = 0;
    use std::collections::HashMap;
    let mut inner_rc_dist: HashMap<u64, u32> = HashMap::new();
    while i < end {
        let row_start = i;
        let mut cur = i;
        let (opener_val, opener_bytes) = read_varint(&bytes, &mut cur);
        let length = opener_bytes + opener_val as usize;
        // 0f <u32 entity_id> 84 1d <varint body_len>
        let entity = u32::from_le_bytes(bytes[cur + 1..cur + 5].try_into().unwrap());
        cur += 5;
        if bytes[cur] != 0x84 || bytes[cur + 1] != 0x1d {
            println!("row {} at 0x{:08x}: unexpected wrapper {:02x} {:02x}", idx, row_start, bytes[cur], bytes[cur + 1]);
        }
        cur += 2;
        let (body_len, _) = read_varint(&bytes, &mut cur);
        // body should start with `c0 1e <varint blk_size> <varint row_count>`
        if bytes[cur] != 0xc0 || bytes[cur + 1] != 0x1e {
            println!("row {} at 0x{:08x}: body doesn't start with c0 1e: {:02x} {:02x}", idx, row_start, bytes[cur], bytes[cur + 1]);
        }
        let mut c1 = cur + 2;
        let (inner_blk_size, _) = read_varint(&bytes, &mut c1);
        let (inner_rc, _) = read_varint(&bytes, &mut c1);
        *inner_rc_dist.entry(inner_rc).or_insert(0) += 1;
        if idx < 3 {
            println!("row {} at 0x{:08x}: entity={} len={} body_len={} inner_blk_size={} inner_rc={}",
                idx, row_start, entity, length, body_len, inner_blk_size, inner_rc);
        }
        min_len = min_len.min(length);
        max_len = max_len.max(length);
        i = row_start + length;
        idx += 1;
    }
    println!("\ntotal rows: {}", idx);
    println!("length range: {} .. {}", min_len, max_len);
    println!("\ninner c0_1e row_count distribution:");
    let mut dist: Vec<_> = inner_rc_dist.iter().collect();
    dist.sort_by_key(|(k, _)| **k);
    for (k, v) in dist { println!("  rc={}: {} rows", k, v); }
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
