/// Categorize the 42 REF-only + 22 OURS-only rows for
/// ceo_equipment_manager_all_possible_ceos_tables. Goal: find a
/// pattern (empty groups? naming convention? something else) we can
/// exploit to close the 10% gap.
use anyhow::Result;
use ccd_reverse::{parse_bytes, esf, decode_ceo_group_populate_tree};
use std::collections::{HashMap, HashSet, BTreeMap};

fn main() -> Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();

    let group_rows = decode_ceo_group_populate_tree(&parsed, &bytes)?;
    let group_pop = parsed.populate_record("CEO_GROUP_TABLE_POPULATE").unwrap();
    let mut group_info: Vec<(String, HashSet<u32>)> = Vec::new();
    let mut group_key_to_idx: HashMap<String, usize> = HashMap::new();
    let mut ceo_eid_to_groups: HashMap<u32, Vec<usize>> = HashMap::new();
    for (gi, (row, ggroup)) in group_rows.iter().zip(group_pop.children.iter()).enumerate() {
        let key = match &ggroup[0] { esf::NodeType::Ascii(s) => s.clone(), _ => continue };
        let ceos: HashSet<u32> = row.ceos.iter().map(|e| e.ceo_entity_id).collect();
        for &c in &ceos { ceo_eid_to_groups.entry(c).or_default().push(gi); }
        group_key_to_idx.insert(key.clone(), gi);
        group_info.push((key, ceos));
    }

    let ref_tsv = std::fs::read_to_string(
        "reference/ceo_db/ceo_equipment_manager_all_possible_ceos_tables/data__.tsv")?;
    let mut ref_by_mgr: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in ref_tsv.lines().skip(2) {
        if line.trim().is_empty() { continue; }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 2 { continue; }
        ref_by_mgr.entry(cols[0].to_string()).or_default().push(cols[1].to_string());
    }

    let rec = parsed.populate_record("CEO_EQUIPMENT_MANAGER_TABLE_POPULATE").unwrap();

    // Aggregate stats across all managers.
    let mut ref_only_empty       = 0;  // ref-only group has 0 ceos
    let mut ref_only_redundant   = 0;  // ref-only group's ceos are fully covered by our chosen groups
    let mut ref_only_uncoverable = 0;  // ref-only group has ceos NOT in our all_ceos
    let mut ref_only_other       = 0;
    let mut ours_only_total      = 0;
    let mut ours_only_starting_eq = 0;  // ours-only key contains "_starting_equipment_"
    let mut ours_only_trigger    = 0;  // ours-only key contains "_trigger_"

    // Also collect: ref_only group keys (deduped) and their sizes.
    let mut all_ref_only: Vec<(String, String, usize, &'static str)> = Vec::new();

    for mgrpop in &rec.children {
        let mgr_key = match &mgrpop[0] { esf::NodeType::Ascii(s) => s.clone(), _ => continue };
        let inner = match &mgrpop[1] { esf::NodeType::Record(r) => r, _ => continue };
        let g = inner.children.first().unwrap();
        let all_ceos: HashSet<u32> = match &g[2] {
            esf::NodeType::AsciiArray(arr) => arr.iter()
                .filter_map(|s| slot_index.get(s.as_str()).copied()).collect(),
            _ => continue,
        };

        let candidate_idxs: Vec<usize> = all_ceos.iter()
            .filter_map(|c| ceo_eid_to_groups.get(c))
            .flat_map(|v| v.iter().copied())
            .collect::<HashSet<usize>>()
            .into_iter()
            .filter(|&gi| {
                let (name, ceos) = &group_info[gi];
                ceos.is_subset(&all_ceos) && !name.contains("_trigger_")
            })
            .collect();

        let mut uncovered: HashSet<u32> = all_ceos.clone();
        let mut chosen: Vec<usize> = Vec::new();
        while !uncovered.is_empty() {
            let best = candidate_idxs.iter().copied().max_by_key(|&gi| {
                group_info[gi].1.intersection(&uncovered).count()
            });
            let Some(gi) = best else { break; };
            let covered: Vec<u32> = group_info[gi].1.intersection(&uncovered).copied().collect();
            if covered.is_empty() { break; }
            for c in covered { uncovered.remove(&c); }
            chosen.push(gi);
        }

        let our_keys: HashSet<String> = chosen.iter()
            .map(|&gi| group_info[gi].0.clone()).collect();
        let chosen_ceos_union: HashSet<u32> = chosen.iter()
            .flat_map(|&gi| group_info[gi].1.iter().copied()).collect();

        let Some(ref_groups) = ref_by_mgr.get(&mgr_key) else { continue; };
        let ref_set: HashSet<String> = ref_groups.iter().cloned().collect();

        for rk in ref_set.difference(&our_keys) {
            let category = if let Some(&gi) = group_key_to_idx.get(rk) {
                let ceos = &group_info[gi].1;
                if ceos.is_empty() {
                    ref_only_empty += 1;
                    "EMPTY"
                } else if !ceos.is_subset(&all_ceos) {
                    ref_only_uncoverable += 1;
                    "UNCOVERABLE (ceos not in all_ceos)"
                } else if ceos.is_subset(&chosen_ceos_union) {
                    ref_only_redundant += 1;
                    "REDUNDANT (covered by our picks)"
                } else {
                    ref_only_other += 1;
                    "OTHER"
                }
            } else {
                ref_only_other += 1;
                "MISSING_IN_C0_27"
            };
            all_ref_only.push((mgr_key.clone(), rk.clone(),
                group_key_to_idx.get(rk).map(|&gi| group_info[gi].1.len()).unwrap_or(usize::MAX),
                category));
        }

        for ok in our_keys.difference(&ref_set) {
            ours_only_total += 1;
            if ok.contains("_starting_equipment_") { ours_only_starting_eq += 1; }
            if ok.contains("_trigger_") { ours_only_trigger += 1; }
        }
    }

    println!("=== REF-only categorization ===");
    println!("  EMPTY (0 ceos):              {ref_only_empty}");
    println!("  REDUNDANT (already covered): {ref_only_redundant}");
    println!("  UNCOVERABLE (ceos missing):  {ref_only_uncoverable}");
    println!("  OTHER:                        {ref_only_other}");
    println!("  TOTAL REF-only:              {}",
        ref_only_empty + ref_only_redundant + ref_only_uncoverable + ref_only_other);
    println!();
    println!("=== OURS-only categorization ===");
    println!("  Total:                       {ours_only_total}");
    println!("  Contains _starting_equipment_: {ours_only_starting_eq}");
    println!("  Contains _trigger_:          {ours_only_trigger}");
    println!();
    println!("=== ALL distinct REF-only group names (frequency) ===");
    let mut name_count: HashMap<String, usize> = HashMap::new();
    for (_, gk, _, _) in &all_ref_only { *name_count.entry(gk.clone()).or_default() += 1; }
    let mut names: Vec<_> = name_count.iter().collect();
    names.sort_by_key(|(_, n)| -(**n as i64));
    for (name, count) in &names {
        println!("  {}× {}", count, name);
    }
    Ok(())
}
