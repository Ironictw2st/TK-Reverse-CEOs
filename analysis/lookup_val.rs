fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    for entity in [45u32, 47, 48] {
        for s in &parsed.create_sections {
            for r in &s.records {
                if r.entity_id == entity {
                    println!("entity {} → c0_{:02x} val={}", entity, s.table_idx, r.val);
                }
            }
        }
    }
}
