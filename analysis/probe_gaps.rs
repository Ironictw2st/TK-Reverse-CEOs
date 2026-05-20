fn main() {
    let bytes = std::fs::read(r"Z:\TKCeo\reference\ceo_data.ccd").unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let max_slot = parsed.string_pool.strings.iter().map(|s| s.slot_id).max().unwrap();
    let mut seen = vec![false; (max_slot + 1) as usize];
    for s in &parsed.string_pool.strings {
        seen[s.slot_id as usize] = true;
    }
    let missing: Vec<u32> = (0..=max_slot).filter(|&i| !seen[i as usize]).collect();
    println!("max_slot={}, entries={}, slots-missing-from-0..=max={}",
        max_slot, parsed.string_pool.strings.len(), missing.len());
    if !missing.is_empty() && missing.len() < 20 {
        println!("missing slots: {:?}", missing);
    }
}
