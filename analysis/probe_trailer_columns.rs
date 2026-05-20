/// Quick exploration: decode the two trailer MANAGER_LOOKUP_SECTIONs,
/// resolve each item's 6 slots + group_slot to UTF-8 strings, and
/// print samples so we can figure out which slot maps to which TSV
/// column (campaign/faction/subculture/culture/agent/agent_subtype/
/// character_generation_template).
use anyhow::Result;
use ccd_reverse::{parse_bytes, decode_manager_lookup_section};

fn main() -> Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let slot_to_str = parsed.esf_tree.strings_utf8.clone();
    let templ_mgr_entity_to_key = build_entity_to_key(&parsed, 0x03);
    let equip_mgr_entity_to_key = build_entity_to_key(&parsed, 0x05);

    for (idx, ss) in parsed.super_sections.iter().enumerate() {
        println!("\n=== Super-section {} (offset 0x{:08x}, type 0x{:02x}) ===", idx, ss.offset, ss.type_byte);
        let mls = decode_manager_lookup_section(&bytes, ss)?;
        println!("  {} outer groups", mls.groups.len());

        let total_items: usize = mls.groups.iter().map(|g| g.items.len()).sum();
        println!("  {} total items", total_items);

        // Print first 3 groups, first 5 items each
        for (gi, group) in mls.groups.iter().take(3).enumerate() {
            let group_slot_str = slot_to_str.get(&(group.group_slot.0 as u32))
                .map(|s| s.as_str())
                .unwrap_or("<unresolved>");
            println!("  group[{}]: group_slot=0x{:04x} \"{}\"  items={}",
                gi, group.group_slot.0, group_slot_str, group.items.len());
            for (ii, item) in group.items.iter().take(5).enumerate() {
                let mgr_key = if idx == 0 {
                    templ_mgr_entity_to_key.get(&item.manager_entity_id)
                } else {
                    equip_mgr_entity_to_key.get(&item.manager_entity_id)
                };
                let resolved: Vec<&str> = item.slots.iter().map(|s| {
                    slot_to_str.get(&(s.0 as u32)).map(|s| s.as_str()).unwrap_or("<unresolved>")
                }).collect();
                println!("    item[{}] mgr_entity={} \"{}\"  slots={:?}",
                    ii, item.manager_entity_id,
                    mgr_key.map(|s| s.as_str()).unwrap_or("?"),
                    resolved);
            }
        }
    }
    Ok(())
}

fn build_entity_to_key(parsed: &ccd_reverse::Ccd, table_idx: u8) -> std::collections::HashMap<u32, String> {
    let mut m = std::collections::HashMap::new();
    if let Some(create) = parsed.create_by_table_idx(table_idx) {
        // Build reverse map of utf8 slot_index
        let slot_index = parsed.esf_tree.utf8_slot_index();
        for r in &create.records {
            // r.entity_id is the slot index; look up the string
            for (key, sid) in slot_index.iter() {
                if *sid == r.entity_id {
                    m.insert(r.entity_id, key.to_string());
                    break;
                }
            }
        }
    }
    m
}
