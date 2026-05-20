// Find the first stage where re-encoding from the new shared-key extract
// diverges from the reference.

use anyhow::Result;
use ccd_reverse::*;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

fn main() -> Result<()> {
    let ref_bytes = fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&ref_bytes)?;
    let dir = std::env::temp_dir().join("ceo_db_synth3");
    let rows = synthesize_ceo_initial_data_rows(
        &parsed, &ref_bytes, &dir)?;
    let ref_rows = decode_ceo_initial_data_populate_tree(&parsed, &ref_bytes)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let key_of_eid: HashMap<u32, String> = slot_index.iter()
        .map(|(k, v)| (*v, k.to_string())).collect();

    println!("synth rows: {}, ref rows: {}", rows.len(), ref_rows.len());

    let mut diffs = 0;
    for (i, (synth, refr)) in rows.iter().zip(ref_rows.iter()).enumerate() {
        let parent = key_of_eid.get(&synth.entity_id).cloned().unwrap_or_default();
        if synth.entity_id != refr.entity_id {
            println!("row {}: entity_id mismatch synth={} ref={}", i, synth.entity_id, refr.entity_id);
            return Ok(());
        }
        if synth.stages.len() != refr.stages.len() {
            println!("row {} ({}): stage count synth={} ref={}", i, parent, synth.stages.len(), refr.stages.len());
            diffs += 1;
            if diffs > 5 { return Ok(()); }
            continue;
        }
        for (si, (s, r)) in synth.stages.iter().zip(refr.stages.iter()).enumerate() {
            if s.active_ceos != r.active_ceos
                || s.active_spawners != r.active_spawners
                || s.scripted_permissions != r.scripted_permissions
                || s.equipments != r.equipments
                || s.triggers != r.triggers
            {
                println!("\nrow {} parent={} stage={}", i, parent, si);
                println!("  ref ac={:?}", r.active_ceos);
                println!("  syn ac={:?}", s.active_ceos);
                println!("  ref sp={:?}", r.active_spawners);
                println!("  syn sp={:?}", s.active_spawners);
                println!("  ref pm len={}", r.scripted_permissions.len());
                println!("  syn pm len={}", s.scripted_permissions.len());
                if r.scripted_permissions != s.scripted_permissions {
                    println!("  ref pm: {:?}", r.scripted_permissions);
                    println!("  syn pm: {:?}", s.scripted_permissions);
                }
                if r.triggers != s.triggers {
                    println!("  ref tr: {:?}", r.triggers);
                    println!("  syn tr: {:?}", s.triggers);
                }
                if r.equipments != s.equipments {
                    println!("  ref eq: {:?}", r.equipments);
                    println!("  syn eq: {:?}", s.equipments);
                }
                println!("  syn raw_body empty? {}", s.raw_body.is_empty());
                diffs += 1;
                if diffs > 5 { return Ok(()); }
            }
        }
    }
    println!("Total diffs: {}", diffs);
    Ok(())
}
