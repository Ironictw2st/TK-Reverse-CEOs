/// Probe c0_1c LOCATION_PERMISSIONS_BLOCK bitfield → group mapping.
///
/// Strategy: cross-reference what the .ccd's bitmaps say against the
/// reference TSV. For each permission row in the reference TSV, we
/// know which group it links to. Find which bit position in the .ccd
/// corresponds to that group, then check if the bit position has any
/// systematic relationship to c0_08's entity_id, val, or slot.
use anyhow::Result;
use ccd_reverse::{parse_bytes, esf};
use std::collections::HashMap;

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
    let pool = &parsed.esf_tree.strings_utf8;

    // Build maps: c0_08 (CEO_GROUP) entity_id → key, and key → (val, entity_id).
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let groups_create = parsed.create_by_table_idx(0x08).unwrap();
    let mut group_key_to_meta: HashMap<String, (u32, u32)> = HashMap::new();   // key -> (val, entity_id)
    let mut group_eid_to_key: HashMap<u32, String> = HashMap::new();
    for r in &groups_create.records {
        for (key, sid) in slot_index.iter() {
            if *sid == r.entity_id {
                group_key_to_meta.insert((*key).to_string(), (r.val, r.entity_id));
                group_eid_to_key.insert(r.entity_id, (*key).to_string());
                break;
            }
        }
    }

    // Parse the reference ceo_permissions_groups_tables to get the
    // (permission_key, group_key, 4 bools) tuples we expect.
    let ref_tsv = std::fs::read_to_string("reference/ceo_db/ceo_permissions_groups_tables/data__.tsv")?;
    // Skip 2-line header.
    let mut perm_to_rows: HashMap<String, Vec<(String, bool, bool, bool, bool)>> = HashMap::new();
    for line in ref_tsv.lines().skip(2) {
        if line.trim().is_empty() { continue; }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 7 { continue; }
        let perm_key  = cols[1].to_string();
        let group_key = cols[2].to_string();
        let pge = cols[3] == "true";
        let pgd = cols[4] == "true";
        let sa  = cols[5] == "true";
        let si  = cols[6] == "true";
        perm_to_rows.entry(perm_key).or_default().push((group_key, pge, pgd, sa, si));
    }
    println!("Reference: {} permissions, {} total rows",
        perm_to_rows.len(),
        perm_to_rows.values().map(|v| v.len()).sum::<usize>());

    // Walk c0_1c PERMISSIONS_TABLE_POPULATE rows.
    let rec = parsed.populate_record("PERMISSIONS_TABLE_POPULATE").unwrap();
    let mut samples = 0;
    let mut bit_vs_val: Vec<(u32, u32, u32, String)> = Vec::new();  // (bit, c0_08_val, c0_08_eid, group_key)
    for (i, group) in rec.children.iter().enumerate() {
        let key = match &group[0] {
            esf::NodeType::Ascii(s) => s.as_str(),
            _ => continue,
        };
        let data_section = match &group[1] {
            esf::NodeType::Record(r) => r,
            _ => continue,
        };
        let dg = &data_section.children[0];
        let lpb = match &dg[0] {
            esf::NodeType::Record(r) => r,
            _ => continue,
        };
        // For each of the 5 location groups, decode the 8 arrays and
        // collect bit positions.
        // We expect: arrays[0..4] → 4 bool overrides (enabled/disabled/active/inactive)
        //            arrays[4..8] → spawner equivalents (irrelevant for this TSV)
        let mut groups_set: HashMap<u32, [bool; 4]> = HashMap::new();
        for lpb_group in lpb.children.iter() {
            let section = match &lpb_group[1] {
                esf::NodeType::Record(r) => r,
                _ => continue,
            };
            let sg = &section.children[0];
            for (ai, arr_node) in sg.iter().enumerate().take(4) {
                if let esf::NodeType::U64Array(arr) = arr_node {
                    for bit in bit_positions(arr) {
                        groups_set.entry(bit).or_insert([false; 4])[ai] = true;
                    }
                }
            }
        }

        // Look up reference TSV rows for this permission.
        let Some(ref_rows) = perm_to_rows.get(key) else { continue; };
        if ref_rows.len() == 1 && groups_set.len() == 1 {
            // Easy 1↔1: capture the bit → group mapping.
            let (bit, _) = groups_set.iter().next().unwrap();
            let (group_key, _, _, _, _) = &ref_rows[0];
            if let Some((val, eid)) = group_key_to_meta.get(group_key) {
                bit_vs_val.push((*bit, *val, *eid, group_key.clone()));
                if samples < 10 {
                    println!("  perm[{:>4}] {:55} bit={:>4} → c0_08 val={:>4} eid={:>6} key={}",
                        i, key, bit, val, eid, group_key);
                    samples += 1;
                }
            }
        }
    }

    // Now look for the pattern: is bit == val? bit == val - 1? bit ==some offset of eid?
    println!("\n=== Bit position analysis ({} sampled 1:1 mappings) ===", bit_vs_val.len());
    if !bit_vs_val.is_empty() {
        let bit_minus_val: Vec<i64> = bit_vs_val.iter()
            .map(|(b, v, _, _)| *b as i64 - *v as i64).collect();
        let unique_offsets: std::collections::BTreeSet<_> = bit_minus_val.iter().copied().collect();
        println!("  Unique (bit - val) offsets: {:?}", unique_offsets);
        if unique_offsets.len() == 1 {
            let off = unique_offsets.iter().next().unwrap();
            println!("  ✓ CONSISTENT: bit position = val + {}", off);
        }
        // Also try sorted-by-val position.
        let mut all_groups: Vec<(u32, u32, String)> = group_key_to_meta.iter()
            .map(|(k, (v, e))| (*v, *e, k.clone()))
            .collect();
        all_groups.sort_by_key(|(v, _, _)| *v);
        let mut val_to_idx: HashMap<u32, u32> = HashMap::new();
        for (i, (v, _, _)) in all_groups.iter().enumerate() {
            val_to_idx.insert(*v, i as u32);
        }
        let bit_minus_idx: Vec<i64> = bit_vs_val.iter()
            .map(|(b, v, _, _)| *b as i64 - val_to_idx[v] as i64).collect();
        let unique_idx_offsets: std::collections::BTreeSet<_> = bit_minus_idx.iter().copied().collect();
        println!("  Unique (bit - val_sorted_idx) offsets: {:?}", unique_idx_offsets);

        // Try alphabetical key order.
        let mut alpha_groups: Vec<&String> = group_key_to_meta.keys().collect();
        alpha_groups.sort();
        let mut key_to_alpha_idx: HashMap<&str, u32> = HashMap::new();
        for (i, k) in alpha_groups.iter().enumerate() {
            key_to_alpha_idx.insert(k.as_str(), i as u32);
        }
        let bit_minus_alpha: Vec<i64> = bit_vs_val.iter()
            .map(|(b, _, _, k)| *b as i64 - key_to_alpha_idx[k.as_str()] as i64).collect();
        let unique_alpha_offsets: std::collections::BTreeSet<_> = bit_minus_alpha.iter().copied().collect();
        println!("  Unique (bit - alpha_idx) offsets: {:?}", unique_alpha_offsets);
    }
    let _ = pool;
    Ok(())
}
