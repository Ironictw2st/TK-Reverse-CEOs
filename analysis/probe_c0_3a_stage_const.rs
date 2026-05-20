// Verify stage_template content constancy AND determine if the 24 diff=-1
// parents drop empty stages.
//
// For each (parent, binary_stage_position):
//   1. Determine the stage_template_key by mapping binary position →
//      stage_idx (i-th smallest in to_stages TSV) → stage_template.
//   2. Build content fingerprint = sorted (active_ceos, spawners, perms, equips, triggers).
//   3. Group fingerprints by stage_template_key and check uniqueness.
//
// Also for the 24 diff=-1 parents: print which stage_template was skipped
// to see if it has 0 junction rows.

use anyhow::{Context, Result};
use ccd_reverse::{decode_ceo_initial_data_populate_tree, parse_bytes, TargetLocation};
use std::collections::{BTreeSet, HashMap};
use std::fs;

#[derive(Hash, Eq, PartialEq, Debug, Clone)]
struct StageFingerprint {
    active_ceos: BTreeSet<(u32, i8)>,
    spawners: BTreeSet<(u32, i8)>,
    perms: BTreeSet<u32>,
    equips: BTreeSet<(u32, u8, u32, u8)>,
    triggers: BTreeSet<u32>,
}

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

    // Count junction rows per stage_template_key (any junction).
    let active_ceos = read_tsv("reference/ceo_db/ceo_initial_data_active_ceos_tables/data__.tsv")?;
    let spawners = read_tsv("reference/ceo_db/ceo_initial_data_active_spawners_tables/data__.tsv")?;
    let equipments = read_tsv("reference/ceo_db/ceo_initial_data_equipments_tables/data__.tsv")?;
    let triggers = read_tsv("reference/ceo_db/ceo_initial_data_triggers_tables/data__.tsv")?;
    let perms = read_tsv("reference/ceo_db/ceo_initial_data_scripted_permissions_tables/data__.tsv")?;
    let mut template_has_rows: HashMap<String, usize> = HashMap::new();
    for tbl in [&active_ceos, &spawners, &equipments, &triggers, &perms] {
        for cols in tbl {
            if cols.len() < 2 { continue; }
            *template_has_rows.entry(cols[1].clone()).or_default() += 1;
        }
    }

    // Build fingerprints per (stage_template, parent_index) so we can detect divergence.
    let mut fingerprints: HashMap<String, HashMap<StageFingerprint, Vec<String>>> = HashMap::new();
    let mut diff_minus_1_examples: Vec<(String, Vec<u32>, Vec<u32>)> = Vec::new();

    for row in &rows {
        let parent_key = key_of_eid.get(&row.entity_id).cloned().unwrap_or_default();
        let empty = vec![];
        let tsv_stages = per_parent.get(&parent_key).unwrap_or(&empty);
        let bin_count = row.stages.len();
        let tsv_count = tsv_stages.len();

        if bin_count != tsv_count {
            if diff_minus_1_examples.len() < 8 {
                let tsv_idx_list: Vec<u32> = tsv_stages.iter().map(|(i, _)| *i).collect();
                let mut bin_filled: Vec<u32> = Vec::new();
                for (i, _) in row.stages.iter().enumerate() {
                    bin_filled.push(i as u32);
                }
                diff_minus_1_examples.push((parent_key.clone(), bin_filled, tsv_idx_list));
            }
            continue;
        }

        for (i, stage) in row.stages.iter().enumerate() {
            let (_stage_idx, template_key) = &tsv_stages[i];
            let fp = StageFingerprint {
                active_ceos: stage.active_ceos.iter().copied().collect(),
                spawners: stage.active_spawners.iter().copied().collect(),
                perms: stage.scripted_permissions.iter().copied().collect(),
                equips: stage.equipments.iter().map(|e| (
                    e.category_entity_id, e.slot_index,
                    e.equipped_ceo_entity_id,
                    match e.target { TargetLocation::Character => 0u8, TargetLocation::Faction => 1u8 },
                )).collect(),
                triggers: stage.triggers.iter().copied().collect(),
            };
            fingerprints.entry(template_key.clone()).or_default()
                .entry(fp).or_default()
                .push(parent_key.clone());
        }
    }

    // Report inconsistencies.
    let mut total_templates = 0;
    let mut inconsistent_templates = Vec::new();
    for (tmpl, fps) in &fingerprints {
        total_templates += 1;
        if fps.len() > 1 {
            inconsistent_templates.push((tmpl.clone(), fps.len(), fps.values().map(|v| v.len()).sum::<usize>()));
        }
    }
    println!("Templates observed: {}", total_templates);
    println!("Templates with inconsistent content across parents: {}", inconsistent_templates.len());
    for (i, (t, variants, total_refs)) in inconsistent_templates.iter().take(10).enumerate() {
        println!("  [{}] {} -- {} variants, {} parent refs", i, t, variants, total_refs);
    }
    if !inconsistent_templates.is_empty() {
        let (t, _, _) = &inconsistent_templates[0];
        let fps = &fingerprints[t];
        for (vi, (fp, parents)) in fps.iter().enumerate() {
            println!("    variant {}: ac={} sp={} eq={} tr={} perms={} parents=[{}{}]",
                vi, fp.active_ceos.len(), fp.spawners.len(),
                fp.equips.len(), fp.triggers.len(), fp.perms.len(),
                parents.iter().take(3).cloned().collect::<Vec<_>>().join(", "),
                if parents.len() > 3 { format!(", ... +{}", parents.len() - 3) } else { String::new() });
        }
    }

    println!("\n=== diff=-1 parents (binary missing stage that TSV has) ===");
    for (p, bin_filled, tsv_list) in &diff_minus_1_examples {
        println!("  {}", p);
        println!("    binary stage positions: {:?}", bin_filled);
        println!("    TSV stage_idx list: {:?}", tsv_list);
        if let Some(stages) = per_parent.get(p) {
            for (idx, key) in stages {
                let rows_for_template = template_has_rows.get(key).copied().unwrap_or(0);
                println!("      stage_idx={} -> {} (junction rows: {})", idx, key, rows_for_template);
            }
        }
    }

    Ok(())
}
