// Find the byte offset for a c0_2a row given a c0_09 TSV row val.
// Usage: cargo run --bin find_pop_row_2a -- <tsv_row>
fn main() {
    let target_val: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2757);
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let c09 = parsed.create_by_table_idx(0x09).unwrap();
    let target_entity = c09.records.iter()
        .find(|r| r.val == target_val)
        .map(|r| r.entity_id)
        .expect("c0_09 TSV row not found");
    println!("c0_09 val={} → entity_id={} (0x{:x})", target_val, target_entity, target_entity);

    let s = parsed.populate_by_table_idx(0x2a).unwrap();
    let mut i = s.records_offset;
    let end = s.records_offset + s.block_size;
    let mut idx = 0;
    while i < end {
        let row_start = i;
        let mut cur = i;
        let (opener_val, opener_bytes) = read_varint(&bytes, &mut cur);
        let length = opener_bytes + opener_val as usize;
        // After opener, the row layout is: 0f <u32 entity_id> ...
        let entity = u32::from_le_bytes(
            bytes[row_start + opener_bytes + 1..row_start + opener_bytes + 5]
                .try_into().unwrap(),
        );
        if entity == target_entity {
            println!("row #{} at 0x{:08x}, length {}", idx, row_start, length);
            print!("  ");
            for b in &bytes[row_start..row_start + length] { print!("{:02x} ", b); }
            println!();
            return;
        }
        i = row_start + length;
        idx += 1;
    }
    println!("not found in c0_2a");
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
