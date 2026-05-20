// Probe c0_20 structure: walk each row's body and dump list sizes / sub-blocks.
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let target_section: u8 = std::env::args().nth(1)
        .and_then(|s| u8::from_str_radix(s.trim_start_matches("0x"), 16).ok())
        .unwrap_or(0x20);
    let s = parsed.populate_by_table_idx(target_section).unwrap();
    let mut i = s.records_offset;
    let end = s.records_offset + s.block_size;
    let mut idx = 0;
    while i < end {
        let row_start = i;
        let mut cur = i;
        let (opener_val, opener_bytes) = read_varint(&bytes, &mut cur);
        let length = opener_bytes + opener_val as usize;
        let entity = u32::from_le_bytes(bytes[cur + 1..cur + 5].try_into().unwrap());
        cur += 5;
        let wrap = (bytes[cur], bytes[cur + 1]);
        cur += 2;
        let (body_len, _) = read_varint(&bytes, &mut cur);
        let _ = body_len;
        let body_start = cur;
        let body_end = body_start + body_len as usize;
        // Walk body, recognizing simple patterns.
        print!("row {} entity={} len={} body_len={} wrap={:02x} {:02x} | ",
            idx, entity, length, body_len, wrap.0, wrap.1);
        let mut j = body_start;
        let mut step = 0;
        while j < body_end && step < 20 {
            match bytes[j] {
                0x14 | 0x15 => { print!("enum:{:02x} ", bytes[j]); j += 1; }
                0x12 | 0x13 => { print!("bool:{:02x} ", bytes[j]); j += 1; }
                0x4f => {
                    let mut k = j + 1;
                    let (cb, _) = read_varint(&bytes, &mut k);
                    let n = cb as usize / 4;
                    print!("list[{}] ", n);
                    j = k + cb as usize;
                }
                0x80 => {
                    let m = bytes[j + 1];
                    let mut k = j + 2;
                    let (bl, _) = read_varint(&bytes, &mut k);
                    print!("80_{:02x}[{}] ", m, bl);
                    j = k + bl as usize;
                }
                0xc0 => {
                    let m = bytes[j + 1];
                    let mut k = j + 2;
                    let (bl, _) = read_varint(&bytes, &mut k);
                    let (rc, _) = read_varint(&bytes, &mut k);
                    print!("c0_{:02x}[{}/{}] ", m, bl, rc);
                    j = k + bl as usize;
                }
                0x0f => { print!("0f:{:02x}{:02x}{:02x}{:02x} ", bytes[j+1], bytes[j+2], bytes[j+3], bytes[j+4]); j += 5; }
                other => { print!("??:{:02x} ", other); j += 1; }
            }
            step += 1;
        }
        if j < body_end { print!("..(+{} bytes)", body_end - j); }
        println!();
        i = row_start + length;
        idx += 1;
        // remove break — scan all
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
