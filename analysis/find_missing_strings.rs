// Find strings in reference's pool that aren't in tests/ref_out's pool.
// Categorize by prefix to identify which TSV table likely owns them.

use anyhow::Result;
use ccd_reverse::parse_bytes;
use std::collections::{HashMap, HashSet};
use std::fs;

fn main() -> Result<()> {
    let ref_bytes = fs::read("reference/ceo_data.ccd")?;
    let out_bytes = fs::read("tests/ref_out/ceo_data.ccd")?;
    let p_ref = parse_bytes(&ref_bytes)?;
    let p_out = parse_bytes(&out_bytes)?;

    let ref_strings: HashSet<String> = p_ref.esf_tree.utf8_slot_index().keys()
        .map(|s| s.to_string()).collect();
    let out_strings: HashSet<String> = p_out.esf_tree.utf8_slot_index().keys()
        .map(|s| s.to_string()).collect();

    println!("Reference pool: {} strings", ref_strings.len());
    println!("tests/ref_out pool: {} strings", out_strings.len());

    let missing: Vec<&String> = ref_strings.difference(&out_strings).collect();
    let extra: Vec<&String> = out_strings.difference(&ref_strings).collect();

    println!("\nStrings in reference but NOT in tests/ref_out: {}", missing.len());
    println!("Strings in tests/ref_out but NOT in reference: {}", extra.len());
    if !extra.is_empty() {
        println!("--- extras ---");
        for s in extra.iter().take(10) { println!("  {}", s); }
    }

    // Categorize missing strings by prefix pattern.
    let mut buckets: HashMap<&'static str, Vec<&String>> = HashMap::new();
    for s in &missing {
        let bucket = if s.starts_with("ceo_nodes_title_") { "ceo_nodes_title_*" }
            else if s.starts_with("ceo_nodes_description_") { "ceo_nodes_description_*" }
            else if s.starts_with("ceo_thresholds_localised_name_") { "ceo_thresholds_localised_name_*" }
            else if s.starts_with("ceo_thresholds_localised_description_") { "ceo_thresholds_localised_description_*" }
            else if s.starts_with("ceo_categories_localised_name_") { "ceo_categories_localised_name_*" }
            else if s.starts_with("ceo_rarities_localised_name_") { "ceo_rarities_localised_name_*" }
            else if s.starts_with("ceo_groups_localised_") { "ceo_groups_localised_*" }
            else if s.starts_with("ceos_localised_") { "ceos_localised_*" }
            else if s.starts_with("ceo_main_initial_data_") { "ceo_main_initial_data_*" }
            else if s.starts_with("3k_main_ceo_initial_data_stage_") { "3k_main_ceo_initial_data_stage_*" }
            else if s.starts_with("3k_dlc04_ceo_initial_data_stage_") { "3k_dlc04_ceo_initial_data_stage_*" }
            else if s.starts_with("3k_dlc05_ceo_initial_data_stage_") { "3k_dlc05_ceo_initial_data_stage_*" }
            else if s.starts_with("3k_dlc06_initial_data_stage_") { "3k_dlc06_initial_data_stage_*" }
            else if s.starts_with("3k_dlc06_ceo_initial_data_stage_") { "3k_dlc06_ceo_initial_data_stage_*" }
            else if s.starts_with("3k_ytr_ceo_initial_data_stage_") { "3k_ytr_ceo_initial_data_stage_*" }
            else if s.starts_with("3k_main_ceo_initial_data_") { "3k_main_ceo_initial_data_* (non-stage)" }
            else if s.starts_with("3k_dlc") && s.contains("_ceo_initial_data") { "3k_dlc*_ceo_initial_data_* (non-stage)" }
            else if s.starts_with("3k_") && s.contains("_initial_data_") { "other_initial_data_*" }
            else if s.starts_with("3k_") && s.contains("_main_") { "3k_main_other_*" }
            else { "OTHER" };
        buckets.entry(bucket).or_default().push(s);
    }

    let mut sorted: Vec<_> = buckets.iter().collect();
    sorted.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (bucket, items) in &sorted {
        println!("\n  [{:>5}] {}", items.len(), bucket);
        for s in items.iter().take(5) {
            println!("           {}", s);
        }
        if items.len() > 5 {
            println!("           ... +{} more", items.len() - 5);
        }
    }

    Ok(())
}
