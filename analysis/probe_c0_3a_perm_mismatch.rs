// Find the 176 perm-order mismatches and report what's different about them.

use anyhow::{Context, Result};
use ccd_reverse::{decode_ceo_initial_data_populate_tree, parse_bytes};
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

    let perms_tsv = read_tsv("reference/ceo_db/ceo_initial_data_scripted_permissions_tables/data__.tsv")?;
    let mut perm_by_template: HashMap<String, Vec<(u64, String)>> = HashMap::new();
    for cols in &perms_tsv {
        if cols.len() < 3 { continue; }
        let auto_id: u64 = cols[0].parse().unwrap_or(0);
        perm_by_template.entry(cols[1].clone()).or_default()
            .push((auto_id, cols[2].clone()));
    }

    let mut mismatches: Vec<(String, String, Vec<String>, Vec<String>)> = Vec::new();
    let mut shown_templates = std::collections::HashSet::new();

    for row in &rows {
        let parent_key = key_of_eid.get(&row.entity_id).cloned().unwrap_or_default();
        let empty = vec![];
        let tsv_stages = per_parent.get(&parent_key).unwrap_or(&empty);
        if row.stages.len() != tsv_stages.len() { continue; }

        for (i, stage) in row.stages.iter().enumerate() {
            if stage.scripted_permissions.is_empty() { continue; }
            let (_, template_key) = &tsv_stages[i];
            if let Some(tsv_list) = perm_by_template.get(template_key) {
                let bin_keys: Vec<String> = stage.scripted_permissions.iter()
                    .map(|eid| key_of_eid.get(eid).cloned().unwrap_or_default()).collect();
                let tsv_order: Vec<String> = tsv_list.iter().map(|(_, k)| k.clone()).collect();
                if bin_keys != tsv_order {
                    if shown_templates.insert(template_key.clone()) {
                        mismatches.push((parent_key.clone(), template_key.clone(), bin_keys, tsv_order));
                    }
                }
            }
        }
    }

    println!("Unique templates with perm order mismatch: {}", mismatches.len());
    for (parent, template, bin, tsv) in mismatches.iter().take(5) {
        println!("\n--- {} via parent {} ---", template, parent);
        println!("BIN ({}): {:?}", bin.len(), bin);
        println!("TSV ({}): {:?}", tsv.len(), tsv);
        // Show the differing positions
        for (i, (b, t)) in bin.iter().zip(tsv.iter()).enumerate() {
            if b != t {
                println!("  diff at {}: BIN={} TSV={}", i, b, t);
            }
        }
    }

    Ok(())
}
