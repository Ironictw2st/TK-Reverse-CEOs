// Probe c0_3a binary structure: per parent, count binary stages and
// compare with ceo_initial_data_to_stages_tables.
//
// Goals:
// 1. Does binary stage count == count of (parent, stage_idx) rows in to_stages TSV?
// 2. Is stage_idx in TSV == binary group position 0..N-1?
// 3. Is binary stage count constant across all parents, or per-parent?
// 4. Find any stage where one of the 5 sub-blocks is non-empty (per parent),
//    and verify content matches the stage_template_key's row data.

use anyhow::{Context, Result};
use ccd_reverse::{decode_ceo_initial_data_populate_tree, parse_bytes};
use std::collections::HashMap;
use std::fs;

fn read_tsv(path: &str) -> Result<Vec<Vec<String>>> {
    let raw = fs::read_to_string(path)?;
    let mut out = Vec::new();
    for (i, line) in raw.lines().enumerate() {
        if i < 2 { continue; } // skip header + schema marker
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

    // Build: parent_key -> Vec<(stage_idx, stage_template_key)>
    let to_stages = read_tsv("reference/ceo_db/ceo_initial_data_to_stages_tables/data__.tsv")?;
    let mut per_parent: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for cols in &to_stages {
        if cols.len() < 3 { continue; }
        let parent = cols[0].clone();
        let stage_idx: u32 = cols[1].parse().with_context(|| format!("parse stage_idx {:?}", cols[1]))?;
        let template = cols[2].clone();
        per_parent.entry(parent).or_default().push((stage_idx, template));
    }
    for v in per_parent.values_mut() {
        v.sort_by_key(|(idx, _)| *idx);
    }

    let mut binary_stage_counts: HashMap<usize, usize> = HashMap::new();
    let mut tsv_stage_counts: HashMap<usize, usize> = HashMap::new();
    let mut max_stage_idx_seen: u32 = 0;
    let mut sample_shown = 0;

    let mut character_template_mgr_count = 0;
    let mut faction_template_mgr_count = 0;
    let mut other_template_mgr_count = 0;

    let mut binary_minus_tsv_counts: HashMap<i32, usize> = HashMap::new();

    for row in &rows {
        let parent_key = key_of_eid.get(&row.entity_id).cloned().unwrap_or_default();
        let bin_count = row.stages.len();
        let tsv_count = per_parent.get(&parent_key).map(|v| v.len()).unwrap_or(0);
        *binary_stage_counts.entry(bin_count).or_default() += 1;
        *tsv_stage_counts.entry(tsv_count).or_default() += 1;
        let diff = bin_count as i32 - tsv_count as i32;
        *binary_minus_tsv_counts.entry(diff).or_default() += 1;
        if let Some(stages) = per_parent.get(&parent_key) {
            if let Some(&(max_idx, _)) = stages.iter().max_by_key(|(idx, _)| *idx) {
                if max_idx > max_stage_idx_seen { max_stage_idx_seen = max_idx; }
            }
        }
        match row.template_manager {
            0 => character_template_mgr_count += 1,
            1 => faction_template_mgr_count += 1,
            _ => other_template_mgr_count += 1,
        }
        if sample_shown < 3 {
            println!("\n=== {} (tm={}, binary stages={}, tsv stages={}) ===",
                parent_key, row.template_manager, bin_count, tsv_count);
            if let Some(stages) = per_parent.get(&parent_key) {
                for (idx, key) in stages {
                    println!("  TSV stage_idx={} -> {}", idx, key);
                }
            } else {
                println!("  (no TSV entries)");
            }
            for (i, st) in row.stages.iter().enumerate() {
                let pop = if !st.active_ceos.is_empty() { "AC" }
                    else if !st.active_spawners.is_empty() { "AS" }
                    else if !st.scripted_permissions.is_empty() { "SP" }
                    else if !st.equipments.is_empty() { "EQ" }
                    else if !st.triggers.is_empty() { "TR" }
                    else { "--" };
                println!("  BIN stage[{}] {} ac={} as={} sp={} eq={} tr={} raw_body={} bytes",
                    i, pop, st.active_ceos.len(), st.active_spawners.len(),
                    st.scripted_permissions.len(), st.equipments.len(), st.triggers.len(),
                    st.raw_body.len());
            }
            sample_shown += 1;
        }
    }

    println!("\n=== Summary ===");
    println!("Total parents: {}", rows.len());
    println!("Template managers: 0 (character)={}, 1 (faction)={}, other={}",
        character_template_mgr_count, faction_template_mgr_count, other_template_mgr_count);
    println!("Max stage_idx in TSV: {}", max_stage_idx_seen);
    let mut bin_counts: Vec<_> = binary_stage_counts.iter().collect();
    bin_counts.sort_by_key(|(k, _)| *k);
    println!("Binary stages-per-parent distribution:");
    for (count, n) in &bin_counts {
        println!("  {} stages -> {} parents", count, n);
    }
    let mut tsv_counts: Vec<_> = tsv_stage_counts.iter().collect();
    tsv_counts.sort_by_key(|(k, _)| *k);
    println!("TSV stages-per-parent distribution:");
    for (count, n) in &tsv_counts {
        println!("  {} stages -> {} parents", count, n);
    }
    let mut diff_counts: Vec<_> = binary_minus_tsv_counts.iter().collect();
    diff_counts.sort_by_key(|(k, _)| *k);
    println!("(binary - TSV) distribution:");
    for (diff, n) in &diff_counts {
        println!("  diff={} -> {} parents", diff, n);
    }

    Ok(())
}
