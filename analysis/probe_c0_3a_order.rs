// Determine within-stage entry ordering.
//
// For each stage_template that's referenced by multiple parents, verify
// the ENTRY ORDER (not just set) is constant. Then compare to several
// candidate orderings:
//   - TSV insertion order (the order they appear in the junction TSV)
//   - Alphabetical by FK key
//   - By entity_id ascending
//   - By auto_id ascending (where applicable)

use anyhow::{Context, Result};
use ccd_reverse::{decode_ceo_initial_data_populate_tree, parse_bytes, TargetLocation};
use std::collections::HashMap;
use std::fs;

fn read_tsv(path: &str) -> Result<Vec<Vec<String>>> {
    let raw = fs::read_to_string(path)?;
    let mut out = Vec::new();
    for (i, line) in raw.lines().enumerate() {
        if i < 2 { continue; }
        let cols: Vec<String> = line.split('\t').map(|s| s.to_string()).collect();
        out.push(cols);
    }
    Ok(out)
}

fn main() -> Result<()> {
    let bytes = fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let rows = decode_ceo_initial_data_populate_tree(&parsed, &bytes)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let key_of_eid: HashMap<u32, String> = slot_index.iter()
        .map(|(k, v)| (*v, k.to_string())).collect();

    let to_stages = read_tsv("reference/ceo_db/ceo_initial_data_to_stages_tables/data__.tsv")?;
    let mut per_parent: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for cols in &to_stages {
        if cols.len() < 3 { continue; }
        let stage_idx: u32 = cols[1].parse().with_context(|| format!("parse stage_idx {:?}", cols[1]))?;
        per_parent.entry(cols[0].clone()).or_default().push((stage_idx, cols[2].clone()));
    }
    for v in per_parent.values_mut() { v.sort_by_key(|(idx, _)| *idx); }

    let active_ceos_tsv = read_tsv("reference/ceo_db/ceo_initial_data_active_ceos_tables/data__.tsv")?;
    let triggers_tsv = read_tsv("reference/ceo_db/ceo_initial_data_triggers_tables/data__.tsv")?;
    let equipments_tsv = read_tsv("reference/ceo_db/ceo_initial_data_equipments_tables/data__.tsv")?;
    let perms_tsv = read_tsv("reference/ceo_db/ceo_initial_data_scripted_permissions_tables/data__.tsv")?;
    let spawners_tsv = read_tsv("reference/ceo_db/ceo_initial_data_active_spawners_tables/data__.tsv")?;

    // Build TSV-order index per stage_template, with auto_id preserved.
    // Each entry stores (auto_id, key_string) or similar.
    let mut ac_by_template: HashMap<String, Vec<(u64, String, i32)>> = HashMap::new(); // (auto_id, ceo, delta)
    for cols in &active_ceos_tsv {
        if cols.len() < 4 { continue; }
        let auto_id: u64 = cols[0].parse().unwrap_or(0);
        ac_by_template.entry(cols[1].clone()).or_default()
            .push((auto_id, cols[2].clone(), cols[3].parse().unwrap_or(0)));
    }
    let mut trig_by_template: HashMap<String, Vec<(u64, String)>> = HashMap::new();
    for cols in &triggers_tsv {
        if cols.len() < 4 { continue; }
        let auto_id: u64 = cols[0].parse().unwrap_or(0);
        trig_by_template.entry(cols[1].clone()).or_default()
            .push((auto_id, cols[2].clone()));
    }
    let mut eq_by_template: HashMap<String, Vec<(u64, String, u32, String, String)>> = HashMap::new();
    // cols: auto_id, stage, category, slot_index, equipped_ceo, target
    for cols in &equipments_tsv {
        if cols.len() < 6 { continue; }
        let auto_id: u64 = cols[0].parse().unwrap_or(0);
        let slot: u32 = cols[3].parse().unwrap_or(0);
        eq_by_template.entry(cols[1].clone()).or_default()
            .push((auto_id, cols[2].clone(), slot, cols[4].clone(), cols[5].clone()));
    }
    let mut perm_by_template: HashMap<String, Vec<(u64, String)>> = HashMap::new();
    for cols in &perms_tsv {
        if cols.len() < 3 { continue; }
        let auto_id: u64 = cols[0].parse().unwrap_or(0);
        perm_by_template.entry(cols[1].clone()).or_default()
            .push((auto_id, cols[2].clone()));
    }
    let mut spawner_by_template: HashMap<String, Vec<(u64, String, i32)>> = HashMap::new();
    for cols in &spawners_tsv {
        if cols.len() < 4 { continue; }
        let auto_id: u64 = cols[0].parse().unwrap_or(0);
        spawner_by_template.entry(cols[1].clone()).or_default()
            .push((auto_id, cols[2].clone(), cols[3].parse().unwrap_or(0)));
    }

    // For each non-empty sub-block, capture the BINARY entry order and
    // compare to candidate orderings.
    let mut ac_tsv_match = 0; let mut ac_tsv_total = 0;
    let mut ac_alpha_match = 0;
    let mut ac_autoid_match = 0;
    let mut trig_tsv_match = 0; let mut trig_tsv_total = 0;
    let mut trig_alpha_match = 0;
    let mut trig_autoid_match = 0;
    let mut eq_tsv_total = 0; let mut eq_tsv_match = 0; let mut eq_alpha_match = 0; let mut eq_autoid_match = 0;
    let mut perm_tsv_total = 0; let mut perm_tsv_match = 0; let mut perm_alpha_match = 0; let mut perm_autoid_match = 0;
    let mut spawner_tsv_total = 0; let mut spawner_tsv_match = 0; let mut spawner_alpha_match = 0; let mut spawner_autoid_match = 0;

    let mut shown_ac_mismatch = false;

    for row in &rows {
        let parent_key = key_of_eid.get(&row.entity_id).cloned().unwrap_or_default();
        let empty = vec![];
        let tsv_stages = per_parent.get(&parent_key).unwrap_or(&empty);
        // Skip mismatched parents for now.
        let bin_count = row.stages.len();
        if bin_count != tsv_stages.len() { continue; }

        for (i, stage) in row.stages.iter().enumerate() {
            let (_, template_key) = &tsv_stages[i];

            // active_ceos
            if !stage.active_ceos.is_empty() {
                ac_tsv_total += 1;
                if let Some(tsv_list) = ac_by_template.get(template_key) {
                    let bin_keys: Vec<String> = stage.active_ceos.iter()
                        .map(|(eid, _)| key_of_eid.get(eid).cloned().unwrap_or_default()).collect();
                    let tsv_order: Vec<&String> = tsv_list.iter().map(|(_, k, _)| k).collect();
                    if bin_keys.iter().zip(tsv_order.iter()).all(|(a, b)| a == *b) && bin_keys.len() == tsv_order.len() {
                        ac_tsv_match += 1;
                    } else if !shown_ac_mismatch {
                        println!("AC mismatch (parent={}, stage={}, template={})", parent_key, i, template_key);
                        println!("  BIN order: {:?}", bin_keys);
                        println!("  TSV order: {:?}", tsv_order);
                        shown_ac_mismatch = true;
                    }
                    let mut alpha: Vec<&String> = tsv_list.iter().map(|(_, k, _)| k).collect();
                    alpha.sort();
                    if bin_keys.iter().zip(alpha.iter()).all(|(a, b)| a == *b) && bin_keys.len() == alpha.len() {
                        ac_alpha_match += 1;
                    }
                    let mut by_auto: Vec<&(u64, String, i32)> = tsv_list.iter().collect();
                    by_auto.sort_by_key(|t| t.0);
                    let auto_order: Vec<&String> = by_auto.iter().map(|t| &t.1).collect();
                    if bin_keys.iter().zip(auto_order.iter()).all(|(a, b)| a == *b) && bin_keys.len() == auto_order.len() {
                        ac_autoid_match += 1;
                    }
                }
            }

            // triggers
            if !stage.triggers.is_empty() {
                trig_tsv_total += 1;
                if let Some(tsv_list) = trig_by_template.get(template_key) {
                    let bin_keys: Vec<String> = stage.triggers.iter()
                        .map(|eid| key_of_eid.get(eid).cloned().unwrap_or_default()).collect();
                    let tsv_order: Vec<&String> = tsv_list.iter().map(|(_, k)| k).collect();
                    if bin_keys.iter().zip(tsv_order.iter()).all(|(a, b)| a == *b) && bin_keys.len() == tsv_order.len() {
                        trig_tsv_match += 1;
                    }
                    let mut alpha: Vec<&String> = tsv_list.iter().map(|(_, k)| k).collect();
                    alpha.sort();
                    if bin_keys.iter().zip(alpha.iter()).all(|(a, b)| a == *b) && bin_keys.len() == alpha.len() {
                        trig_alpha_match += 1;
                    }
                    let mut by_auto: Vec<&(u64, String)> = tsv_list.iter().collect();
                    by_auto.sort_by_key(|t| t.0);
                    let auto_order: Vec<&String> = by_auto.iter().map(|t| &t.1).collect();
                    if bin_keys.iter().zip(auto_order.iter()).all(|(a, b)| a == *b) && bin_keys.len() == auto_order.len() {
                        trig_autoid_match += 1;
                    }
                }
            }

            // equipments
            if !stage.equipments.is_empty() {
                eq_tsv_total += 1;
                if let Some(tsv_list) = eq_by_template.get(template_key) {
                    let bin_tuples: Vec<(String, u32, String, String)> = stage.equipments.iter().map(|e| {
                        let cat = key_of_eid.get(&e.category_entity_id).cloned().unwrap_or_default();
                        let ceo = key_of_eid.get(&e.equipped_ceo_entity_id).cloned().unwrap_or_default();
                        let tgt = match e.target { TargetLocation::Character => "character_equipment", TargetLocation::Faction => "faction_equipment" };
                        (cat, e.slot_index as u32, ceo, tgt.to_string())
                    }).collect();
                    let tsv_order: Vec<(String, u32, String, String)> = tsv_list.iter().map(|(_, cat, slot, ceo, tgt)| (cat.clone(), *slot, ceo.clone(), tgt.clone())).collect();
                    if bin_tuples == tsv_order { eq_tsv_match += 1; }
                    let mut alpha = tsv_order.clone();
                    alpha.sort();
                    if bin_tuples == alpha { eq_alpha_match += 1; }
                    let mut by_auto: Vec<&(u64, String, u32, String, String)> = tsv_list.iter().collect();
                    by_auto.sort_by_key(|t| t.0);
                    let auto_order: Vec<(String, u32, String, String)> = by_auto.iter().map(|t| (t.1.clone(), t.2, t.3.clone(), t.4.clone())).collect();
                    if bin_tuples == auto_order { eq_autoid_match += 1; }
                }
            }

            // perms
            if !stage.scripted_permissions.is_empty() {
                perm_tsv_total += 1;
                if let Some(tsv_list) = perm_by_template.get(template_key) {
                    let bin_keys: Vec<String> = stage.scripted_permissions.iter()
                        .map(|eid| key_of_eid.get(eid).cloned().unwrap_or_default()).collect();
                    let tsv_order: Vec<&String> = tsv_list.iter().map(|(_, k)| k).collect();
                    if bin_keys.iter().zip(tsv_order.iter()).all(|(a, b)| a == *b) && bin_keys.len() == tsv_order.len() {
                        perm_tsv_match += 1;
                    }
                    let mut alpha: Vec<&String> = tsv_list.iter().map(|(_, k)| k).collect();
                    alpha.sort();
                    if bin_keys.iter().zip(alpha.iter()).all(|(a, b)| a == *b) && bin_keys.len() == alpha.len() {
                        perm_alpha_match += 1;
                    }
                    let mut by_auto: Vec<&(u64, String)> = tsv_list.iter().collect();
                    by_auto.sort_by_key(|t| t.0);
                    let auto_order: Vec<&String> = by_auto.iter().map(|t| &t.1).collect();
                    if bin_keys.iter().zip(auto_order.iter()).all(|(a, b)| a == *b) && bin_keys.len() == auto_order.len() {
                        perm_autoid_match += 1;
                    }
                }
            }

            // spawners
            if !stage.active_spawners.is_empty() {
                spawner_tsv_total += 1;
                if let Some(tsv_list) = spawner_by_template.get(template_key) {
                    let bin_keys: Vec<String> = stage.active_spawners.iter()
                        .map(|(eid, _)| key_of_eid.get(eid).cloned().unwrap_or_default()).collect();
                    let tsv_order: Vec<&String> = tsv_list.iter().map(|(_, k, _)| k).collect();
                    if bin_keys.iter().zip(tsv_order.iter()).all(|(a, b)| a == *b) && bin_keys.len() == tsv_order.len() {
                        spawner_tsv_match += 1;
                    }
                    let mut alpha: Vec<&String> = tsv_list.iter().map(|(_, k, _)| k).collect();
                    alpha.sort();
                    if bin_keys.iter().zip(alpha.iter()).all(|(a, b)| a == *b) && bin_keys.len() == alpha.len() {
                        spawner_alpha_match += 1;
                    }
                    let mut by_auto: Vec<&(u64, String, i32)> = tsv_list.iter().collect();
                    by_auto.sort_by_key(|t| t.0);
                    let auto_order: Vec<&String> = by_auto.iter().map(|t| &t.1).collect();
                    if bin_keys.iter().zip(auto_order.iter()).all(|(a, b)| a == *b) && bin_keys.len() == auto_order.len() {
                        spawner_autoid_match += 1;
                    }
                }
            }
        }
    }

    println!("--- Ordering match counts (of stage-instances with non-empty sub-block) ---");
    println!("active_ceos:   {}/{} TSV-order, {}/{} alpha, {}/{} auto_id",
        ac_tsv_match, ac_tsv_total, ac_alpha_match, ac_tsv_total, ac_autoid_match, ac_tsv_total);
    println!("triggers:      {}/{} TSV-order, {}/{} alpha, {}/{} auto_id",
        trig_tsv_match, trig_tsv_total, trig_alpha_match, trig_tsv_total, trig_autoid_match, trig_tsv_total);
    println!("equipments:    {}/{} TSV-order, {}/{} alpha, {}/{} auto_id",
        eq_tsv_match, eq_tsv_total, eq_alpha_match, eq_tsv_total, eq_autoid_match, eq_tsv_total);
    println!("perms:         {}/{} TSV-order, {}/{} alpha, {}/{} auto_id",
        perm_tsv_match, perm_tsv_total, perm_alpha_match, perm_tsv_total, perm_autoid_match, perm_tsv_total);
    println!("spawners:      {}/{} TSV-order, {}/{} alpha, {}/{} auto_id",
        spawner_tsv_match, spawner_tsv_total, spawner_alpha_match, spawner_tsv_total, spawner_autoid_match, spawner_tsv_total);

    Ok(())
}
