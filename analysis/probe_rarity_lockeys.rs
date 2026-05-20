fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    for name in ["common", "exceptional", "refined", "unique"] {
        let locked = format!("ceo_rarities_rarity_name_{}", name);
        let hits: Vec<u32> = parsed.string_pool.strings.iter()
            .filter(|s| s.value == locked)
            .map(|s| s.slot_id)
            .collect();
        println!("{:?} → slot(s) {:?}", locked, hits);
    }
}
