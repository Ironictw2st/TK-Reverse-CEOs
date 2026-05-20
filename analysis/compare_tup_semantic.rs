// Decode both TUP .ccds and compare effect_list contents semantically
// (ignoring string-pool slot IDs and list ordering).

use anyhow::Result;
use ccd_reverse::{decode_ceo_effect_list_populate_tree, parse_bytes};
use std::collections::{BTreeMap, HashMap};
use std::fs;

fn main() -> Result<()> {
    let a_path = std::env::args().nth(1).unwrap_or("tests/TUP/campaigns/ceo_data.ccd".to_string());
    let b_path = std::env::args().nth(2).unwrap_or("tests/TUP/output/ceo_data.ccd".to_string());
    let a_bytes = fs::read(&a_path)?;
    let b_bytes = fs::read(&b_path)?;
    println!("A: {}\nB: {}\n", a_path, b_path);
    let pa = parse_bytes(&a_bytes)?;
    let pb = parse_bytes(&b_bytes)?;
    let a_effects = decode_ceo_effect_list_populate_tree(&pa, &a_bytes)?;
    let b_effects = decode_ceo_effect_list_populate_tree(&pb, &b_bytes)?;

    let a_slot = pa.esf_tree.utf8_slot_index();
    let b_slot = pb.esf_tree.utf8_slot_index();
    let a_key: HashMap<u32, String> = a_slot.iter().map(|(k, v)| (*v, k.to_string())).collect();
    let b_key: HashMap<u32, String> = b_slot.iter().map(|(k, v)| (*v, k.to_string())).collect();

    // Build per-file: effect_list_key → multiset of values (f32 bits sorted).
    let to_value_set = |effects: &[ccd_reverse::CeoEffectListRow], key_map: &HashMap<u32, String>| -> BTreeMap<String, Vec<u32>> {
        let mut m: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for row in effects {
            let k = key_map.get(&row.entity_id).cloned().unwrap_or_default();
            let mut vs: Vec<u32> = row.effects.iter().map(|e| e.value.to_bits()).collect();
            vs.sort();
            m.insert(k, vs);
        }
        m
    };

    let a_map = to_value_set(&a_effects, &a_key);
    let b_map = to_value_set(&b_effects, &b_key);

    let mut diffs = 0;
    let all_keys: std::collections::BTreeSet<&String> = a_map.keys().chain(b_map.keys()).collect();
    for k in &all_keys {
        let a = a_map.get(*k);
        let b = b_map.get(*k);
        if a != b {
            diffs += 1;
            if diffs <= 10 {
                println!("DIFF effect_list: {}", k);
                if let Some(av) = a {
                    println!("  campaigns values: {:?}", av.iter().map(|bits| f32::from_bits(*bits)).collect::<Vec<_>>());
                }
                if let Some(bv) = b {
                    println!("  output    values: {:?}", bv.iter().map(|bits| f32::from_bits(*bits)).collect::<Vec<_>>());
                }
            }
        }
    }
    println!("\nTotal effect_lists with diff: {}", diffs);
    println!("Total effect_lists in campaigns: {}", a_map.len());
    println!("Total effect_lists in output: {}", b_map.len());
    Ok(())
}
