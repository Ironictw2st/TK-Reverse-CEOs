// Find a c0_15 row by entity_id and print the full row hex.
fn main() {
    let target_entity: u32 = std::env::args().nth(1)
        .and_then(|s| s.parse().ok()).unwrap_or(44);
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let s = parsed.populate_by_table_idx(0x15).unwrap();
    let mut i = s.records_offset;
    let end = s.records_offset + s.block_size;
    while i < end {
        let row_start = i;
        let mut cur = i;
        let (opener_val, opener_bytes) = read_varint(&bytes, &mut cur);
        let length = opener_bytes + opener_val as usize;
        let entity = u32::from_le_bytes(bytes[cur + 1..cur + 5].try_into().unwrap());
        if entity == target_entity {
            println!("entity {} at 0x{:08x} length {}", entity, row_start, length);
            for (n, b) in bytes[row_start..row_start + length].iter().enumerate() {
                if n % 32 == 0 { print!("\n  {:04x}:", n); }
                print!(" {:02x}", b);
            }
            println!();
            return;
        }
        i = row_start + length;
    }
    println!("entity {} not found", target_entity);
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
