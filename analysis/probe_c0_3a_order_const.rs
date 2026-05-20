// Verify that ORDER (not just content set) of stage sub-blocks is
// constant across all parents that reference the same stage_template_key.
//
// Uses the reference TSV's template_keys (from to_stages_tables).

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

#[derive(Debug, Eq, PartialEq)]
struct OrderedStage {
    active_ceos: Vec<(u32, i8)>,
    active_spawners: Vec<(u32, i8)>,
    scripted_permissions: Vec<u32>,
    equipments: Vec<(u32, u8, u32, u8)>,
    triggers: Vec<u32>,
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

    let mut by_template: HashMap<String, OrderedStage> = HashMap::new();
    let mut order_mismatches = 0;
    let mut shown = 0;
    for row in &rows {
        let parent_key = key_of_eid.get(&row.entity_id).cloned().unwrap_or_default();
        let empty = vec![];
        let tsv_stages = per_parent.get(&parent_key).unwrap_or(&empty);
        if row.stages.len() != tsv_stages.len() { continue; }
        for (i, stage) in row.stages.iter().enumerate() {
            let (_, template_key) = &tsv_stages[i];
            let ordered = OrderedStage {
                active_ceos: stage.active_ceos.clone(),
                active_spawners: stage.active_spawners.clone(),
                scripted_permissions: stage.scripted_permissions.clone(),
                equipments: stage.equipments.iter().map(|e| (
                    e.category_entity_id, e.slot_index,
                    e.equipped_ceo_entity_id,
                    match e.target { TargetLocation::Character => 0u8, TargetLocation::Faction => 1u8 },
                )).collect(),
                triggers: stage.triggers.clone(),
            };
            match by_template.get(template_key) {
                None => { by_template.insert(template_key.clone(), ordered); }
                Some(existing) => {
                    if existing != &ordered {
                        order_mismatches += 1;
                        if shown < 3 {
                            println!("\nORDER MISMATCH for template {}", template_key);
                            println!("  first occurrence active_ceos: {:?}", existing.active_ceos);
                            println!("  this  occurrence active_ceos: {:?}", ordered.active_ceos);
                            println!("  first triggers: {:?}", existing.triggers);
                            println!("  this  triggers: {:?}", ordered.triggers);
                            println!("  first perms:    {:?}", existing.scripted_permissions);
                            println!("  this  perms:    {:?}", ordered.scripted_permissions);
                            shown += 1;
                        }
                    }
                }
            }
        }
    }
    println!("\nTotal order mismatches: {}", order_mismatches);
    Ok(())
}
