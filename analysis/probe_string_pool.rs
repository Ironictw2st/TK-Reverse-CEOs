// Walk the string pool and report structure: meta_count, marker pool entries,
// then string region entries.
fn main() {
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    const POOL_START: usize = 0x002d8967;

    let meta_count = u16::from_le_bytes([bytes[POOL_START], bytes[POOL_START + 1]]) as usize;
    println!("meta_count: {} (at 0x{:08x})", meta_count, POOL_START);

    let mut i = POOL_START + 2;
    println!("\n=== marker pool (first 5 + last 3) ===");
    let mut marker_pool_strings = Vec::new();
    for idx in 0..meta_count {
        let len = u16::from_le_bytes([bytes[i], bytes[i + 1]]) as usize;
        i += 2;
        let s = std::str::from_utf8(&bytes[i..i + len]).unwrap().to_owned();
        if idx < 5 || idx >= meta_count - 3 {
            println!("  [{}] @ 0x{:08x}  len={}  `{}`", idx, i - 2, len, s);
        }
        marker_pool_strings.push(s);
        i += len;
    }

    println!("\n=== after marker pool (4 bytes): {:02x} {:02x} {:02x} {:02x}",
        bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]);
    i += 4;

    println!("\n=== string region (first 5) ===");
    let mut count = 0;
    let mut min_slot = u32::MAX;
    let mut max_slot = 0u32;
    let mut slot_8754 = None;
    let mut slot_7096 = None;
    while i + 6 < bytes.len() {
        let slot_id = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        let len = u16::from_le_bytes([bytes[i + 4], bytes[i + 5]]) as usize;
        if i + 6 + len > bytes.len() {
            println!("\n!! struct break at 0x{:08x}: slot=0x{:08x} len={} overruns file", i, slot_id, len);
            // Dump next 32 bytes for context
            print!("  context: ");
            let end = (i + 32).min(bytes.len());
            for b in &bytes[i..end] { print!("{:02x} ", b); }
            println!();
            break;
        }
        // Pool strings are Latin-1, not UTF-8 (e.g. slot 0x2389 contains
        // `..._lü_you_ironic` where `ü` is the single byte 0xFC).
        let s: String = bytes[i + 6..i + 6 + len].iter().map(|&b| b as char).collect();
        if slot_id == 8754 { slot_8754 = Some(s.clone()); }
        if slot_id == 7096 { slot_7096 = Some(s.clone()); }
        if count < 5 {
            println!("  slot=0x{:08x}({}) @ 0x{:08x}  len={}  `{}`", slot_id, slot_id, i, len, s);
        }
        min_slot = min_slot.min(slot_id);
        max_slot = max_slot.max(slot_id);
        i += 6 + len;
        count += 1;
    }
    println!("\nstring region: {} entries decoded, slot range {} .. {}", count, min_slot, max_slot);
    println!("slot 8754 (entity for c0_3a row 1): {:?}", slot_8754);
    println!("slot 7096 (entity for c0_45 row 1): {:?}", slot_7096);
    println!("walker ended at file offset: 0x{:08x} (file end 0x{:08x})", i, bytes.len());
}
