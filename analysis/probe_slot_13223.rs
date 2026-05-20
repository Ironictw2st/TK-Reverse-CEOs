// Search for every occurrence of the 4-byte sequence `a7 33 00 00`
// (slot_id 13223 in the in-row `<u16 slot> 00 00` format) in the file.
fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let needle = [0xa7, 0x33, 0x00, 0x00];
    let mut hits = vec![];
    for i in 0..=bytes.len() - 4 {
        if bytes[i..i+4] == needle {
            hits.push(i);
        }
    }
    println!("`a7 33 00 00` (slot_id 13223 in-row form) appears {} times", hits.len());
    for h in hits.iter().take(20) {
        // Print 32 bytes of context.
        let start = h.saturating_sub(8);
        let end = (h + 16).min(bytes.len());
        print!("  0x{:08x}: ", h);
        for b in &bytes[start..end] { print!("{:02x} ", b); }
        println!();
    }
    if hits.len() > 20 { println!("  ... and {} more", hits.len() - 20); }
}
