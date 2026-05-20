// Semantic c0_2a (CEOS) comparison between TUP campaigns and output.
// Resolves all entity_id references through each file's own string pool
// so slot-ID remapping doesn't show up as a diff.

use anyhow::Result;
use ccd_reverse::{decode_ceo_populate_tree, parse_bytes, TargetLocation};
use std::collections::{BTreeMap, HashMap};
use std::fs;

#[derive(Debug, PartialEq, Eq)]
struct CeoSemantic {
    category: String,
    exists_in_location: String,
    equipped_in_location: String,
    pc_inactive: i8,
    pc_active: i8,
    pc_equipped: i8,
    rarity: String,
    can_be_looted: bool,
    can_be_traded: bool,
    can_be_stolen: bool,
    can_be_unequipped: bool,
    can_be_transferred: bool,
    no_reequip: bool,
    anti_ceos: Vec<String>,
    set_bonuses: Vec<String>,
}

fn loc_str(t: TargetLocation) -> &'static str {
    match t { TargetLocation::Character => "character", TargetLocation::Faction => "faction" }
}

fn main() -> Result<()> {
    let a_path = std::env::args().nth(1).unwrap_or("tests/TUP/campaigns/ceo_data.ccd".to_string());
    let b_path = std::env::args().nth(2).unwrap_or("tests/TUP/output/ceo_data.ccd".to_string());
    let a_bytes = fs::read(&a_path)?;
    let b_bytes = fs::read(&b_path)?;
    println!("A: {}\nB: {}\n", a_path, b_path);
    let pa = parse_bytes(&a_bytes)?;
    let pb = parse_bytes(&b_bytes)?;

    let a_key: HashMap<u32, String> = pa.esf_tree.utf8_slot_index().iter().map(|(k, v)| (*v, k.to_string())).collect();
    let b_key: HashMap<u32, String> = pb.esf_tree.utf8_slot_index().iter().map(|(k, v)| (*v, k.to_string())).collect();

    let a_rows = decode_ceo_populate_tree(&pa, &a_bytes)?;
    let b_rows = decode_ceo_populate_tree(&pb, &b_bytes)?;

    let resolve = |row: &ccd_reverse::CeoRow, keys: &HashMap<u32, String>| -> Option<(String, CeoSemantic)> {
        let key = keys.get(&row.entity_id).cloned()?;
        let category = keys.get(&row.category_entity_id).cloned().unwrap_or_default();
        let rarity = keys.get(&row.rarity_entity_id).cloned().unwrap_or_default();
        let mut anti: Vec<String> = row.anti_ceos.iter().filter_map(|e| keys.get(e).cloned()).collect();
        anti.sort();
        let mut sb: Vec<String> = row.set_bonuses.iter().filter_map(|e| keys.get(e).cloned()).collect();
        sb.sort();
        Some((key, CeoSemantic {
            category,
            exists_in_location: loc_str(row.exists_in_location).to_string(),
            equipped_in_location: loc_str(row.equipped_in_location).to_string(),
            pc_inactive: row.point_change_per_turn_if_inactive,
            pc_active: row.point_change_per_turn_while_active,
            pc_equipped: row.point_change_per_turn_while_equipped,
            rarity,
            can_be_looted: row.can_be_looted_post_battle,
            can_be_traded: row.can_be_traded_in_diplomacy,
            can_be_stolen: row.can_be_stolen,
            can_be_unequipped: row.can_be_unequipped,
            can_be_transferred: row.can_be_transferred_if_equipped,
            no_reequip: row.cannot_reequip_until_next_round_if_unequipped,
            anti_ceos: anti,
            set_bonuses: sb,
        }))
    };

    let mut a_map = BTreeMap::new();
    for r in &a_rows { if let Some((k, v)) = resolve(r, &a_key) { a_map.insert(k, v); } }
    let mut b_map = BTreeMap::new();
    for r in &b_rows { if let Some((k, v)) = resolve(r, &b_key) { b_map.insert(k, v); } }

    let mut diffs = 0;
    let all_keys: std::collections::BTreeSet<&String> = a_map.keys().chain(b_map.keys()).collect();
    for k in &all_keys {
        let a = a_map.get(*k);
        let b = b_map.get(*k);
        if a != b {
            diffs += 1;
            if diffs <= 10 {
                println!("DIFF ceo: {}", k);
                println!("  A: {:?}", a);
                println!("  B: {:?}", b);
            }
        }
    }
    println!("\nTotal ceos with semantic diff: {}", diffs);
    println!("Total ceos in campaigns: {}", a_map.len());
    println!("Total ceos in output: {}", b_map.len());
    Ok(())
}
