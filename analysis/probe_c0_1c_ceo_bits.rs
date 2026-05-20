/// Hypothesis: c0_1c bit position = c0_09 (CEO) val/eid of the CEO
/// inside the affected group. Test by walking groups, getting their
/// ceos, and seeing if any ceo's id matches the bit.
use anyhow::Result;
use ccd_reverse::{parse_bytes, esf, decode_ceo_group_populate_tree};
use std::collections::HashMap;

fn bit_positions(arr: &[u64]) -> Vec<u32> {
    let mut bits = Vec::new();
    for (i, w) in arr.iter().enumerate() {
        for b in 0..64 {
            if (w >> b) & 1 != 0 { bits.push((i as u32) * 64 + b); }
        }
    }
    bits
}

fn main() -> Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();

    // c0_08 (CEO_GROUP): key → (val, eid)
    let mut group_key_to_meta: HashMap<String, (u32, u32)> = HashMap::new();
    let groups_create = parsed.create_by_table_idx(0x08).unwrap();
    for r in &groups_create.records {
        for (k, sid) in slot_index.iter() {
            if *sid == r.entity_id { group_key_to_meta.insert((*k).to_string(), (r.val, r.entity_id)); break; }
        }
    }

    // c0_09 (CEO): eid → (val, key), and key → (val, eid)
    let mut ceo_eid_to_meta: HashMap<u32, (u32, String)> = HashMap::new();
    let mut ceo_key_to_meta: HashMap<String, (u32, u32)> = HashMap::new();
    let ceos_create = parsed.create_by_table_idx(0x09).unwrap();
    for r in &ceos_create.records {
        for (k, sid) in slot_index.iter() {
            if *sid == r.entity_id {
                ceo_eid_to_meta.insert(r.entity_id, (r.val, (*k).to_string()));
                ceo_key_to_meta.insert((*k).to_string(), (r.val, r.entity_id));
                break;
            }
        }
    }

    // Build group_eid → [ceo_eid, ...] from c0_27.
    let group_rows = decode_ceo_group_populate_tree(&parsed, &bytes)?;
    let mut group_ceos: HashMap<u32, Vec<u32>> = HashMap::new();
    for gr in &group_rows {
        let ceos: Vec<u32> = gr.ceos.iter().map(|e| e.ceo_entity_id).collect();
        group_ceos.insert(gr.entity_id, ceos);
    }

    // Reference TSV permission → group mapping.
    let ref_tsv = std::fs::read_to_string("reference/ceo_db/ceo_permissions_groups_tables/data__.tsv")?;
    let mut perm_to_groups: HashMap<String, Vec<String>> = HashMap::new();
    for line in ref_tsv.lines().skip(2) {
        if line.trim().is_empty() { continue; }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 3 { continue; }
        perm_to_groups.entry(cols[1].to_string()).or_default().push(cols[2].to_string());
    }

    // Walk c0_1c. For each permission, get its bit positions across all
    // 5×8 bitmaps. For each bit, check if it matches val or eid of any
    // ceo in any of the permission's groups.
    let rec = parsed.populate_record("PERMISSIONS_TABLE_POPULATE").unwrap();
    let mut hits_val = 0;
    let mut hits_eid = 0;
    let mut total = 0;
    let mut samples_shown = 0;
    for (i, pgroup) in rec.children.iter().enumerate() {
        let perm_key = match &pgroup[0] {
            esf::NodeType::Ascii(s) => s.as_str(), _ => continue,
        };
        let data_section = match &pgroup[1] { esf::NodeType::Record(r) => r, _ => continue };
        let lpb = match &data_section.children[0][0] { esf::NodeType::Record(r) => r, _ => continue };

        // All bits across all LPB groups, array 0 only (point_gain_enabled).
        let mut all_bits: Vec<(u32, usize, usize)> = Vec::new();  // (bit, lpb_grp_idx, array_idx)
        for (gi, lpb_g) in lpb.children.iter().enumerate() {
            let section = match &lpb_g[1] { esf::NodeType::Record(r) => r, _ => continue };
            for (ai, arr) in section.children[0].iter().enumerate() {
                if let esf::NodeType::U64Array(arr) = arr {
                    for bit in bit_positions(arr) {
                        all_bits.push((bit, gi, ai));
                    }
                }
            }
        }

        let Some(ref_groups) = perm_to_groups.get(perm_key) else { continue; };

        // Build set of all ceo vals + eids across all ref groups.
        let mut expected_ceo_vals: Vec<(u32, u32, String)> = Vec::new();  // (val, eid, key)
        for grp_key in ref_groups {
            if let Some((_, geid)) = group_key_to_meta.get(grp_key) {
                if let Some(ceos) = group_ceos.get(geid) {
                    for ceo_eid in ceos {
                        if let Some((val, key)) = ceo_eid_to_meta.get(ceo_eid) {
                            expected_ceo_vals.push((*val, *ceo_eid, key.clone()));
                        }
                    }
                }
            }
        }

        for (bit, _, _) in &all_bits {
            total += 1;
            if expected_ceo_vals.iter().any(|(v, _, _)| *v == *bit)   { hits_val += 1; }
            if expected_ceo_vals.iter().any(|(_, e, _)| *e == *bit)   { hits_eid += 1; }
        }

        // Show a few samples to confirm by eye.
        if samples_shown < 5 && ref_groups.len() == 1 && all_bits.len() <= 4 {
            println!("\nperm[{}] {} → 1 group, {} bits set", i, perm_key, all_bits.len());
            for (bit, gi, ai) in &all_bits {
                println!("  bit={:>4} in LPB-group[{}] arr[{}]", bit, gi, ai);
            }
            println!("  Expected ceos (val,eid,key):");
            for (v, e, k) in &expected_ceo_vals { println!("    val={:>4} eid={:>6}  {}", v, e, k); }
            samples_shown += 1;
        }
    }
    println!("\n=== Aggregate ===");
    println!("  Total bits checked: {}", total);
    println!("  bits matching a ceo val in the expected groups: {}", hits_val);
    println!("  bits matching a ceo eid in the expected groups: {}", hits_eid);
    Ok(())
}
