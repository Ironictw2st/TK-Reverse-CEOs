fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    // Find strings matching "Common", "Exceptional", "Refined", "Unique".
    for word in ["Common", "Exceptional", "Refined", "Unique"] {
        let matches: Vec<u32> = parsed.string_pool.strings.iter()
            .filter(|s| s.value == word)
            .map(|s| s.slot_id).collect();
        println!("{:?} → slot(s) {:?}", word, matches);
    }
    // Decoded row data — let's see what slot each rarity row's rarity_name is.
    let section = parsed.populate_by_table_idx(0x48).unwrap();
    let rows = ccd_reverse::decode_ceo_rarity_populate(&bytes, section).unwrap();
    for r in &rows {
        let s = parsed.string_pool.get(r.rarity_name.0 as u32);
        println!("entity={} value={} rarity_name slot=0x{:04x} → {:?}",
            r.entity_id, r.rarity_value, r.rarity_name.0, s);
    }
}
