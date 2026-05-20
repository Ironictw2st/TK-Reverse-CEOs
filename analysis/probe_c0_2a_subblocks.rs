// Probe c0_2a rows for non-empty c0_2d sub-blocks. If found, dump.
use std::convert::TryInto;
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let s = parsed.populate_by_table_idx(0x2a).unwrap();
    let mut i = s.records_offset;
    let end = s.records_offset + s.block_size;
    let mut idx = 0;
    let mut non_empty_first = 0;
    let mut non_empty_second = 0;
    while i < end {
        let row_start = i;
        let mut cur = i;
        let (opener_val, opener_bytes) = read_varint(&bytes, &mut cur);
        let length = opener_bytes + opener_val as usize;
        // After opener: 0f <u32 entity_id> 8e 2b <varint body_len>
        let body_len_start = row_start + opener_bytes + 1 + 4 + 2;
        let mut bli = body_len_start;
        let (body_len, _) = read_varint(&bytes, &mut bli);
        let body_start = bli;
        // Scan body for sub-block markers `80 2c <varint body_len>`.
        // For our purposes, find the first two `80 2c` and check sizes.
        let mut sb_count = 0;
        let mut j = body_start;
        let body_end = body_start + body_len as usize;
        while j + 3 < body_end && sb_count < 2 {
            if bytes[j] == 0x80 && bytes[j+1] == 0x2c {
                let mut bvj = j + 2;
                let (sb_body_len, _) = read_varint(&bytes, &mut bvj);
                if sb_body_len != 4 {
                    if sb_count == 0 { non_empty_first += 1; }
                    if sb_count == 1 { non_empty_second += 1; }
                    if non_empty_first + non_empty_second < 5 {
                        println!("row #{} at 0x{:08x} sub-block #{} body_len={}", idx, row_start, sb_count, sb_body_len);
                        let dump_end = (bvj + sb_body_len as usize).min(bytes.len());
                        print!("  sub-block bytes: ");
                        for b in &bytes[j..dump_end] { print!("{:02x} ", b); }
                        println!();
                    }
                }
                j = bvj + sb_body_len as usize;
                sb_count += 1;
            } else {
                j += 1;
            }
        }
        i = row_start + length;
        idx += 1;
    }
    println!("non_empty_first={}, non_empty_second={} (out of {} rows)", non_empty_first, non_empty_second, idx);
    let _ = bytes; // silence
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
