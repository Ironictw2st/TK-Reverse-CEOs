// Scan all c0_2a rows: count of non-empty `4f` list occurrences at each
// of the 3 list positions (can_equip_requirements / anti_ceo / set_bonus_ceos).
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let s = parsed.populate_by_table_idx(0x2a).unwrap();
    let mut i = s.records_offset;
    let end = s.records_offset + s.block_size;
    let mut idx = 0;
    let mut total_list_entries: [u32; 3] = [0; 3];
    let mut rows_with_nonempty: [u32; 3] = [0; 3];
    while i < end {
        let row_start = i;
        let mut cur = i;
        let (opener_val, opener_bytes) = read_varint(&bytes, &mut cur);
        let length = opener_bytes + opener_val as usize;
        // Walk body: find first 3 `4f` list openers.
        let body_len_start = row_start + opener_bytes + 1 + 4 + 2;
        let mut bli = body_len_start;
        let (body_len, _) = read_varint(&bytes, &mut bli);
        let body_start = bli;
        let body_end = body_start + body_len as usize;
        let mut j = body_start;
        let mut list_idx = 0;
        while j < body_end && list_idx < 3 {
            if bytes[j] == 0x4f {
                let mut bvj = j + 1;
                let (count_bytes, _) = read_varint(&bytes, &mut bvj);
                let n_entries = count_bytes as usize / 4;
                total_list_entries[list_idx] += n_entries as u32;
                if n_entries > 0 { rows_with_nonempty[list_idx] += 1; }
                j = bvj + count_bytes as usize;
                list_idx += 1;
            } else {
                j += 1;
            }
        }
        i = row_start + length;
        idx += 1;
    }
    println!("total rows: {}", idx);
    for k in 0..3 {
        println!("list #{}: {} non-empty rows, {} total entries", k + 1, rows_with_nonempty[k], total_list_entries[k]);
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
