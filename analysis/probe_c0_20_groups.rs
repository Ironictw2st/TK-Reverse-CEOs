/// Validate that c0_20 g[2] all_ceos can be reverse-engineered into
/// the source `ceo_equipment_manager_all_possible_ceos_tables` rows
/// using the maximal-subset rule (same as permissions_groups).
use anyhow::Result;
use ccd_reverse::{parse_bytes, esf, decode_ceo_group_populate_tree};
use std::collections::{HashMap, HashSet, BTreeMap};

fn main() -> Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();

    // Build group_info: index → (key, ceo_set).
    let group_rows = decode_ceo_group_populate_tree(&parsed, &bytes)?;
    let group_pop = parsed.populate_record("CEO_GROUP_TABLE_POPULATE").unwrap();
    let mut group_info: Vec<(String, HashSet<u32>)> = Vec::new();
    let mut ceo_eid_to_groups: HashMap<u32, Vec<usize>> = HashMap::new();
    for (gi, (row, ggroup)) in group_rows.iter().zip(group_pop.children.iter()).enumerate() {
        let key = match &ggroup[0] {
            esf::NodeType::Ascii(s) => s.clone(), _ => continue,
        };
        let ceos: HashSet<u32> = row.ceos.iter().map(|e| e.ceo_entity_id).collect();
        for &c in &ceos { ceo_eid_to_groups.entry(c).or_default().push(gi); }
        group_info.push((key, ceos));
    }

    // Reference TSV: equipment_manager → set of include_ceo_groups.
    let ref_tsv = std::fs::read_to_string(
        "reference/ceo_db/ceo_equipment_manager_all_possible_ceos_tables/data__.tsv")?;
    let mut ref_by_mgr: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for line in ref_tsv.lines().skip(2) {
        if line.trim().is_empty() { continue; }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 2 { continue; }
        ref_by_mgr.entry(cols[0].to_string()).or_default().insert(cols[1].to_string());
    }
    println!("Reference: {} managers, {} total rows",
        ref_by_mgr.len(),
        ref_by_mgr.values().map(|s| s.len()).sum::<usize>());

    // Walk c0_20 and compute our predicted set per manager.
    let rec = parsed.populate_record("CEO_EQUIPMENT_MANAGER_TABLE_POPULATE").unwrap();
    let mut total_ours = 0;
    let mut perfect = 0;
    let mut near = 0;
    let mut diff_managers: Vec<(String, usize, usize, usize, usize)> = Vec::new();

    for mgrpop in &rec.children {
        let mgr_key = match &mgrpop[0] {
            esf::NodeType::Ascii(s) => s.clone(), _ => continue,
        };
        let inner = match &mgrpop[1] { esf::NodeType::Record(r) => r, _ => continue };
        let g = inner.children.first().unwrap();
        let all_ceos: HashSet<u32> = match &g[2] {
            esf::NodeType::AsciiArray(arr) => arr.iter()
                .filter_map(|s| slot_index.get(s.as_str()).copied()).collect(),
            _ => continue,
        };

        // Candidates: groups with ceos ⊆ all_ceos, EXCLUDING trigger-only
        // groups (asskit doesn't use these as include_ceo_group references).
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

        // Try: all maximal subsets (no greedy), with trigger groups
        // excluded. The asskit lists multiple overlapping/redundant
        // groups; maximal-subset captures them.
        let chosen: Vec<usize> = candidate_idxs.iter().filter(|&&gi| {
            let mine = &group_info[gi].1;
            !candidate_idxs.iter().any(|&oj| {
                oj != gi
                    && mine.is_subset(&group_info[oj].1)
                    && mine.len() < group_info[oj].1.len()
            })
        }).copied().collect();

        let our_keys: HashSet<String> = chosen.iter()
            .map(|&gi| group_info[gi].0.clone()).collect();
        total_ours += our_keys.len();

        let Some(ref_set) = ref_by_mgr.get(&mgr_key) else { continue; };
        let matching = our_keys.intersection(ref_set).count();
        let our_only = our_keys.difference(ref_set).count();
        let ref_only = ref_set.difference(&our_keys).count();
        if matching == ref_set.len() && our_keys.len() == ref_set.len() { perfect += 1; }
        else if our_only + ref_only <= 3 { near += 1; }
        if our_only + ref_only > 0 {
            diff_managers.push((mgr_key.clone(), our_keys.len(), ref_set.len(), our_only, ref_only));
        }
    }

    println!("\nTotal rows: ours={} ref={}",
        total_ours, ref_by_mgr.values().map(|s| s.len()).sum::<usize>());
    println!("Perfect managers: {}/{}", perfect, ref_by_mgr.len());
    println!("Near-perfect (≤3 diff): {}", near);
    println!("Managers with diffs: {}", diff_managers.len());

    // Show worst offenders.
    diff_managers.sort_by_key(|(_, _, _, oo, ro)| -((oo + ro) as i32));
    println!("\nWorst diff managers (sample):");
    for (mgr, ours, refn, oo, ro) in diff_managers.iter().take(10) {
        println!("  {} ours={} ref={} ours_only={} ref_only={}", mgr, ours, refn, oo, ro);
    }

    // Re-walk to show actual ref_only / our_only groups for one diff manager.
    let target = "3k_main_ceo_equip_manager_character_wood";
    println!("\n=== {} — detailed diff ===", target);
    for mgrpop in &rec.children {
        let mgr_key = match &mgrpop[0] {
            esf::NodeType::Ascii(s) => s.as_str(), _ => continue,
        };
        if mgr_key != target { continue; }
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
            .filter(|&gi| group_info[gi].1.is_subset(&all_ceos))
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

        let our_keys: HashSet<String> = chosen.iter().map(|&gi| group_info[gi].0.clone()).collect();
        let ref_set = ref_by_mgr.get(target).unwrap();

        println!("All_ceos has {} entries; {} candidate groups (⊆ all_ceos)",
            all_ceos.len(), candidate_idxs.len());
        println!("REF-only ({}):", ref_set.difference(&our_keys).count());
        for k in ref_set.difference(&our_keys) {
            // Find size of this group's ceo set.
            let sz = group_info.iter().find(|(name, _)| name == k).map(|(_, s)| s.len()).unwrap_or(0);
            println!("    {} ({} ceos)", k, sz);
        }
        println!("OURS-only ({}):", our_keys.difference(ref_set).count());
        for k in our_keys.difference(ref_set) {
            let sz = group_info.iter().find(|(name, _)| name == k).map(|(_, s)| s.len()).unwrap_or(0);
            println!("    {} ({} ceos)", k, sz);
        }
    }
    Ok(())
}
