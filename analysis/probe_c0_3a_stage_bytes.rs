// Dump raw bytes of a few c0_3a stages with various sub-block populations
// to understand the per-sub-block byte layout.

use anyhow::Result;
use ccd_reverse::{decode_ceo_initial_data_populate_tree, parse_bytes};
use std::collections::HashMap;
use std::fs;

fn main() -> Result<()> {
    let bytes = fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let rows = decode_ceo_initial_data_populate_tree(&parsed, &bytes)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    let key_of_eid: HashMap<u32, String> = slot_index.iter()
        .map(|(k, v)| (*v, k.to_string())).collect();

    // Find some interesting stages.
    let mut printed = 0;
    for row in &rows {
        let parent_key = key_of_eid.get(&row.entity_id).cloned().unwrap_or_default();
        for (i, stage) in row.stages.iter().enumerate() {
            if printed >= 8 { return Ok(()); }
            let pop = format!("ac={} as={} sp={} eq={} tr={}",
                stage.active_ceos.len(), stage.active_spawners.len(),
                stage.scripted_permissions.len(), stage.equipments.len(),
                stage.triggers.len());
            // Pick stages with interesting content
            let should_print = match printed {
                0 => stage.scripted_permissions.len() == 3 && stage.active_ceos.is_empty() && stage.equipments.is_empty(),
                1 => stage.active_ceos.len() == 1 && stage.scripted_permissions.is_empty() && stage.equipments.is_empty() && stage.triggers.is_empty(),
                2 => stage.active_spawners.len() == 1 && stage.equipments.is_empty(),
                3 => stage.equipments.len() == 1,
                4 => stage.triggers.len() == 1 && stage.active_ceos.is_empty() && stage.equipments.is_empty(),
                5 => stage.active_ceos.is_empty() && stage.active_spawners.is_empty() && stage.scripted_permissions.is_empty() && stage.equipments.is_empty() && stage.triggers.is_empty(),
                6 => stage.active_ceos.len() == 2 && stage.equipments.is_empty(),
                7 => stage.equipments.len() == 3,
                _ => false,
            };
            if !should_print { continue; }

            println!("\n=== parent={} stage={} ({}) raw_body={} bytes ===",
                parent_key, i, pop, stage.raw_body.len());
            // Hex dump with offsets
            for chunk_start in (0..stage.raw_body.len()).step_by(16) {
                let end = (chunk_start + 16).min(stage.raw_body.len());
                let hex: Vec<String> = stage.raw_body[chunk_start..end].iter().map(|b| format!("{:02x}", b)).collect();
                let ascii: String = stage.raw_body[chunk_start..end].iter()
                    .map(|b| if (*b >= 0x20 && *b < 0x7f) { *b as char } else { '.' })
                    .collect();
                println!("  {:04x}: {:<48} | {}", chunk_start, hex.join(" "), ascii);
            }
            printed += 1;
        }
    }

    Ok(())
}
