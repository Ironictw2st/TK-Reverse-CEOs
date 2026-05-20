//! Build a B.ccd that differs from `reference/ceo_data.ccd` on
//! exactly one c0_27 row's `ceos` junction (reversed order).
//! Used as the right-hand side when test-driving the GUI's c0_27
//! merge end-to-end.

use ccd_reverse::{
    parse_bytes, decode_ceo_group_populate,
    tsv_to_ccd_with_overrides, MergeOverrides, CeoGroupJunctions,
};
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let ref_path = Path::new("reference/ceo_data.ccd");
    let ref_db   = Path::new("reference/ceo_db");
    let out_path = Path::new("b_test_c0_27.ccd");

    let bytes = std::fs::read(ref_path)?;
    let parsed = parse_bytes(&bytes)?;
    let section = parsed.populate_by_table_idx(0x27)
        .ok_or_else(|| anyhow::anyhow!("no c0_27 section"))?;
    let decoded = decode_ceo_group_populate(&bytes, section)?;

    // Pick the first group with >= 2 ceos. Reverse its ceos list.
    let target = decoded.iter().find(|r| r.ceos.len() >= 2)
        .ok_or_else(|| anyhow::anyhow!("no c0_27 group with >= 2 ceos"))?;
    let mut reversed = target.ceos.clone();
    reversed.reverse();

    let mut overrides = MergeOverrides::default();
    overrides.ceo_group_junctions.insert(target.entity_id, CeoGroupJunctions {
        ceos: reversed,
        spawners: target.spawners.clone(),
    });

    let b_bytes = tsv_to_ccd_with_overrides(&bytes, ref_db, &overrides)?;
    std::fs::write(out_path, &b_bytes)?;

    println!("Wrote {} bytes to {}", b_bytes.len(), out_path.display());
    println!("Modified group: entity_id={}, ceos.len()={} (reversed)",
        target.entity_id, target.ceos.len());

    // Sanity: byte-diff summary.
    let diffs: Vec<usize> = bytes.iter().zip(b_bytes.iter())
        .enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
    println!("Total byte differences: {}", diffs.len());
    if let (Some(&first), Some(&last)) = (diffs.first(), diffs.last()) {
        println!("Diff range: 0x{:08x} .. 0x{:08x}", first, last);
        let in_c0_27 = section.records_offset .. section.records_offset + section.block_size;
        let all_inside = diffs.iter().all(|i| in_c0_27.contains(i));
        println!("All diffs inside c0_27 section ({:08x}..{:08x})? {}",
            in_c0_27.start, in_c0_27.end, all_inside);
    }

    Ok(())
}
