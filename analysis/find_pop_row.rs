// Find binary offset for the c0_24 row whose TSV row == args[1] (1-indexed).
fn main() {
    let target: u32 = std::env::args().nth(1).unwrap_or_else(|| "1".into()).parse().unwrap();
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let sec = parsed.populate_by_table_idx(0x24).unwrap();
    let create = parsed.create_by_table_idx(0x07).unwrap();
    let target_entity = create.records.iter().find(|r| r.val == target).map(|r| r.entity_id);
    eprintln!("Looking for entity {:?} (TSV row {})", target_entity, target);

    // Walk the section linearly looking for any record whose entity_id matches.
    let mut i = sec.records_offset;
    let end = sec.records_offset + sec.block_size;
    let mut pos = 1u32;
    while i < end {
        let opener = bytes[i];
        if opener & 0x80 != 0 { eprintln!("multi-byte opener at 0x{:08x}", i); break; }
        let length = opener as usize + 1;
        let entity = u32::from_le_bytes(bytes[i+2..i+6].try_into().unwrap());
        if Some(entity) == target_entity {
            print!("0x{:08x} pos={} len={} bytes=", i, pos, length);
            for b in &bytes[i..i+length] { print!("{:02x} ", b); }
            println!();
        }
        i += length;
        pos += 1;
    }
}
