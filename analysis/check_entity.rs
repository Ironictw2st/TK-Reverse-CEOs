// Check whether a given entity_id appears in any CREATE section.
// Usage: cargo run --release --bin check_entity -- <decimal_entity>

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_else(|| "10807".into());
    let target: u32 = if let Some(hex) = arg.strip_prefix("0x") {
        u32::from_str_radix(hex, 16).unwrap()
    } else {
        arg.parse().unwrap()
    };
    let path = r"Z:\TKCeo\reference\ceo_data.ccd";
    let bytes = std::fs::read(path).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).unwrap();
    let mut hits = 0;
    for s in &parsed.create_sections {
        for r in &s.records {
            if r.entity_id == target {
                println!(
                    "entity {} (0x{:x}) found in c0_{:02x} ({}) val={}",
                    target,
                    target,
                    s.table_idx,
                    ccd_reverse::create_tsv_dir(s.table_idx).unwrap_or("?"),
                    r.val
                );
                hits += 1;
            }
        }
    }
    println!("{} matches", hits);
}
