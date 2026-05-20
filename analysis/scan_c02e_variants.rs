// Scan c0_2e rows and report any variant in opener / body trailing pattern
use std::collections::HashMap;
fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let sec = parsed.populate_by_table_idx(0x2e).unwrap();
    let mut openers: HashMap<u8, usize> = HashMap::new();
    let mut i = sec.records_offset;
    let end = sec.records_offset + sec.block_size;
    while i < end {
        let opener = bytes[i];
        *openers.entry(opener).or_insert(0) += 1;
        if opener & 0x80 != 0 { eprintln!("multi-byte opener at 0x{:08x}", i); break; }
        let length = opener as usize + 1;
        i += length;
    }
    let mut v: Vec<_> = openers.into_iter().collect();
    v.sort();
    for (b, n) in v { println!("opener 0x{:02x} ({:>3}): {} rows", b, b, n); }
}
