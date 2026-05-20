fn main() -> anyhow::Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let parsed = ccd_reverse::parse_bytes(&bytes)?;
    let rec = parsed.populate_record("CEO_THRESHOLD_TABLE_POPULATE").unwrap();
    // First few groups: print the THRESHOLD_NODES_DATA_SECTION structure
    for (i, group) in rec.children.iter().take(3).enumerate() {
        println!("=== c0_32 group {} ===", i);
        if let ccd_reverse::esf::NodeType::Record(inner) = &group[1] {
            let g = &inner.children[0];
            println!("  inner group has {} children", g.len());
            if let ccd_reverse::esf::NodeType::Record(sub) = &g[6] {
                println!("  THRESHOLD_NODES_DATA_SECTION: {} groups", sub.children.len());
                for (gi, grp) in sub.children.iter().take(2).enumerate() {
                    println!("    group[{}]: {} children", gi, grp.len());
                    for (ci, child) in grp.iter().enumerate() {
                        println!("      child[{}]: {:?}", ci, child);
                    }
                }
            }
        }
    }
    Ok(())
}
