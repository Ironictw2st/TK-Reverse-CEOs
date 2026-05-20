// Walk the trailer super-sections and print structure.
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    for (i, ss) in parsed.super_sections.iter().enumerate() {
        println!("\n=== super-section {} at 0x{:08x}, type 0x{:02x}, block_size {} ===",
            i, ss.offset, ss.type_byte, ss.block_size);
        // Content starts after the 4-byte header.
        let content_start = ss.offset + 4;
        let content_end = content_start + ss.block_size;
        let mut cur = content_start;
        // Expect `c0 4b <varint blk_size> <varint row_count>`.
        assert_eq!(bytes[cur], 0xc0);
        assert_eq!(bytes[cur + 1], 0x4b);
        cur += 2;
        let (blk_size, _) = read_varint(&bytes, &mut cur);
        let (row_count, _) = read_varint(&bytes, &mut cur);
        println!("c0_4b: block_size={} row_count={} (content_end at 0x{:08x})",
            blk_size, row_count, content_end);
        // Walk outer rows.
        let outer_start = cur;
        let mut inner_total = 0u32;
        let mut row_sizes_summary: std::collections::HashMap<usize, u32> = Default::default();
        let mut inner_rc_dist: std::collections::HashMap<u64, u32> = Default::default();
        for ri in 0..row_count {
            let row_start = cur;
            let (opener_val, opener_bytes) = read_varint(&bytes, &mut cur);
            let length = opener_bytes + opener_val as usize;
            *row_sizes_summary.entry(length).or_insert(0) += 1;
            // After opener: `0f <u32 outer_slot> c0 4c <varint blk> <varint rc>`.
            // Skip 0f + u32.
            cur += 1 + 4;
            // c0 4c header
            assert_eq!(bytes[cur], 0xc0);
            assert_eq!(bytes[cur + 1], 0x4c);
            cur += 2;
            let (inner_blk, _) = read_varint(&bytes, &mut cur);
            let (inner_rc, _) = read_varint(&bytes, &mut cur);
            *inner_rc_dist.entry(inner_rc).or_insert(0) += 1;
            inner_total += inner_rc as u32;
            let outer_slot = u32::from_le_bytes(bytes[row_start + opener_bytes + 1..row_start + opener_bytes + 5].try_into().unwrap());
            // Dump the first 2 inner rows of each outer row to see their structure.
            print!("  row {}: at 0x{:08x}, len={} outer_slot=0x{:04x} inner_blk={} inner_rc={}",
                ri, row_start, length, outer_slot, inner_blk, inner_rc);
            println!();
            // Each inner row is 36 bytes: opener `23` + 7 fields (6 slots + 1 u32).
            for j in 0..inner_rc.min(2) {
                let inner_start = cur + j as usize * 36;
                print!("    inner {}: ", j);
                for k in 0..36 { print!("{:02x} ", bytes[inner_start + k]); }
                println!();
            }
            cur += inner_blk as usize;
            if cur > content_end {
                println!("  ERROR: row {} overruns content_end (cur=0x{:08x})", ri, cur);
                return;
            }
        }
        println!("  ... ({} outer rows total)", row_count);
        println!("inner row count distribution: {:?}", inner_rc_dist);
        println!("outer row size distribution: {:?}", row_sizes_summary);
        println!("total inner rows: {}", inner_total);
        println!("consumed: {} bytes (expected outer_blk {})", cur - outer_start, blk_size as usize - (cur - content_start - (cur - outer_start - 0)));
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
