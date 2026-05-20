/// Probe c0_1c PERMISSIONS_DATA_SECTION → LOCATION_PERMISSIONS_BLOCK
/// structure to figure out the ceo_permissions_groups_tables emit.
use anyhow::Result;
use ccd_reverse::{parse_bytes, esf};

fn bit_positions(arr: &[u64]) -> Vec<u32> {
    let mut bits = Vec::new();
    for (i, w) in arr.iter().enumerate() {
        for b in 0..64 {
            if (w >> b) & 1 != 0 {
                bits.push((i as u32) * 64 + b);
            }
        }
    }
    bits
}

fn main() -> Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    // Build CEO_GROUP entity_id -> key map
    let groups_create = parsed.create_by_table_idx(0x08).unwrap();
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let mut group_id_to_key: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    for r in &groups_create.records {
        for (key, sid) in slot_index.iter() {
            if *sid == r.entity_id {
                group_id_to_key.insert(r.val, (*key).to_string());  // val = compile-order id
                break;
            }
        }
    }
    println!("Built {} group_id->key mappings (sample: val 1212 -> {:?})",
        group_id_to_key.len(),
        group_id_to_key.get(&1212));
    let rec = parsed.populate_record("PERMISSIONS_TABLE_POPULATE").unwrap();
    let pool = &parsed.esf_tree.strings_utf8;
    println!("PERMISSIONS_TABLE_POPULATE has {} children", rec.children.len());
    for (i, group) in rec.children.iter().take(3).enumerate() {
        println!("\n--- row {} ---", i);
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            _ => "?",
        };
        println!("key: {}", key);
        if let esf::NodeType::Record(data_section) = &group[1] {
            println!("data_section name={} groups={}", data_section.name, data_section.children.len());
            let dg = &data_section.children[0];
            println!("  data_group has {} children", dg.len());
            if let esf::NodeType::Record(lpb) = &dg[0] {
                println!("  LOCATION_PERMISSIONS_BLOCK name={} groups={}", lpb.name, lpb.children.len());
                for (gi, grp) in lpb.children.iter().take(5).enumerate() {
                    println!("    group[{}]: {} children", gi, grp.len());
                    for (ci, child) in grp.iter().enumerate() {
                        match child {
                            esf::NodeType::U32(v) => println!("      [{}] U32 value={} opt={}", ci, v.value, v.optimized),
                            esf::NodeType::Bool(b) => println!("      [{}] Bool {} opt={}", ci, b.value, b.optimized),
                            esf::NodeType::Ascii(s) => println!("      [{}] Ascii {:?}", ci, s),
                            esf::NodeType::Record(r) => {
                                println!("      [{}] Record name={} groups={}", ci, r.name, r.children.len());
                                // Drill one more level
                                if r.children.len() > 0 {
                                    for (gj, ggrp) in r.children.iter().take(3).enumerate() {
                                        println!("        sub-group[{}]: {} children", gj, ggrp.len());
                                        for (cj, sub) in ggrp.iter().enumerate() {
                                            match sub {
                                                esf::NodeType::U32(v) => println!("          [{}] U32 value={} (slot?: {:?})", cj, v.value, pool.get(&v.value)),
                                                esf::NodeType::Bool(b) => println!("          [{}] Bool {}", cj, b.value),
                                                esf::NodeType::Ascii(s) => println!("          [{}] Ascii {:?}", cj, s),
                                                esf::NodeType::U64Array(arr) => {
                                                    let bits = bit_positions(arr);
                                                    if !bits.is_empty() {
                                                        let resolved: Vec<String> = bits.iter().map(|b|
                                                            format!("bit{}={:?}", b, group_id_to_key.get(b))
                                                        ).collect();
                                                        println!("          [{}] U64Array bits: {:?}", cj, resolved);
                                                    }
                                                }
                                                other => println!("          [{}] {:?}", cj, other),
                                            }
                                        }
                                    }
                                }
                            },
                            other => println!("      [{}] {:?}", ci, other),
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
