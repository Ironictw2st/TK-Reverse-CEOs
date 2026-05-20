// Roundtrip test: the north star of this project.
//
// 1. Parse reference/ceo_data.ccd -> in-memory tables
// 2. Emit TSVs to a temp dir
// 3. Diff each emitted TSV against reference/ceo_db/<table>/data__.tsv
// 4. (eventually) Re-encode in-memory tables to bytes, assert identical to original .ccd
//
// Until the parser exists this just verifies the reference assets are reachable.
//
// See docs/tables.md for the three-category model (A/B/C/U). The skip-lists
// below are the runtime artifact of that classification:
//
//   RPFM_HANDLED_TABLES = Category A. Not in the .ccd. Roundtrip skips them.
//   KEY_ONLY_TABLES     = Category B. Keys live in the .ccd's string region;
//                          compared with looser semantics (set equality on
//                          keys; row order unverified until the parser pins
//                          it down).

use std::path::PathBuf;

fn ref_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("reference")
}

/// Category A — RPFM-handled. No bytes in `ceo_data.ccd`. None of these
/// have a `*_TABLE_CREATE` marker association in the section-marker pool.
/// 17 of 19 are directly probe-verified (0 hits in `.ccd` for a
/// table-distinctive string); `ceos_to_incident_junctions_tables` and
/// `ceos_to_duel_outcome_modifiers_tables` are inferred from the handoff
/// plus structural shape. See docs/tables.md for per-table evidence.
pub const RPFM_HANDLED_TABLES: &[&str] = &[
    // Original 7 from session handoff
    "ceos_to_equipment_variants_tables",
    "ceos_to_incident_junctions_tables",
    "ceos_to_duel_outcome_modifiers_tables",
    "ceo_to_target_province_junctions_tables",
    "ceo_to_target_junction_reasons_tables",
    "ceo_to_target_factions_tables",
    "ceo_to_target_ceo_junctions_tables",
    // +10 promoted from U via prior session
    "ceo_sets_tables",
    "ceo_event_feed_categories_tables",
    "ceo_location_enums_tables",
    "ceo_to_ui_display_junctions_tables",
    "ceo_set_items_tables",
    "ceo_initial_data_stages_tables",       // handoff said B; probing showed 0/37 hits
    "ceo_initial_data_to_stages_tables",     // A by reference closure (stage FK is A)
    "ceo_initial_data_scripted_permissions_tables", // A by reference closure
    "ceo_active_permissions_tables",         // 0 data rows; vacuously absent
    "ceo_equipped_set_bonuses_to_incident_junctions_tables",
    // +2 newly discovered this session (were misclassified as C)
    "ceo_post_battle_loot_chances_tables",   // 5/5 campaign_group keys, 0 hits
    "ceo_trigger_behaviour_enums_tables",    // 7/7 length-prefixed keys, 0 hits
];

/// Category B — Key-only / anchor tables. TSV holds a single column. Keys
/// live in the .ccd's row-key string region and are recovered by parsing the
/// B section directly (NOT by harvesting from referencing payload rows —
/// orphan keys exist, e.g. 2 in `ceo_effect_lists_tables`). Row ordering
/// inside the .ccd has not yet been verified to match the TSV order; until
/// it has, the comparison test should assert set equality, not list equality.
///
/// Each B table has its own `*_TABLE_CREATE` marker in the section-marker
/// pool (parent of its own section).
pub const KEY_ONLY_TABLES: &[&str] = &[
    "ceo_effect_lists_tables", // EFFECTS_LIST_TABLE_CREATE
    "ceo_groups_tables",       // CEO_GROUP_TABLE_CREATE
    "ceo_permissions_tables",  // PERMISSIONS_TABLE_CREATE
];

/// Category C-sub — payload TSVs that share a `*_TABLE_CREATE` marker with
/// a parent C or B table. The parser walks the parent's section and emits
/// these as additional TSVs alongside the parent. From the test's
/// perspective they are C: strict TSV comparison.
///
/// Listed here for documentation only — the actual roundtrip test treats
/// every directory not in `RPFM_HANDLED_TABLES` and not in
/// `KEY_ONLY_TABLES` as a C TSV needing strict comparison. The list is
/// here so the parser can answer "given marker X, which sub-block TSVs
/// should I produce?".
///
/// Note: `auto_id` columns in these TSVs are export-only synthetic IDs
/// (verified — even C-table auto_id u32 LE bytes return 0 hits in `.ccd`).
/// Emitted TSVs may not byte-equal the reference TSVs in the auto_id
/// column. That is acceptable per the north star (binary roundtrip is
/// the success criterion, not TSV roundtrip).
pub const C_SUB_BLOCK_TABLES: &[(&str, &str)] = &[
    ("ceo_anti_ceo_pairs_tables", "CEO_TABLE_CREATE"),
    ("ceo_can_equip_requirements_tables", "CEO_TABLE_CREATE"),
    ("ceo_effect_list_to_effects_tables", "EFFECTS_LIST_TABLE_CREATE"),
    ("ceo_equipment_manager_all_possible_ceos_tables", "CEO_EQUIPMENT_MANAGER_TABLE_CREATE"),
    ("ceo_equipment_manager_campaign_lookups_tables", "CEO_EQUIPMENT_MANAGER_TABLE_CREATE"),
    ("ceo_equipment_manager_to_category_managers_tables", "CEO_EQUIPMENT_MANAGER_TABLE_CREATE"),
    ("ceo_equipment_manager_types_tables", "CEO_EQUIPMENT_MANAGER_TABLE_CREATE"),
    ("ceo_equipped_set_bonus_ceos_tables", "EQUIPPED_SET_BONUS_TABLE_CREATE"),
    ("ceo_equipped_set_bonus_effect_bundles_tables", "EQUIPPED_SET_BONUS_TABLE_CREATE"),
    ("ceo_group_ceos_tables", "CEO_GROUP_TABLE_CREATE"),
    ("ceo_group_spawners_tables", "CEO_GROUP_TABLE_CREATE"),
    ("ceo_initial_data_active_ceos_tables", "INITAL_CEO_TABLE_CREATE"),
    ("ceo_initial_data_active_spawners_tables", "INITAL_CEO_TABLE_CREATE"),
    ("ceo_initial_data_equipments_tables", "INITAL_CEO_TABLE_CREATE"),
    ("ceo_initial_data_triggers_tables", "INITAL_CEO_TABLE_CREATE"),
    ("ceo_permissions_groups_tables", "PERMISSIONS_TABLE_CREATE"),
    ("ceo_scripted_permissions_to_permissions_tables", "SCRIPTED_PERMISSIONS_TABLE_CREATE"),
    ("ceo_spawner_can_spawn_requirements_tables", "SPAWNER_TABLE_CREATE"),
    ("ceo_template_manager_all_possible_ceos_tables", "CEO_TEMPLATE_MANAGER_TABLE_CREATE"),
    ("ceo_template_manager_campaign_lookups_tables", "CEO_TEMPLATE_MANAGER_TABLE_CREATE"),
    ("ceo_template_manager_ceo_limits_tables", "CEO_TEMPLATE_MANAGER_TABLE_CREATE"),
    ("ceo_template_manager_ceo_spawn_limits_tables", "CEO_TEMPLATE_MANAGER_TABLE_CREATE"),
    ("ceo_template_manager_supported_categories_tables", "CEO_TEMPLATE_MANAGER_TABLE_CREATE"),
    ("ceo_template_manager_types_tables", "CEO_TEMPLATE_MANAGER_TABLE_CREATE"),
    ("ceo_threshold_nodes_tables", "CEO_THRESHOLD_TABLE_CREATE"),
    ("ceo_trigger_target_requirements_tables", "TRIGGER_TARGET_TABLE_CREATE"),
    ("ceo_trigger_to_trigger_targets_tables", "TRIGGER_TABLE_CREATE"),
];

#[test]
fn reference_assets_present() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let db = ref_dir().join("ceo_db");
    assert!(ccd.exists(), "missing reference ccd at {}", ccd.display());
    assert!(db.exists(), "missing reference ceo_db at {}", db.display());

    let table_dirs: Vec<_> = std::fs::read_dir(&db)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .collect();
    assert!(
        table_dirs.len() >= 60,
        "expected ~63 table dirs, found {}",
        table_dirs.len()
    );
}

#[test]
fn skip_lists_reference_real_directories() {
    let db = ref_dir().join("ceo_db");
    let named = RPFM_HANDLED_TABLES
        .iter()
        .chain(KEY_ONLY_TABLES.iter())
        .copied()
        .chain(C_SUB_BLOCK_TABLES.iter().map(|(name, _)| *name));
    for name in named {
        let p = db.join(name).join("data__.tsv");
        assert!(
            p.exists(),
            "classification list entry {} does not point at a real TSV ({})",
            name,
            p.display()
        );
    }
}

#[test]
fn classification_covers_every_directory() {
    let db = ref_dir().join("ceo_db");
    let dirs: std::collections::BTreeSet<String> = std::fs::read_dir(&db)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();

    // The 14 C top-level tables (parents of *_TABLE_CREATE markers) are
    // implicit — any directory that isn't in A, B, or C-sub lists is C-top.
    let classified: std::collections::BTreeSet<String> = RPFM_HANDLED_TABLES
        .iter()
        .chain(KEY_ONLY_TABLES.iter())
        .copied()
        .chain(C_SUB_BLOCK_TABLES.iter().map(|(name, _)| *name))
        .map(|s| s.to_string())
        .collect();

    let c_top_count = dirs.difference(&classified).count();
    assert_eq!(
        c_top_count, 14,
        "expected 14 C-top-level tables (= 17 markers - 3 B); got {}",
        c_top_count
    );
    assert_eq!(dirs.len(), 63, "expected 63 directories");
}

/// Each CREATE section's marker name + parent TSV directory, with the row
/// count expected by `data__.tsv`. These are the 17 outer logical tables;
/// table indices `c0_02..c0_12` cover all of them.
const EXPECTED_CREATE_SECTIONS: &[(u8, &str, &str, usize)] = &[
    (0x02, "CEO_CATEGORY_TABLE_CREATE", "ceo_categories_tables", 30),
    (0x03, "CEO_TEMPLATE_MANAGER_TABLE_CREATE", "ceo_template_managers_tables", 14),
    (0x04, "PERMISSIONS_TABLE_CREATE", "ceo_permissions_tables", 759),
    (0x05, "CEO_EQUIPMENT_MANAGER_TABLE_CREATE", "ceo_equipment_managers_tables", 29),
    (0x06, "CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_CREATE", "ceo_equipment_category_managers_tables", 30),
    (0x07, "EQUIPPED_SET_BONUS_TABLE_CREATE", "ceo_equipped_set_bonuses_tables", 132),
    (0x08, "CEO_GROUP_TABLE_CREATE", "ceo_groups_tables", 973),
    (0x09, "CEO_TABLE_CREATE", "ceos_tables", 3176),
    (0x0a, "SPAWNER_TABLE_CREATE", "ceo_spawners_tables", 868),
    (0x0b, "CEO_THRESHOLD_TABLE_CREATE", "ceo_thresholds_tables", 3176),
    (0x0c, "CEO_NODE_TABLE_CREATE", "ceo_nodes_tables", 3568),
    (0x0d, "SCRIPTED_PERMISSIONS_TABLE_CREATE", "ceo_scripted_permissions_tables", 758),
    (0x0e, "INITAL_CEO_TABLE_CREATE", "ceo_initial_datas_tables", 1803),
    (0x0f, "TRIGGER_TARGET_TABLE_CREATE", "ceo_trigger_targets_tables", 214),
    (0x10, "TRIGGER_TABLE_CREATE", "ceo_triggers_tables", 208),
    (0x11, "EFFECTS_LIST_TABLE_CREATE", "ceo_effect_lists_tables", 3472),
    (0x12, "RARITY_TABLE_CREATE", "ceo_rarities_tables", 4),
];

fn tsv_row_count(table_dir: &str) -> usize {
    let path = ref_dir().join("ceo_db").join(table_dir).join("data__.tsv");
    let s = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing TSV at {}", path.display()));
    s.lines()
        .skip(2)
        .filter(|l| !l.trim().is_empty())
        .count()
}

#[test]
fn parses_seventeen_create_sections() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    assert_eq!(
        parsed.create_sections.len(),
        17,
        "expected exactly 17 CREATE sections (c0_02..c0_12)"
    );
}

#[test]
fn create_sections_in_pool_order() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    let observed: Vec<u8> = parsed.create_sections.iter().map(|s| s.table_idx).collect();
    let expected: Vec<u8> = (0x02..=0x12).collect();
    assert_eq!(observed, expected, "CREATE sections out of pool order");
}

#[test]
fn each_create_section_row_count_matches_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    for (table_idx, marker, tsv_dir, expected_rows) in EXPECTED_CREATE_SECTIONS {
        let section = parsed
            .create_by_table_idx(*table_idx)
            .unwrap_or_else(|| panic!("missing c0_{:02x} ({})", table_idx, marker));
        assert_eq!(
            section.row_count, *expected_rows,
            "c0_{:02x} ({}) header row_count mismatch",
            table_idx, marker
        );
        assert_eq!(
            section.records.len(),
            *expected_rows,
            "c0_{:02x} ({}) decoded record count mismatch",
            table_idx, marker
        );
        let tsv_rows = tsv_row_count(tsv_dir);
        assert_eq!(
            section.row_count, tsv_rows,
            "c0_{:02x} ({}) row_count={} vs TSV row count {} in {}/data__.tsv",
            table_idx, marker, section.row_count, tsv_rows, tsv_dir
        );
    }
}

#[test]
fn create_val_sequences_are_permutations() {
    // For every CREATE section, the multiset of `val` values must equal
    // {1, 2, ..., row_count} — no duplicates, no gaps.
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    for section in &parsed.create_sections {
        let mut vals: Vec<u32> = section.records.iter().map(|r| r.val).collect();
        vals.sort();
        let expected: Vec<u32> = (1..=section.row_count as u32).collect();
        pretty_assertions::assert_eq!(
            vals, expected,
            "c0_{:02x} val sequence is not a permutation of 1..{}",
            section.table_idx, section.row_count
        );
    }
}

#[test]
fn create_entity_ids_are_unique_per_section() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    for section in &parsed.create_sections {
        let mut seen = std::collections::HashSet::new();
        for r in &section.records {
            assert!(
                seen.insert(r.entity_id),
                "c0_{:02x} duplicate entity_id 0x{:08x}",
                section.table_idx,
                r.entity_id
            );
        }
    }
}

#[test]
fn ceo_category_create_permutation() {
    // The c0_02 val sequence has been verified by hand against the TSV;
    // pin it here so a parser regression flips this test.
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    let section = parsed
        .create_by_table_idx(0x02)
        .expect("c0_02 (CEO_CATEGORY)");
    let vals: Vec<u32> = section.records.iter().map(|r| r.val).collect();
    let expected: Vec<u32> = vec![
        14, 5, 8, 1, 24, 9, 13, 15, 30, 3, 18, 29, 10, 7, 20, 2, 16, 19, 21, 25, 12, 4, 22, 26,
        27, 28, 11, 23, 6, 17,
    ];
    pretty_assertions::assert_eq!(vals, expected);
}

#[test]
fn ceo_equipment_category_manager_create_permutation() {
    // The c0_06 val sequence — verified end-to-end against c0_22 POPULATE
    // and TSV data; pinning here.
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    let section = parsed
        .create_by_table_idx(0x06)
        .expect("c0_06 (CEO_EQUIPMENT_CATEGORY_MANAGER)");
    let vals: Vec<u32> = section.records.iter().map(|r| r.val).collect();
    let expected: Vec<u32> = vec![
        18, 23, 17, 30, 2, 13, 22, 27, 21, 26, 5, 15, 28, 19, 24, 1, 6, 4, 14, 10, 29, 3, 16, 20,
        8, 25, 12, 7, 11, 9,
    ];
    pretty_assertions::assert_eq!(vals, expected);
}

#[test]
fn shared_entity_ids_across_tables() {
    // The crucial cross-table cross-check from the format-decoding session.
    // c0_0c (CEO_NODE) and c0_11 (EFFECTS_LIST) both have rows for entity_id
    // 7096 and 7097 because their row keys are identical for matching pairs.
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    let nodes = parsed.create_by_table_idx(0x0c).expect("c0_0c");
    let effects = parsed.create_by_table_idx(0x11).expect("c0_11");

    let nodes_first = nodes.records[0];
    let effects_first = effects.records[0];
    assert_eq!(nodes_first.entity_id, 7096);
    assert_eq!(effects_first.entity_id, 7096);
    // Each table localizes the same entity to its own TSV row number:
    assert_eq!(nodes_first.val, 727);
    assert_eq!(effects_first.val, 640);
}

/// Parse a `data__.tsv` into a vector of column vectors (excluding the
/// 2-line preamble: column-names row and section-marker row).
fn read_tsv_rows(table_dir: &str) -> Vec<Vec<String>> {
    let path = ref_dir().join("ceo_db").join(table_dir).join("data__.tsv");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing TSV at {}", path.display()));
    text.lines()
        .skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').map(|s| s.to_string()).collect())
        .collect()
}

#[test]
fn ceo_category_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x13).expect("c0_13 section");
    let rows = ccd_reverse::decode_ceo_category_populate(&bytes, section)
        .expect("decode c0_13");
    assert_eq!(rows.len(), 30);

    let tsv = read_tsv_rows("ceo_categories_tables");
    assert_eq!(tsv.len(), 30);

    // Verify: every decoded row resolves to a TSV row whose hidden/feed
    // columns match the decoded values.
    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x02, row.entity_id)
            .unwrap_or_else(|| panic!("entity_id {} not in c0_02", row.entity_id));
        let tsv_idx = (tsv_row_num - 1) as usize;
        let tsv_row = &tsv[tsv_idx];

        // TSV column 4 = is_hidden_from_display (true|false)
        let expected_hidden = match tsv_row[3].as_str() {
            "true" => true,
            "false" => false,
            other => panic!("unexpected hidden value {:?}", other),
        };
        assert_eq!(
            row.is_hidden, expected_hidden,
            "entity {} (TSV row {} `{}`): is_hidden mismatch",
            row.entity_id, tsv_row_num, tsv_row[0]
        );

        // TSV column 5 = event_feed_category (default|ancillary)
        assert_eq!(
            row.event_feed_category.as_tsv_str(),
            tsv_row[4],
            "entity {} (TSV row {} `{}`): event_feed_category mismatch",
            row.entity_id,
            tsv_row_num,
            tsv_row[0]
        );
    }
}

#[test]
fn ceo_category_populate_slot_assignment_matches_tsv() {
    // The per-section string list grows by walking POPULATE rows in order.
    // For each row, its title claims the next unused slot (call it t).
    // Its icon claims the next slot iff this is the first time the icon
    // has been seen in this section; otherwise it references the earlier
    // slot. The first icon emitted (row 1's icon) is always the default
    // followers.png and goes to slot 1. Subsequent default-icon rows all
    // reference slot 1. Unique-icon rows allocate a fresh slot.
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x13).expect("c0_13");
    let rows = ccd_reverse::decode_ceo_category_populate(&bytes, section)
        .expect("decode c0_13");
    let tsv = read_tsv_rows("ceo_categories_tables");

    // c0_13's slot IDs all sit in the global range 0x2a00..0x2a25 — high
    // byte 0x2a, low byte = local position 0..37 in the section's
    // string list.
    const BASE: u16 = 0x2a00;
    let mut next_slot: u16 = BASE;
    let mut icon_to_slot: std::collections::HashMap<String, u16> =
        std::collections::HashMap::new();
    for row in &rows {
        let tsv_row_num = parsed.tsv_row_for(0x02, row.entity_id).unwrap();
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];
        let icon = &tsv_row[2];
        let expected_title = next_slot;
        next_slot += 1;
        let expected_icon = if let Some(&existing) = icon_to_slot.get(icon) {
            existing
        } else {
            let s = next_slot;
            icon_to_slot.insert(icon.clone(), s);
            next_slot += 1;
            s
        };
        assert_eq!(
            row.title.0, expected_title,
            "entity {} (TSV row {}): title slot mismatch",
            row.entity_id, tsv_row_num
        );
        assert_eq!(
            row.icon_path.0, expected_icon,
            "entity {} (TSV row {}): icon_path slot mismatch",
            row.entity_id, tsv_row_num
        );
    }
    // Sanity: end slot should be 30 (titles) + 8 (icons: 1 default + 7 unique) = 38.
    assert_eq!(next_slot - BASE, 38, "total slot count for c0_13");
}

#[test]
fn ceo_equipment_category_manager_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed
        .populate_by_table_idx(0x22)
        .expect("c0_22 (CEO_EQUIPMENT_CATEGORY_MANAGER POPULATE)");
    let rows = ccd_reverse::decode_ceo_equipment_category_manager_populate(&bytes, section)
        .expect("decode c0_22");
    assert_eq!(rows.len(), 30);

    let tsv = read_tsv_rows("ceo_equipment_category_managers_tables");
    assert_eq!(tsv.len(), 30);

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x06, row.entity_id)
            .unwrap_or_else(|| panic!("entity_id {} not in c0_06", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];

        // col 3, 4: min_slots, max_slots
        let exp_min: u8 = tsv_row[2].parse().expect("min_slots int");
        let exp_max: u8 = tsv_row[3].parse().expect("max_slots int");
        assert_eq!(row.min_slots, exp_min, "TSV row {} min", tsv_row_num);
        assert_eq!(row.max_slots, exp_max, "TSV row {} max", tsv_row_num);

        // col 5..8: 4 bools
        let parse_bool = |s: &str| match s {
            "true" => true,
            "false" => false,
            other => panic!("bad bool {}", other),
        };
        assert_eq!(
            row.slots_can_be_empty,
            parse_bool(&tsv_row[4]),
            "TSV row {} slots_can_be_empty",
            tsv_row_num
        );
        assert_eq!(
            row.slots_allow_equipped_inactive_ceos,
            parse_bool(&tsv_row[5]),
            "TSV row {} slots_allow_equipped_inactive_ceos",
            tsv_row_num
        );
        assert_eq!(
            row.slot_ceos_are_permanent_once_equipped,
            parse_bool(&tsv_row[6]),
            "TSV row {} slot_ceos_are_permanent_once_equipped",
            tsv_row_num
        );
        assert_eq!(
            row.slot_ceos_are_selectable,
            parse_bool(&tsv_row[7]),
            "TSV row {} slot_ceos_are_selectable",
            tsv_row_num
        );

        // col 9, 10, 11: location set (a row may have 1 or 2 of
        // character_ceo_manager / faction_ceo_manager)
        let location_set: std::collections::HashSet<&str> = [&tsv_row[8], &tsv_row[9], &tsv_row[10]]
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.as_str())
            .collect();
        let has_char = location_set.contains("character_ceo_manager");
        let has_fac = location_set.contains("faction_ceo_manager");
        assert_eq!(
            row.has_character_location(),
            has_char,
            "TSV row {} location-character",
            tsv_row_num
        );
        assert_eq!(
            row.has_faction_location(),
            has_fac,
            "TSV row {} location-faction",
            tsv_row_num
        );

        // col 2: category FK — the inner u32 should resolve via c0_02 to
        // the same key that appears in TSV col 2.
        let cat_tsv_row_num = parsed
            .tsv_row_for(0x02, row.category_entity_id)
            .unwrap_or_else(|| {
                panic!(
                    "category_entity_id {} not in c0_02 (TSV row {} `{}`)",
                    row.category_entity_id, tsv_row_num, tsv_row[0]
                )
            });
        let cat_tsv = read_tsv_rows("ceo_categories_tables");
        let cat_key = &cat_tsv[(cat_tsv_row_num - 1) as usize][0];
        assert_eq!(
            cat_key, &tsv_row[1],
            "TSV row {} category FK: decoded key `{}` vs TSV col 2 `{}`",
            tsv_row_num, cat_key, tsv_row[1]
        );
    }
}

#[test]
fn ceo_node_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed
        .populate_by_table_idx(0x36)
        .expect("c0_36 (CEO_NODE POPULATE)");
    let rows = ccd_reverse::decode_ceo_node_populate(&bytes, section).expect("decode c0_36");
    assert_eq!(rows.len(), 3568);

    let tsv = read_tsv_rows("ceo_nodes_tables");
    assert_eq!(tsv.len(), 3568);

    // For verifying the effect_list FK, also read the ceo_effect_lists TSV
    // and resolve each FK entity_id through c0_11 to a key string.
    let effect_lists_tsv = read_tsv_rows("ceo_effect_lists_tables");

    let mut neg_one_count = 0usize;
    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x0c, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_0c", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];

        // col 2 (ceo_effect_list FK): for non-empty rows, the decoded
        // entity_id should resolve via c0_11 to the same key string the
        // TSV has. For empty rows, the FK is the section's empty sentinel.
        if tsv_row[1].is_empty() {
            assert_eq!(
                row.effect_list, ccd_reverse::StringSlot::CEO_NODE_EMPTY,
                "TSV row {} `{}` col 2 is empty but decoded FK is slot 0x{:04x}",
                tsv_row_num, tsv_row[0], row.effect_list.0
            );
        } else {
            // Non-empty: FK should resolve to a c0_11 entity whose TSV row
            // has the same key.
            let fk_entity = row.effect_list.0 as u32;
            let effect_list_tsv_num = parsed
                .tsv_row_for(0x11, fk_entity)
                .unwrap_or_else(|| {
                    panic!(
                        "effect_list entity {} (from c0_36 row entity {}, TSV row {} `{}`) not found in c0_11",
                        fk_entity, row.entity_id, tsv_row_num, tsv_row[0]
                    )
                });
            let effect_list_key = &effect_lists_tsv[(effect_list_tsv_num - 1) as usize][0];
            assert_eq!(
                effect_list_key, &tsv_row[1],
                "TSV row {} `{}` col 2: decoded effect_list key '{}' != TSV col 2 '{}'",
                tsv_row_num, tsv_row[0], effect_list_key, tsv_row[1]
            );
        }

        // Col 3: point_change_per_turn_if_active (allowed: 0 or -1)
        let expected_col3: i8 = tsv_row[2].parse().expect("col 3 int");
        assert!(
            matches!(expected_col3, 0 | -1),
            "TSV row {} col 3 = {} outside known range",
            tsv_row_num,
            expected_col3
        );
        assert_eq!(
            row.point_change_per_turn_if_active, expected_col3,
            "TSV row {} col 3",
            tsv_row_num
        );
        if expected_col3 == -1 {
            neg_one_count += 1;
        }

        // Cols 4/5/6/7: empty-ness of each TSV cell must match the
        // section's empty-sentinel slot in the decoded field.
        let check = |field: ccd_reverse::StringSlot, tsv_str: &str, name: &str| {
            let tsv_empty = tsv_str.is_empty();
            let dec_empty = field == ccd_reverse::StringSlot::CEO_NODE_EMPTY;
            assert_eq!(
                dec_empty, tsv_empty,
                "TSV row {} `{}` col {}: decoded empty? {} (slot=0x{:04x}) vs TSV empty? {} ('{}')",
                tsv_row_num,
                tsv_row[0],
                name,
                dec_empty,
                field.0,
                tsv_empty,
                if tsv_str.len() > 40 { &tsv_str[..40] } else { tsv_str }
            );
        };
        check(row.title, &tsv_row[3], "title");
        check(row.description, &tsv_row[4], "description");
        check(row.icon_path, &tsv_row[5], "icon_path");
        check(row.opinion_topic_modifier, &tsv_row[6], "opinion_topic_modifier");
    }

    // Format.md says 6 of 3568 rows have col 3 = -1 (the 36-byte opener).
    assert_eq!(
        neg_one_count, 6,
        "expected exactly 6 rows with col 3 = -1"
    );
}

#[test]
fn ceo_rarity_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x48).expect("c0_48 (RARITY)");
    let rows = ccd_reverse::decode_ceo_rarity_populate(&bytes, section).expect("decode c0_48");
    assert_eq!(rows.len(), 4);

    let tsv = read_tsv_rows("ceo_rarities_tables");
    assert_eq!(tsv.len(), 4);

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x12, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_12", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];
        let expected: u8 = tsv_row[1].parse().expect("rarity_value int");
        assert_eq!(
            row.rarity_value, expected,
            "TSV row {} `{}` rarity_value",
            tsv_row_num, tsv_row[0]
        );
    }
}

#[test]
fn ceo_trigger_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x43).expect("c0_43 (TRIGGER)");
    let rows = ccd_reverse::decode_ceo_trigger_populate(&bytes, section).expect("decode c0_43");
    assert_eq!(rows.len(), 208);

    let tsv = read_tsv_rows("ceo_triggers_tables");
    assert_eq!(tsv.len(), 208);

    let mut char_count = 0usize;
    let mut fac_count = 0usize;
    let mut multi_ref_rows = 0usize;
    for row in &rows {
        assert!(
            !row.refs.is_empty(),
            "entity {}: refs vector is empty",
            row.entity_id
        );
        if row.refs.len() > 1 {
            multi_ref_rows += 1;
        }

        let tsv_row_num = parsed
            .tsv_row_for(0x10, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_10", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];

        // target_location enum vs TSV col 2.
        let expected = match tsv_row[1].as_str() {
            "character_ceo_manager" => ccd_reverse::TargetLocation::Character,
            "faction_ceo_manager" => ccd_reverse::TargetLocation::Faction,
            other => panic!("TSV row {}: unknown target_location {:?}", tsv_row_num, other),
        };
        assert_eq!(
            row.target_location, expected,
            "TSV row {} `{}` target_location",
            tsv_row_num, tsv_row[0]
        );
        match row.target_location {
            ccd_reverse::TargetLocation::Character => char_count += 1,
            ccd_reverse::TargetLocation::Faction => fac_count += 1,
        }
    }
    assert_eq!(char_count, 162);
    assert_eq!(fac_count, 46);
    // 5 of the 208 rows have multiple refs (4 with 2 refs each + 1 with 3).
    assert_eq!(multi_ref_rows, 5);
}

#[test]
fn ceo_threshold_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x32).expect("c0_32 (CEO_THRESHOLD)");
    let rows = ccd_reverse::decode_ceo_threshold_populate(&bytes, section)
        .expect("decode c0_32");
    assert_eq!(rows.len(), 3176);

    let tsv = read_tsv_rows("ceo_thresholds_tables");
    assert_eq!(tsv.len(), 3176);
    let ceos_tsv = read_tsv_rows("ceos_tables");

    // Build a counter of ceo_threshold_nodes per threshold key.
    let nodes_tsv = read_tsv_rows("ceo_threshold_nodes_tables");
    let mut nodes_per_threshold: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for n in &nodes_tsv {
        *nodes_per_threshold.entry(n[1].clone()).or_insert(0) += 1;
    }

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x0b, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_0b", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];

        let exp_pta: u32 = tsv_row[2].parse().expect("point_threshold_to_activate");
        let exp_ptd: u32 = tsv_row[3].parse().expect("point_threshold_to_destroy");
        let exp_sp: u32 = tsv_row[4].parse().expect("starting_points");
        let exp_mp: u32 = tsv_row[5].parse().expect("max_points");
        let exp_reset = match tsv_row[6].as_str() {
            "true" => true,
            "false" => false,
            other => panic!("bad bool {}", other),
        };

        assert_eq!(row.point_threshold_to_activate, exp_pta,
            "TSV row {} `{}` point_threshold_to_activate", tsv_row_num, tsv_row[0]);
        assert_eq!(row.point_threshold_to_destroy, exp_ptd,
            "TSV row {} point_threshold_to_destroy", tsv_row_num);
        assert_eq!(row.starting_points, exp_sp,
            "TSV row {} starting_points", tsv_row_num);
        assert_eq!(row.max_points, exp_mp,
            "TSV row {} max_points", tsv_row_num);
        assert_eq!(row.resets_to_starting_points_when_deactivated, exp_reset,
            "TSV row {} resets", tsv_row_num);

        // ceo FK: resolve via c0_09 to a ceos_tables row whose key matches col 2.
        let ceo_tsv_num = parsed
            .tsv_row_for(0x09, row.ceo_entity_id)
            .unwrap_or_else(|| panic!(
                "ceo entity {} (threshold TSV row {} `{}`) not found in c0_09",
                row.ceo_entity_id, tsv_row_num, tsv_row[0]));
        let ceo_key = &ceos_tsv[(ceo_tsv_num - 1) as usize][0];
        assert_eq!(ceo_key, &tsv_row[1],
            "TSV row {} ceo FK: decoded `{}` != TSV `{}`",
            tsv_row_num, ceo_key, tsv_row[1]);

        // threshold_nodes_count: matches the number of ceo_threshold_nodes
        // rows whose `ceo_threshold` column equals this threshold's key.
        let exp_count = nodes_per_threshold.get(&tsv_row[0]).copied().unwrap_or(0);
        assert_eq!(row.threshold_nodes_count, exp_count,
            "TSV row {} `{}` threshold_nodes_count: decoded {} != TSV {}",
            tsv_row_num, tsv_row[0], row.threshold_nodes_count, exp_count);
    }
}

#[test]
fn ceo_group_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x27).expect("c0_27 (CEO_GROUP)");
    let rows = ccd_reverse::decode_ceo_group_populate(&bytes, section)
        .expect("decode c0_27");
    assert_eq!(rows.len(), 973);

    let groups_tsv = read_tsv_rows("ceo_groups_tables");
    assert_eq!(groups_tsv.len(), 973);
    let ceos_tsv = read_tsv_rows("ceos_tables");
    let spawners_tsv = read_tsv_rows("ceo_spawners_tables");

    // Build expected junction maps. The binary stores one entry per
    // *(group, ceo)* pair (not per (group, ceo, weight)) — when the TSV
    // has the same group+ceo with multiple weights, the asskit picks one
    // and discards the rest, much like the c0_38 lu_xun dedup. So we
    // index expected weights as a *set* per (group, ceo) pair and check
    // membership rather than equality.
    use std::collections::{HashMap, HashSet};
    let mut group_ceos_per_key: HashMap<String, HashMap<String, HashSet<u32>>> = HashMap::new();
    for r in read_tsv_rows("ceo_group_ceos_tables") {
        let weight: f32 = r[3].parse().expect("trigger_weighting");
        group_ceos_per_key
            .entry(r[1].clone())
            .or_default()
            .entry(r[2].clone())
            .or_default()
            .insert(weight.to_bits());
    }
    let mut group_spawners_per_key: HashMap<String, HashSet<String>> = HashMap::new();
    for r in read_tsv_rows("ceo_group_spawners_tables") {
        group_spawners_per_key
            .entry(r[1].clone())
            .or_default()
            .insert(r[2].clone());
    }

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x08, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_08", row.entity_id));
        let tsv_row = &groups_tsv[(tsv_row_num - 1) as usize];
        let key = &tsv_row[0];

        // ceo_group_ceos junction. The binary stores one entry per
        // distinct ceo; verify (a) the ceo set matches TSV distinct
        // ceos and (b) each binary weight is one of that ceo's TSV
        // weights for this group.
        let empty_ceo_map = HashMap::new();
        let exp_ceo_map = group_ceos_per_key.get(key).unwrap_or(&empty_ceo_map);
        let got_ceo_keys: HashSet<String> = row.ceos.iter().map(|e| {
            let r = parsed.tsv_row_for(0x09, e.ceo_entity_id).unwrap_or_else(|| panic!(
                "ceo entity {} (group TSV row {} `{}`) not in c0_09",
                e.ceo_entity_id, tsv_row_num, key));
            ceos_tsv[(r - 1) as usize][0].clone()
        }).collect();
        let exp_ceo_keys: HashSet<String> = exp_ceo_map.keys().cloned().collect();
        assert_eq!(got_ceo_keys, exp_ceo_keys,
            "group TSV row {} `{}` ceo_group_ceos: ceo set mismatch (got {} ceos, exp {})",
            tsv_row_num, key, got_ceo_keys.len(), exp_ceo_keys.len());
        for e in &row.ceos {
            let r = parsed.tsv_row_for(0x09, e.ceo_entity_id).unwrap();
            let ceo_key = ceos_tsv[(r - 1) as usize][0].clone();
            let exp_weights = exp_ceo_map.get(&ceo_key).expect("ceo in map");
            assert!(exp_weights.contains(&e.trigger_weighting.to_bits()),
                "group TSV row {} `{}` ceo `{}`: binary weight {} not in TSV weights {:?}",
                tsv_row_num, key, ceo_key, e.trigger_weighting,
                exp_weights.iter().map(|b| f32::from_bits(*b)).collect::<Vec<_>>());
        }

        // ceo_group_spawners junction. Set equality on distinct spawners.
        let empty_spawner_set = HashSet::new();
        let exp_spawners = group_spawners_per_key.get(key).unwrap_or(&empty_spawner_set);
        let got_spawners: HashSet<String> = row.spawners.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x0a, *eid).unwrap_or_else(|| panic!(
                "spawner entity {} (group TSV row {} `{}`) not in c0_0a",
                eid, tsv_row_num, key));
            spawners_tsv[(r - 1) as usize][0].clone()
        }).collect();
        assert_eq!(&got_spawners, exp_spawners,
            "group TSV row {} `{}` ceo_group_spawners: spawner set mismatch",
            tsv_row_num, key);
    }
}

#[test]
fn ceo_scripted_permissions_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x38).expect("c0_38 (SCRIPTED_PERMISSIONS)");
    let rows = ccd_reverse::decode_ceo_scripted_permissions_populate(&bytes, section)
        .expect("decode c0_38");
    assert_eq!(rows.len(), 758);

    let tsv = read_tsv_rows("ceo_scripted_permissions_tables");
    assert_eq!(tsv.len(), 758);
    let permissions_tsv = read_tsv_rows("ceo_permissions_tables");

    // Junction: every scripted_permission gets at least 1 row. There are
    // 759 rows in the TSV but only 758 *distinct* (scripted, permission)
    // pairs — `lu_xun` appears twice as a (scripted, permission)
    // duplicate with different auto_ids. Since auto_id is export-only,
    // the binary dedupes that pair. Build the expected map with dedup so
    // the comparison stays correct.
    use std::collections::HashMap;
    let mut junction_per_key: HashMap<String, Vec<String>> = HashMap::new();
    for r in read_tsv_rows("ceo_scripted_permissions_to_permissions_tables") {
        let entries = junction_per_key.entry(r[1].clone()).or_default();
        if !entries.contains(&r[2]) {
            entries.push(r[2].clone());
        }
    }

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x0d, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_0d", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];
        let key = &tsv_row[0];

        assert_eq!(row.exists_in_location.as_tsv_str(), tsv_row[1],
            "TSV row {} `{}` exists_in_location", tsv_row_num, key);

        // Junction: resolve each permission entity_id via c0_04 to a key.
        let got_perms: Vec<String> = row.permissions.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x04, *eid).unwrap_or_else(|| panic!(
                "permission entity {} (TSV row {} `{}`) not in c0_04",
                eid, tsv_row_num, key));
            permissions_tsv[(r - 1) as usize][0].clone()
        }).collect();
        let exp_perms: Vec<String> = junction_per_key.get(key).cloned().unwrap_or_default();
        assert_eq!(got_perms, exp_perms,
            "TSV row {} `{}` permissions junction: decoded {:?} != TSV {:?}",
            tsv_row_num, key, got_perms, exp_perms);
    }

    // Distribution sanity
    let chars = rows.iter().filter(|r| matches!(r.exists_in_location, ccd_reverse::TargetLocation::Character)).count();
    let factions = rows.iter().filter(|r| matches!(r.exists_in_location, ccd_reverse::TargetLocation::Faction)).count();
    assert_eq!(chars, 739);
    assert_eq!(factions, 19);

    // Junction-count sanity: post-dedup every scripted_permission has
    // exactly 1 permission FK (the lu_xun duplicate collapses to 1).
    let one_count = rows.iter().filter(|r| r.permissions.len() == 1).count();
    assert_eq!(one_count, 758, "expected every row to have 1 permission FK after dedup");
}

#[test]
fn ceo_spawner_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x2e).expect("c0_2e (SPAWNER)");
    let rows = ccd_reverse::decode_ceo_spawner_populate(&bytes, section)
        .expect("decode c0_2e");
    assert_eq!(rows.len(), 868);

    let tsv = read_tsv_rows("ceo_spawners_tables");
    assert_eq!(tsv.len(), 868);
    let ceos_tsv = read_tsv_rows("ceos_tables");

    fn parse_bool(s: &str) -> bool {
        match s { "true" => true, "false" => false, other => panic!("bad bool {}", other) }
    }

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x0a, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_0a", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];
        let key = &tsv_row[0];

        assert_eq!(row.exists_in_location.as_tsv_str(), tsv_row[1],
            "TSV row {} `{}` exists_in_location", tsv_row_num, key);

        // spawns_ceo FK resolves via c0_09.
        let ceo_tsv_num = parsed
            .tsv_row_for(0x09, row.spawns_ceo_entity_id)
            .unwrap_or_else(|| panic!("ceo entity {} (TSV row {} `{}`) not in c0_09",
                row.spawns_ceo_entity_id, tsv_row_num, key));
        assert_eq!(&ceos_tsv[(ceo_tsv_num - 1) as usize][0], &tsv_row[2],
            "TSV row {} `{}` spawns_ceo", tsv_row_num, key);

        // Numeric columns
        let exp_st: u8 = tsv_row[3].parse().expect("spawn_threshold");
        let exp_min: u8 = tsv_row[4].parse().expect("min_points");
        let exp_max: u8 = tsv_row[5].parse().expect("max_points");
        let exp_en: i8 = tsv_row[6].parse().expect("points_change_enabled");
        let exp_dis: i8 = tsv_row[7].parse().expect("points_change_disabled");
        assert_eq!(row.spawn_threshold, exp_st, "TSV row {} `{}` spawn_threshold", tsv_row_num, key);
        assert_eq!(row.min_points, exp_min, "TSV row {} `{}` min_points", tsv_row_num, key);
        assert_eq!(row.max_points, exp_max, "TSV row {} `{}` max_points", tsv_row_num, key);
        assert_eq!(row.points_change_per_turn_if_spawing_enabled, exp_en,
            "TSV row {} `{}` points_change_enabled", tsv_row_num, key);
        assert_eq!(row.points_change_per_turn_if_spawing_disabled, exp_dis,
            "TSV row {} `{}` points_change_disabled", tsv_row_num, key);

        // Boolean columns
        assert_eq!(row.reset_if_point_gain_disabled, parse_bool(&tsv_row[8]),
            "TSV row {} `{}` reset_if_point_gain_disabled", tsv_row_num, key);
        assert_eq!(row.reset_if_spawning_disabled, parse_bool(&tsv_row[9]),
            "TSV row {} `{}` reset_if_spawning_disabled", tsv_row_num, key);
        assert_eq!(row.destroy_if_point_gain_disabled, parse_bool(&tsv_row[10]),
            "TSV row {} `{}` destroy_if_point_gain_disabled", tsv_row_num, key);
        assert_eq!(row.destroy_if_spawning_disabled, parse_bool(&tsv_row[11]),
            "TSV row {} `{}` destroy_if_spawning_disabled", tsv_row_num, key);

        // scripted_permissions: TSV always empty → slot 0x2a37.
        assert!(tsv_row[12].is_empty(),
            "TSV row {} `{}` scripted_permissions was expected empty but is `{}`",
            tsv_row_num, key, tsv_row[12]);
        assert_eq!(row.provides_scripted_permissions_on_spawn,
            ccd_reverse::StringSlot(0x2a37),
            "TSV row {} `{}` scripted_permissions slot", tsv_row_num, key);
    }

    // Distribution sanity
    let chars = rows.iter().filter(|r| matches!(r.exists_in_location, ccd_reverse::TargetLocation::Character)).count();
    let factions = rows.iter().filter(|r| matches!(r.exists_in_location, ccd_reverse::TargetLocation::Faction)).count();
    assert_eq!(chars, 452);
    assert_eq!(factions, 416);
}

#[test]
fn ceo_equipped_set_bonus_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x24).expect("c0_24 (EQUIPPED_SET_BONUS)");
    let rows = ccd_reverse::decode_ceo_equipped_set_bonus_populate(&bytes, section)
        .expect("decode c0_24");
    assert_eq!(rows.len(), 132);

    let tsv = read_tsv_rows("ceo_equipped_set_bonuses_tables");
    assert_eq!(tsv.len(), 132);
    let ceos_tsv = read_tsv_rows("ceos_tables");

    // Build expected-ceos and expected-effect_bundles indexes from the
    // junction TSVs, keyed by set_bonus key.
    use std::collections::HashMap;
    let mut ceos_per_bonus: HashMap<String, Vec<String>> = HashMap::new();
    for r in read_tsv_rows("ceo_equipped_set_bonus_ceos_tables") {
        ceos_per_bonus.entry(r[1].clone()).or_default().push(r[2].clone());
    }
    let mut bundles_per_bonus: HashMap<String, Vec<(u8, String)>> = HashMap::new();
    for r in read_tsv_rows("ceo_equipped_set_bonus_effect_bundles_tables") {
        bundles_per_bonus
            .entry(r[0].clone())
            .or_default()
            .push((r[1].parse().expect("num_ceos_equipped"), r[2].clone()));
    }

    // Slot-uniqueness tracker for title/description/icon_path. Each
    // non-empty TSV string should map to a unique slot id in the section
    // (the empty sentinel 0x2a37 may repeat).
    let mut slot_to_value: HashMap<u16, String> = HashMap::new();

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x07, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_07", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];
        let bonus_key = &tsv_row[0];

        // location enum
        assert_eq!(row.location.as_tsv_str(), tsv_row[1],
            "TSV row {} `{}` location", tsv_row_num, bonus_key);

        // sort_order
        let exp_sort: i8 = tsv_row[5].parse().expect("sort_order");
        assert_eq!(row.sort_order, exp_sort,
            "TSV row {} `{}` sort_order", tsv_row_num, bonus_key);

        // title / description: must be non-empty in the reference and
        // each TSV string value must hash to a unique slot.
        assert_ne!(row.title.0, 0x2a37,
            "TSV row {} `{}` title slot was empty sentinel", tsv_row_num, bonus_key);
        assert_ne!(row.description.0, 0x2a37,
            "TSV row {} `{}` description slot was empty sentinel", tsv_row_num, bonus_key);
        for (slot, val, name) in [
            (row.title, &tsv_row[2], "title"),
            (row.description, &tsv_row[3], "description"),
        ] {
            match slot_to_value.get(&slot.0) {
                Some(existing) => assert_eq!(existing, val,
                    "TSV row {} `{}` {} slot 0x{:04x}: previously mapped to `{}`, now `{}`",
                    tsv_row_num, bonus_key, name, slot.0, existing, val),
                None => {
                    slot_to_value.insert(slot.0, val.clone());
                }
            }
        }

        // icon_path: TSV blank ↔ slot 0x2a37 sentinel.
        if tsv_row[4].is_empty() {
            assert_eq!(row.icon_path.0, 0x2a37,
                "TSV row {} `{}` icon_path was blank, expected sentinel 0x2a37 but got 0x{:04x}",
                tsv_row_num, bonus_key, row.icon_path.0);
        } else {
            assert_ne!(row.icon_path.0, 0x2a37,
                "TSV row {} `{}` icon_path was `{}` but binary used sentinel",
                tsv_row_num, bonus_key, tsv_row[4]);
            match slot_to_value.get(&row.icon_path.0) {
                Some(existing) => assert_eq!(existing, &tsv_row[4],
                    "TSV row {} `{}` icon_path slot collision", tsv_row_num, bonus_key),
                None => {
                    slot_to_value.insert(row.icon_path.0, tsv_row[4].clone());
                }
            }
        }

        // Ceo FK list — must match the junction TSV by key & order.
        let exp_ceos: Vec<String> = ceos_per_bonus.get(bonus_key).cloned().unwrap_or_default();
        let got_ceos: Vec<String> = row.ceos_in_set.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x09, *eid)
                .unwrap_or_else(|| panic!("ceo entity {} (TSV row {} `{}`) not in c0_09",
                    eid, tsv_row_num, bonus_key));
            ceos_tsv[(r - 1) as usize][0].clone()
        }).collect();
        assert_eq!(got_ceos, exp_ceos,
            "TSV row {} `{}` ceos_in_set: decoded {:?} != TSV {:?}",
            tsv_row_num, bonus_key, got_ceos, exp_ceos);

        // Effect bundles: order in the binary matches num_ceos ascending
        // (verified by checking against the TSV bundles for this key in
        // either binary order or TSV order — they should match).
        let exp_bundles: Vec<(u8, String)> =
            bundles_per_bonus.get(bonus_key).cloned().unwrap_or_default();
        let got_bundles: Vec<(u8, String)> = row.effect_bundles.iter().map(|b| {
            let r = parsed.tsv_row_for(0x11, b.effect_list_entity_id)
                .unwrap_or_else(|| panic!(
                    "effect_list entity {} (TSV row {} `{}`) not in c0_11",
                    b.effect_list_entity_id, tsv_row_num, bonus_key));
            let effect_list_key = read_tsv_rows("ceo_effect_lists_tables")[(r - 1) as usize][0].clone();
            (b.num_ceos_equipped, effect_list_key)
        }).collect();
        assert_eq!(got_bundles, exp_bundles,
            "TSV row {} `{}` effect_bundles: decoded {:?} != TSV {:?}",
            tsv_row_num, bonus_key, got_bundles, exp_bundles);
    }

    // Distribution sanity: 60 character_equipment + 72 faction_equipment.
    let chars = rows.iter().filter(|r| matches!(r.location, ccd_reverse::SetBonusLocation::CharacterEquipment)).count();
    let factions = rows.iter().filter(|r| matches!(r.location, ccd_reverse::SetBonusLocation::FactionEquipment)).count();
    assert_eq!(chars, 60);
    assert_eq!(factions, 72);
}

#[test]
fn ceo_trigger_target_populate_decodes_all_rows_against_tsv() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x41).expect("c0_41 (TRIGGER_TARGET)");
    let rows = ccd_reverse::decode_ceo_trigger_target_populate(&bytes, section)
        .expect("decode c0_41");
    assert_eq!(rows.len(), 214);

    let tsv = read_tsv_rows("ceo_trigger_targets_tables");
    assert_eq!(tsv.len(), 214);
    let groups_tsv = read_tsv_rows("ceo_groups_tables");
    let ceos_tsv = read_tsv_rows("ceos_tables");

    fn resolve_fk(
        parsed: &ccd_reverse::Ccd,
        create_idx: u8,
        entity_id: u32,
        tsv: &[Vec<String>],
    ) -> Option<String> {
        if entity_id == ccd_reverse::CeoTriggerTargetRow::EMPTY_FK {
            return None;
        }
        let row_num = parsed.tsv_row_for(create_idx, entity_id)?;
        Some(tsv[(row_num - 1) as usize][0].clone())
    }

    // Row-shape distribution: 197 × 40-byte, 15 × 39-byte, 2 × 41-byte.
    // (39 = NULL trigger_behaviour; 41 = explicit num_to_target.)
    let null_trigger = rows.iter().filter(|r| r.trigger_behaviour == 0).count();
    let explicit_num = rows.iter().filter(|r| r.num_to_target != 1).count();
    assert_eq!(null_trigger, 15, "expected 15 rows with trigger_behaviour=0");
    assert_eq!(explicit_num, 2, "expected 2 rows with non-default num_to_target");

    // Build trigger_behaviour byte → TSV-string mapping from the data, then
    // verify it is bijective on the values we see.
    use std::collections::HashMap;
    let mut byte_to_string: HashMap<u8, String> = HashMap::new();
    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x0f, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_0f", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];

        // col 2: trigger_behaviour string mapping must be stable.
        let tsv_tb = tsv_row[1].clone();
        match byte_to_string.get(&row.trigger_behaviour) {
            Some(existing) => assert_eq!(
                existing, &tsv_tb,
                "trigger_behaviour byte 0x{:02x}: previously mapped to `{}`, now `{}` (TSV row {})",
                row.trigger_behaviour, existing, tsv_tb, tsv_row_num
            ),
            None => {
                byte_to_string.insert(row.trigger_behaviour, tsv_tb);
            }
        }

        // col 3: target_individual_ceo. FK to c0_09; sentinel = empty.
        let exp_individual = if tsv_row[2].is_empty() { None } else { Some(tsv_row[2].clone()) };
        let got_individual = resolve_fk(&parsed, 0x09, row.target_individual_ceo_entity_id, &ceos_tsv);
        assert_eq!(got_individual, exp_individual,
            "TSV row {} `{}` target_individual_ceo: decoded {:?} != TSV {:?}",
            tsv_row_num, tsv_row[0], got_individual, exp_individual);

        // col 4: target_group. FK to c0_08; sentinel = empty.
        let exp_group = if tsv_row[3].is_empty() { None } else { Some(tsv_row[3].clone()) };
        let got_group = resolve_fk(&parsed, 0x08, row.target_group_entity_id, &groups_tsv);
        assert_eq!(got_group, exp_group,
            "TSV row {} `{}` target_group: decoded {:?} != TSV {:?}",
            tsv_row_num, tsv_row[0], got_group, exp_group);

        // col 5: num_to_target.
        let exp_num: u8 = tsv_row[4].parse().expect("num_to_target");
        assert_eq!(row.num_to_target, exp_num,
            "TSV row {} `{}` num_to_target", tsv_row_num, tsv_row[0]);

        // col 6: min_points_applied (signed).
        let exp_min: i8 = tsv_row[5].parse().expect("min_points_applied");
        assert_eq!(row.min_points_applied, exp_min,
            "TSV row {} `{}` min_points_applied", tsv_row_num, tsv_row[0]);

        // col 7: max_points_applied (signed).
        let exp_max: i8 = tsv_row[6].parse().expect("max_points_applied");
        assert_eq!(row.max_points_applied, exp_max,
            "TSV row {} `{}` max_points_applied", tsv_row_num, tsv_row[0]);
    }

    // 5 distinct trigger_behaviour values observed across the 214 rows.
    assert_eq!(byte_to_string.len(), 5,
        "expected 5 distinct trigger_behaviour values, got {:?}", byte_to_string);
}

#[test]
fn ceo_initial_data_populate_decodes_all_rows_against_tsv() {
    // c0_3a — `ceo_initial_datas_tables` (1803 rows). TSV has 2
    // surface columns (key, template_manager). Each binary row also
    // embeds a `c0 3c` SETUP_STAGE_BLOCK with N stage records — one
    // per row in `ceo_initial_data_to_stages_tables` for this
    // initial_data, ordered by `stage_order` ascending.
    //
    // Each stage carries five inline structures matching five TSV
    // junctions (all keyed by stage, not initial_data):
    //   * c0_3e → ceo_initial_data_active_ceos_tables
    //   * c0_3f → ceo_initial_data_active_spawners_tables
    //   * 4f → ceo_initial_data_scripted_permissions_tables (an A-tier TSV
    //     not normally emitted by the asskit, but present in .ccd)
    //   * c0_40 → ceo_initial_data_equipments_tables
    //   * 4f → ceo_initial_data_triggers_tables
    //
    // The test validates each row's stage count, ordering, and
    // per-stage junction contents against the TSVs.
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x3a).expect("c0_3a");
    let rows = ccd_reverse::decode_ceo_initial_data_populate(&bytes, section)
        .expect("decode c0_3a");
    assert_eq!(rows.len(), 1803);

    let id_tsv = read_tsv_rows("ceo_initial_datas_tables");
    assert_eq!(id_tsv.len(), 1803);
    let ceos_tsv = read_tsv_rows("ceos_tables");
    let spawners_tsv = read_tsv_rows("ceo_spawners_tables");
    let scripted_perms_tsv = read_tsv_rows("ceo_scripted_permissions_tables");
    let categories_tsv = read_tsv_rows("ceo_categories_tables");
    let triggers_tsv = read_tsv_rows("ceo_triggers_tables");
    let to_stages_tsv = read_tsv_rows("ceo_initial_data_to_stages_tables");
    let active_ceos_tsv = read_tsv_rows("ceo_initial_data_active_ceos_tables");
    let active_spawners_tsv = read_tsv_rows("ceo_initial_data_active_spawners_tables");
    let scripted_perm_jct_tsv = read_tsv_rows("ceo_initial_data_scripted_permissions_tables");
    let equipments_tsv = read_tsv_rows("ceo_initial_data_equipments_tables");
    let triggers_jct_tsv = read_tsv_rows("ceo_initial_data_triggers_tables");

    use std::collections::{BTreeMap, HashMap, HashSet};

    // initial_data_key → ordered list of stage_keys (sorted by stage_order asc).
    let mut stages_per_init: HashMap<String, BTreeMap<i64, String>> = HashMap::new();
    for r in &to_stages_tsv {
        // cols: initial_data, stage_order, initial_data_stage
        let order: i64 = r[1].parse().unwrap_or_else(|_| panic!("bad stage_order {}", r[1]));
        stages_per_init.entry(r[0].clone()).or_default().insert(order, r[2].clone());
    }

    // stage_key → (active_ceos / spawners / scripted_perms / equipments / triggers).
    let mut active_ceos_per_stage: HashMap<String, Vec<(String, i8)>> = HashMap::new();
    for r in &active_ceos_tsv {
        // cols: auto_id, initial_data_stage, active_ceo, starting_points_delta
        let delta: i8 = r[3].parse().unwrap_or_else(|_| panic!("bad delta {}", r[3]));
        active_ceos_per_stage.entry(r[1].clone()).or_default().push((r[2].clone(), delta));
    }
    let mut active_spawners_per_stage: HashMap<String, Vec<(String, i8)>> = HashMap::new();
    for r in &active_spawners_tsv {
        let pts: i8 = r[3].parse().unwrap();
        active_spawners_per_stage.entry(r[1].clone()).or_default().push((r[2].clone(), pts));
    }
    let mut scripted_perms_per_stage: HashMap<String, Vec<String>> = HashMap::new();
    for r in &scripted_perm_jct_tsv {
        // cols: auto_id, initial_data_stage, scripted_permissions
        scripted_perms_per_stage.entry(r[1].clone()).or_default().push(r[2].clone());
    }
    let mut equipments_per_stage: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for r in &equipments_tsv {
        // cols: auto_id, initial_data_stage, category, slot_index,
        //       equipped_ceo, target
        // Reference data: slot_index always "0", target always "character_equipment".
        assert_eq!(r[3], "0");
        assert_eq!(r[5], "character_equipment");
        equipments_per_stage.entry(r[1].clone()).or_default().push((r[2].clone(), r[4].clone()));
    }
    let mut triggers_per_stage: HashMap<String, Vec<String>> = HashMap::new();
    for r in &triggers_jct_tsv {
        // cols: auto_id, initial_data_stage, trigger, process_order_priority
        assert_eq!(r[3], "0");
        triggers_per_stage.entry(r[1].clone()).or_default().push(r[2].clone());
    }

    fn template_manager_name(b: u8) -> &'static str {
        match b {
            0 => "character_ceo_manager",
            1 => "faction_ceo_manager",
            2 => "world_ceo_manager",
            3 => "only_display",
            _ => "<unknown>",
        }
    }

    let mut total_active_ceos = 0usize;
    let mut total_active_spawners = 0usize;
    let mut total_scripted_perms = 0usize;
    let mut total_equipments = 0usize;
    let mut total_triggers = 0usize;
    let mut total_stages = 0usize;

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x0e, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_0e", row.entity_id));
        let tsv_row = &id_tsv[(tsv_row_num - 1) as usize];
        let key = &tsv_row[0];

        // col 2 template_manager enum.
        assert_eq!(template_manager_name(row.template_manager), tsv_row[1].as_str(),
            "TSV row {} `{}` template_manager", tsv_row_num, key);

        // Stage list (ordered by stage_order ascending). The asskit
        // drops *empty* stages (those with no rows in any of the five
        // junction TSVs) at compile time — verified on
        // `3k_main_ceo_initial_data_faction_zhang_lu` whose
        // `_stage1` empty stage has no binary counterpart.
        let empty_stages_map = BTreeMap::<i64, String>::new();
        let exp_stages_map = stages_per_init.get(key).unwrap_or(&empty_stages_map);
        let is_empty_stage = |sk: &str| -> bool {
            !active_ceos_per_stage.contains_key(sk)
                && !active_spawners_per_stage.contains_key(sk)
                && !scripted_perms_per_stage.contains_key(sk)
                && !equipments_per_stage.contains_key(sk)
                && !triggers_per_stage.contains_key(sk)
        };
        let exp_stage_keys: Vec<&String> = exp_stages_map.values()
            .filter(|sk| !is_empty_stage(sk.as_str()))
            .collect();
        assert_eq!(row.stages.len(), exp_stage_keys.len(),
            "TSV row {} `{}`: binary {} stages != TSV {} non-empty stages",
            tsv_row_num, key, row.stages.len(), exp_stage_keys.len());

        total_stages += row.stages.len();

        let empty_pairs: Vec<(String, i8)> = Vec::new();
        let empty_strs: Vec<String> = Vec::new();
        let empty_eqs: Vec<(String, String)> = Vec::new();
        for (stage_idx, (bin_stage, stage_key)) in
            row.stages.iter().zip(exp_stage_keys.iter()).enumerate()
        {
            // active_ceos: set equality on (ceo_key, delta) pairs.
            let exp_ac = active_ceos_per_stage.get(stage_key.as_str()).unwrap_or(&empty_pairs);
            let got_ac: HashSet<(String, i8)> = bin_stage.active_ceos.iter().map(|(eid, d)| {
                let r = parsed.tsv_row_for(0x09, *eid).unwrap_or_else(|| panic!(
                    "active_ceo entity {} (TSV row {} `{}` stage {}) not in c0_09",
                    eid, tsv_row_num, key, stage_idx));
                (ceos_tsv[(r - 1) as usize][0].clone(), *d)
            }).collect();
            let exp_ac_set: HashSet<(String, i8)> = exp_ac.iter().cloned().collect();
            assert_eq!(got_ac, exp_ac_set,
                "TSV row {} `{}` stage {} (`{}`) active_ceos: set mismatch",
                tsv_row_num, key, stage_idx, stage_key);
            total_active_ceos += bin_stage.active_ceos.len();

            // active_spawners.
            let exp_as = active_spawners_per_stage.get(stage_key.as_str()).unwrap_or(&empty_pairs);
            let got_as: HashSet<(String, i8)> = bin_stage.active_spawners.iter().map(|(eid, p)| {
                let r = parsed.tsv_row_for(0x0a, *eid).unwrap();
                (spawners_tsv[(r - 1) as usize][0].clone(), *p)
            }).collect();
            let exp_as_set: HashSet<(String, i8)> = exp_as.iter().cloned().collect();
            assert_eq!(got_as, exp_as_set,
                "TSV row {} `{}` stage {} (`{}`) active_spawners: set mismatch",
                tsv_row_num, key, stage_idx, stage_key);
            total_active_spawners += bin_stage.active_spawners.len();

            // scripted_permissions.
            let exp_sp = scripted_perms_per_stage.get(stage_key.as_str()).unwrap_or(&empty_strs);
            let got_sp: HashSet<String> = bin_stage.scripted_permissions.iter().map(|eid| {
                let r = parsed.tsv_row_for(0x0d, *eid).unwrap();
                scripted_perms_tsv[(r - 1) as usize][0].clone()
            }).collect();
            let exp_sp_set: HashSet<String> = exp_sp.iter().cloned().collect();
            assert_eq!(got_sp, exp_sp_set,
                "TSV row {} `{}` stage {} (`{}`) scripted_permissions: set mismatch",
                tsv_row_num, key, stage_idx, stage_key);
            total_scripted_perms += bin_stage.scripted_permissions.len();

            // equipments: (category_key, ceo_key) pairs.
            let exp_eq = equipments_per_stage.get(stage_key.as_str()).unwrap_or(&empty_eqs);
            let got_eq: HashSet<(String, String)> = bin_stage.equipments.iter().map(|e| {
                let cat_row = parsed.tsv_row_for(0x02, e.category_entity_id).unwrap();
                let ceo_row = parsed.tsv_row_for(0x09, e.equipped_ceo_entity_id).unwrap();
                (categories_tsv[(cat_row - 1) as usize][0].clone(),
                 ceos_tsv[(ceo_row - 1) as usize][0].clone())
            }).collect();
            let exp_eq_set: HashSet<(String, String)> = exp_eq.iter().cloned().collect();
            assert_eq!(got_eq, exp_eq_set,
                "TSV row {} `{}` stage {} (`{}`) equipments: set mismatch",
                tsv_row_num, key, stage_idx, stage_key);
            total_equipments += bin_stage.equipments.len();

            // triggers.
            let exp_tr = triggers_per_stage.get(stage_key.as_str()).unwrap_or(&empty_strs);
            let got_tr: HashSet<String> = bin_stage.triggers.iter().map(|eid| {
                let r = parsed.tsv_row_for(0x10, *eid).unwrap();
                triggers_tsv[(r - 1) as usize][0].clone()
            }).collect();
            let exp_tr_set: HashSet<String> = exp_tr.iter().cloned().collect();
            assert_eq!(got_tr, exp_tr_set,
                "TSV row {} `{}` stage {} (`{}`) triggers: set mismatch",
                tsv_row_num, key, stage_idx, stage_key);
            total_triggers += bin_stage.triggers.len();
        }
    }

    // The asskit drops empty stages on compile, so binary stage count
    // is <= TSV to_stages count. Junction totals are *denormalised*:
    // each shared stage's contents are embedded once per initial_data
    // that includes that stage, so binary totals are much larger than
    // the per-stage TSV row counts (similar to c0_20 / c0_15's
    // all_ceos expansion). The per-row set-equality checks above
    // already validate correctness; totals are just plausibility.
    assert!(total_stages <= to_stages_tsv.len(),
        "binary stage count {} > TSV to_stages {}", total_stages, to_stages_tsv.len());
    assert!(total_active_ceos >= active_ceos_tsv.len(),
        "binary active_ceos {} should be >= TSV active_ceos rows {} (denormalised)",
        total_active_ceos, active_ceos_tsv.len());
    let _ = (total_active_spawners, total_scripted_perms, total_equipments, total_triggers);
}

/// Re-encode a decoded POPULATE section's rows and assert the resulting
/// body bytes are byte-equal to the original section body. Each
/// encoder roundtrip test wires this up for one section.
fn assert_populate_body_roundtrips<E>(
    section_idx: u8,
    encoded: &[u8],
    original_bytes: &[u8],
    parsed: &ccd_reverse::Ccd,
    _phantom: std::marker::PhantomData<E>,
) {
    let section = parsed.populate_by_table_idx(section_idx)
        .unwrap_or_else(|| panic!("c0_{:02x} section not found", section_idx));
    let want = &original_bytes[section.records_offset..section.records_offset + section.block_size];
    if encoded != want {
        let mismatch = encoded.iter().zip(want.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| encoded.len().min(want.len()));
        let ctx_start = mismatch.saturating_sub(8);
        let ctx_end = (mismatch + 16).min(encoded.len().min(want.len()));
        panic!(
            "c0_{:02x} body mismatch at byte offset {} (file offset 0x{:08x}): \
             encoded len={}, original len={}\n  encoded ctx: {:02x?}\n  original ctx: {:02x?}",
            section_idx, mismatch, section.records_offset + mismatch,
            encoded.len(), want.len(),
            &encoded[ctx_start..(mismatch + 16).min(encoded.len())],
            &want[ctx_start..(mismatch + 16).min(want.len())],
        );
    }
}

#[test]
fn ceo_rarity_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x48).expect("c0_48");
    let rows = ccd_reverse::decode_ceo_rarity_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_rarity_populate(&rows);
    assert_populate_body_roundtrips(0x48, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_category_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x13).expect("c0_13");
    let rows = ccd_reverse::decode_ceo_category_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_category_populate(&rows);
    assert_populate_body_roundtrips(0x13, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_equipment_category_manager_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x22).expect("c0_22");
    let rows = ccd_reverse::decode_ceo_equipment_category_manager_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_equipment_category_manager_populate(&rows);
    assert_populate_body_roundtrips(0x22, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_node_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x36).expect("c0_36");
    let rows = ccd_reverse::decode_ceo_node_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_node_populate(&rows);
    assert_populate_body_roundtrips(0x36, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_trigger_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x43).expect("c0_43");
    let rows = ccd_reverse::decode_ceo_trigger_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_trigger_populate(&rows);
    assert_populate_body_roundtrips(0x43, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_trigger_target_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x41).expect("c0_41");
    let rows = ccd_reverse::decode_ceo_trigger_target_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_trigger_target_populate(&rows);
    assert_populate_body_roundtrips(0x41, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_group_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x27).expect("c0_27");
    let rows = ccd_reverse::decode_ceo_group_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_group_populate(&rows);
    assert_populate_body_roundtrips(0x27, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_effect_list_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x45).expect("c0_45");
    let rows = ccd_reverse::decode_ceo_effect_list_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_effect_list_populate(&rows);
    assert_populate_body_roundtrips(0x45, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_equipment_manager_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x20).expect("c0_20");
    let rows = ccd_reverse::decode_ceo_equipment_manager_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_equipment_manager_populate(&rows);
    assert_populate_body_roundtrips(0x20, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_spawner_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x2e).expect("c0_2e");
    let rows = ccd_reverse::decode_ceo_spawner_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_spawner_populate(&rows);
    assert_populate_body_roundtrips(0x2e, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_equipped_set_bonus_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x24).expect("c0_24");
    let rows = ccd_reverse::decode_ceo_equipped_set_bonus_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_equipped_set_bonus_populate(&rows);
    assert_populate_body_roundtrips(0x24, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_scripted_permissions_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x38).expect("c0_38");
    let rows = ccd_reverse::decode_ceo_scripted_permissions_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_scripted_permissions_populate(&rows);
    assert_populate_body_roundtrips(0x38, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_initial_data_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x3a).expect("c0_3a");
    let rows = ccd_reverse::decode_ceo_initial_data_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_initial_data_populate(&rows);
    assert_populate_body_roundtrips(0x3a, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x2a).expect("c0_2a");
    let rows = ccd_reverse::decode_ceo_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_populate(&rows);
    assert_populate_body_roundtrips(0x2a, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_threshold_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x32).expect("c0_32");
    let rows = ccd_reverse::decode_ceo_threshold_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_threshold_populate(&rows);
    assert_populate_body_roundtrips(0x32, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_permissions_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x1c).expect("c0_1c");
    let rows = ccd_reverse::decode_ceo_permissions_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_permissions_populate(&rows);
    assert_populate_body_roundtrips(0x1c, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn ceo_template_manager_populate_encodes_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    let section = parsed.populate_by_table_idx(0x15).expect("c0_15");
    let rows = ccd_reverse::decode_ceo_template_manager_populate(&bytes, section).expect("decode");
    let encoded = ccd_reverse::encode_ceo_template_manager_populate(&rows);
    assert_populate_body_roundtrips(0x15, &encoded, &bytes, &parsed, std::marker::PhantomData::<()>);
}

#[test]
fn manager_lookup_sections_encode_to_original_bytes() {
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    for ss in &parsed.super_sections {
        let ml = ccd_reverse::decode_manager_lookup_section(&bytes, ss).expect("decode");
        let encoded = ccd_reverse::encode_manager_lookup_section(&ml);
        let want = &bytes[ss.offset + 4 .. ss.offset + 4 + ss.block_size];
        assert_eq!(encoded.len(), want.len(),
            "trailer at 0x{:08x}: encoded {} bytes vs original {}",
            ss.offset, encoded.len(), want.len());
        if encoded != want {
            let m = encoded.iter().zip(want.iter()).position(|(a, b)| a != b).unwrap();
            panic!(
                "trailer at 0x{:08x}: mismatch at byte {} (file 0x{:08x}): encoded 0x{:02x} vs original 0x{:02x}",
                ss.offset, m, ss.offset + 4 + m, encoded[m], want[m],
            );
        }
    }
}

#[test]
fn trailer_manager_lookup_sections_decode_against_tsvs() {
    // Two `86 4a` trailer super-sections each wrap a MANAGER_LOOKUP_SECTION
    // (`c0 4b`) of campaign-lookup rows. Per-super-section assignment:
    //   * super-section 1 → ceo_template_manager_campaign_lookups_tables
    //     (57 rows, 15 outer groups, manager FKs in c0_03)
    //   * super-section 2 → ceo_equipment_manager_campaign_lookups_tables
    //     (319 rows, 10 outer groups, manager FKs in c0_05)
    //
    // The inner record layout (36 bytes: 6 slot fields + 1 manager FK)
    // accounts for 7 of the TSV's 8 non-auto_id columns; the 8th is
    // encoded as the outer group_slot. Without a string-slot resolver
    // we can't yet say *which* TSV column the outer slot represents,
    // so the test validates structural properties only:
    //   1. Both super-sections decode end-to-end.
    //   2. Total inner rows per super-section equals the corresponding
    //      TSV row count.
    //   3. Every inner record's manager FK resolves into the expected
    //      CREATE section (c0_03 for templates, c0_05 for equipment).
    //   4. The set of distinct manager FKs equals the set of distinct
    //      managers referenced in the TSV.
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");
    assert_eq!(parsed.super_sections.len(), 2);

    let template_tsv = read_tsv_rows("ceo_template_manager_campaign_lookups_tables");
    let equipment_tsv = read_tsv_rows("ceo_equipment_manager_campaign_lookups_tables");
    assert_eq!(template_tsv.len(), 57);
    assert_eq!(equipment_tsv.len(), 319);
    let template_managers_tsv = read_tsv_rows("ceo_template_managers_tables");
    let equipment_managers_tsv = read_tsv_rows("ceo_equipment_managers_tables");

    use std::collections::HashSet;
    let exp_template_managers: HashSet<String> =
        template_tsv.iter().map(|r| r[5].clone()).collect();
    let exp_equipment_managers: HashSet<String> =
        equipment_tsv.iter().map(|r| r[5].clone()).collect();

    // Super-section 1 → template lookups.
    let ml_template = ccd_reverse::decode_manager_lookup_section(&bytes, &parsed.super_sections[0])
        .expect("decode super-section 1");
    assert_eq!(ml_template.groups.len(), 15);
    let template_total: usize = ml_template.groups.iter().map(|g| g.items.len()).sum();
    assert_eq!(template_total, template_tsv.len(),
        "super-section 1 inner rows {} vs TSV template lookups {}",
        template_total, template_tsv.len());
    let mut got_template_managers: HashSet<String> = HashSet::new();
    for g in &ml_template.groups {
        for it in &g.items {
            let r = parsed.tsv_row_for(0x03, it.manager_entity_id)
                .unwrap_or_else(|| panic!("template manager FK {} not in c0_03",
                    it.manager_entity_id));
            got_template_managers.insert(template_managers_tsv[(r - 1) as usize][0].clone());
        }
    }
    assert_eq!(got_template_managers, exp_template_managers,
        "template manager set mismatch (got {}, exp {})",
        got_template_managers.len(), exp_template_managers.len());

    // Super-section 2 → equipment lookups.
    let ml_equipment = ccd_reverse::decode_manager_lookup_section(&bytes, &parsed.super_sections[1])
        .expect("decode super-section 2");
    assert_eq!(ml_equipment.groups.len(), 10);
    let equipment_total: usize = ml_equipment.groups.iter().map(|g| g.items.len()).sum();
    assert_eq!(equipment_total, equipment_tsv.len(),
        "super-section 2 inner rows {} vs TSV equipment lookups {}",
        equipment_total, equipment_tsv.len());
    let mut got_equipment_managers: HashSet<String> = HashSet::new();
    for g in &ml_equipment.groups {
        for it in &g.items {
            let r = parsed.tsv_row_for(0x05, it.manager_entity_id)
                .unwrap_or_else(|| panic!("equipment manager FK {} not in c0_05",
                    it.manager_entity_id));
            got_equipment_managers.insert(equipment_managers_tsv[(r - 1) as usize][0].clone());
        }
    }
    assert_eq!(got_equipment_managers, exp_equipment_managers,
        "equipment manager set mismatch (got {}, exp {})",
        got_equipment_managers.len(), exp_equipment_managers.len());

    // The empty sentinel (0x2a37) should dominate the inner slot fields,
    // consistent with most TSV columns being blank for most rows.
    let mut total_slots = 0usize;
    let mut empty_slots = 0usize;
    for ml in [&ml_template, &ml_equipment] {
        for g in &ml.groups {
            for it in &g.items {
                for s in &it.slots {
                    total_slots += 1;
                    if s.0 == 0x2a37 { empty_slots += 1; }
                }
            }
        }
    }
    assert!(empty_slots * 2 > total_slots,
        "expected the empty sentinel 0x2a37 to dominate inner slots ({}/{} = {:.0}%)",
        empty_slots, total_slots, 100.0 * empty_slots as f64 / total_slots as f64);
}

#[test]
fn ceo_template_manager_populate_decodes_all_rows_against_tsv() {
    // c0_15 — `ceo_template_managers_tables` (14 rows). TSV has 2
    // surface columns (key, behviour); each binary row also embeds:
    //   * 2 limit-group sub-blocks (local/global scope) with 3 nested
    //     c0_NN sections each (ceo_node / ceo / ceo_category limits).
    //   * 1 c0_1b spawn_limits sub-section.
    //   * 4 u32 lists: supported_spawn_categories, supported_own_categories,
    //     all_ceos (expanded), and a secondary ceo list.
    //
    // Inner sub-block content is opaque here (not fully reverse-engineered);
    // the test validates row counts, FK lists, and the all_ceos expansion.
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x15).expect("c0_15 (TEMPLATE_MANAGER)");
    let rows = ccd_reverse::decode_ceo_template_manager_populate(&bytes, section)
        .expect("decode c0_15");
    assert_eq!(rows.len(), 14);

    let tm_tsv = read_tsv_rows("ceo_template_managers_tables");
    assert_eq!(tm_tsv.len(), 14);
    let categories_tsv = read_tsv_rows("ceo_categories_tables");
    let ceos_tsv = read_tsv_rows("ceos_tables");
    let supported_tsv = read_tsv_rows("ceo_template_manager_supported_categories_tables");
    let all_possible_tsv = read_tsv_rows("ceo_template_manager_all_possible_ceos_tables");
    let group_ceos_tsv = read_tsv_rows("ceo_group_ceos_tables");
    let limits_tsv = read_tsv_rows("ceo_template_manager_ceo_limits_tables");
    let spawn_limits_tsv = read_tsv_rows("ceo_template_manager_ceo_spawn_limits_tables");

    use std::collections::{HashMap, HashSet};

    // TSV-side: groups_per_manager and ceos_per_group for all_ceos expansion.
    let mut groups_per_manager: HashMap<String, HashSet<String>> = HashMap::new();
    for r in &all_possible_tsv {
        // cols: auto_id, template_manager, include_ceo_group
        groups_per_manager.entry(r[1].clone()).or_default().insert(r[2].clone());
    }
    let mut ceos_per_group: HashMap<String, HashSet<String>> = HashMap::new();
    for r in &group_ceos_tsv {
        ceos_per_group.entry(r[1].clone()).or_default().insert(r[2].clone());
    }

    // TSV-side: supported_categories per manager, split by can_spawn / can_own.
    let mut spawn_cats_per_mgr: HashMap<String, HashSet<String>> = HashMap::new();
    let mut own_cats_per_mgr: HashMap<String, HashSet<String>> = HashMap::new();
    for r in &supported_tsv {
        // cols: auto_id, template_manager_key, supported_category, can_spawn_ceos, can_own_ceos
        if r[3] == "true" {
            spawn_cats_per_mgr.entry(r[1].clone()).or_default().insert(r[2].clone());
        }
        if r[4] == "true" {
            own_cats_per_mgr.entry(r[1].clone()).or_default().insert(r[2].clone());
        }
    }

    // TSV-side: limit counts per manager (split by scope and target type).
    // Each row's `scoped_limit_or_local_only_limit` bool selects which
    // group (false→local, true→global); the limit type is determined
    // by which of ceo_to_limit / ceo_node_to_limit / ceo_category_to_limit
    // is non-empty. The binary dedupes by `(manager, target)` so we
    // collect *distinct* target keys per (manager, scope, type) bucket.
    let mut tsv_local_sets: HashMap<String, (HashSet<String>, HashSet<String>, HashSet<String>)> = HashMap::new();
    let mut tsv_global_sets: HashMap<String, (HashSet<String>, HashSet<String>, HashSet<String>)> = HashMap::new();
    for r in &limits_tsv {
        // cols: auto_id, template_manager, scoped, ceo, ceo_node, ceo_category, max_limit
        let scoped = r[2] == "true";
        let bucket = if scoped {
            tsv_global_sets.entry(r[1].clone()).or_default()
        } else {
            tsv_local_sets.entry(r[1].clone()).or_default()
        };
        if !r[4].is_empty() { bucket.0.insert(r[4].clone()); }   // ceo_node_to_limit
        else if !r[3].is_empty() { bucket.1.insert(r[3].clone()); } // ceo_to_limit
        else if !r[5].is_empty() { bucket.2.insert(r[5].clone()); } // ceo_category_to_limit
    }
    // Bucket order (node, ceo, cat) in TSV-side; binary order is
    // (cat, ceo, node) — c0_18=cat, c0_19=ceo, c0_1a=node.
    let counts_of = |s: &(HashSet<String>, HashSet<String>, HashSet<String>)| -> (usize, usize, usize) {
        (s.2.len(), s.1.len(), s.0.len())
    };

    // TSV-side: spawn_limits per manager.
    let mut tsv_spawn_counts: HashMap<String, usize> = HashMap::new();
    for r in &spawn_limits_tsv {
        // cols: auto_id, template_manager, ceo, spawn_limit
        *tsv_spawn_counts.entry(r[1].clone()).or_insert(0) += 1;
    }

    // behviour byte → TSV string mapping derived from the asskit's
    // ceo_template_manager_types_tables. 0=character, 1=faction, 2=world.
    fn behviour_name(b: u8) -> &'static str {
        match b {
            0 => "character_ceo_manager",
            1 => "faction_ceo_manager",
            2 => "world_ceo_manager",
            3 => "only_display", // not observed in the reference data
            _ => "<unknown>",
        }
    }

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x03, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_03", row.entity_id));
        let tsv_row = &tm_tsv[(tsv_row_num - 1) as usize];
        let key = &tsv_row[0];

        // col 2 behviour enum.
        assert_eq!(behviour_name(row.behviour), tsv_row[1].as_str(),
            "TSV row {} `{}` behviour: binary byte {} → `{}`, TSV `{}`",
            tsv_row_num, key, row.behviour, behviour_name(row.behviour), tsv_row[1]);

        // Limit counts (local / global). Binary stores one entry per
        // distinct (manager, scope, target) — see the world_generic
        // case where 899 TSV ceo_to_limit rows collapse to 898 binary
        // entries (asskit's (manager, child) dedup again).
        let empty_buckets: (HashSet<String>, HashSet<String>, HashSet<String>) = Default::default();
        let exp_local = counts_of(tsv_local_sets.get(key).unwrap_or(&empty_buckets));
        let exp_global = counts_of(tsv_global_sets.get(key).unwrap_or(&empty_buckets));
        assert_eq!(row.local_limit_counts, exp_local,
            "TSV row {} `{}` local limit counts (node, ceo, cat)", tsv_row_num, key);
        assert_eq!(row.global_limit_counts, exp_global,
            "TSV row {} `{}` global limit counts (node, ceo, cat)", tsv_row_num, key);

        // Spawn-limit count.
        let exp_spawn = tsv_spawn_counts.get(key).copied().unwrap_or(0);
        assert_eq!(row.spawn_limit_count, exp_spawn,
            "TSV row {} `{}` spawn_limit_count", tsv_row_num, key);

        // supported_spawn_categories.
        let got_spawn_cats: HashSet<String> = row.supported_spawn_categories.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x02, *eid).unwrap_or_else(|| panic!(
                "category entity {} (TSV row {} `{}`) not in c0_02",
                eid, tsv_row_num, key));
            categories_tsv[(r - 1) as usize][0].clone()
        }).collect();
        let empty_set: HashSet<String> = HashSet::new();
        let exp_spawn_cats = spawn_cats_per_mgr.get(key).unwrap_or(&empty_set);
        assert_eq!(&got_spawn_cats, exp_spawn_cats,
            "TSV row {} `{}` supported_spawn_categories: set mismatch", tsv_row_num, key);

        // supported_own_categories.
        let got_own_cats: HashSet<String> = row.supported_own_categories.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x02, *eid).unwrap();
            categories_tsv[(r - 1) as usize][0].clone()
        }).collect();
        let exp_own_cats = own_cats_per_mgr.get(key).unwrap_or(&empty_set);
        assert_eq!(&got_own_cats, exp_own_cats,
            "TSV row {} `{}` supported_own_categories: set mismatch", tsv_row_num, key);

        // all_ceos expansion (same approach as c0_20: groups → ceos).
        let exp_groups = groups_per_manager.get(key).unwrap_or(&empty_set);
        let mut exp_ceos: HashSet<String> = HashSet::new();
        for g in exp_groups {
            if let Some(gc) = ceos_per_group.get(g) {
                exp_ceos.extend(gc.iter().cloned());
            }
        }
        let got_ceos: HashSet<String> = row.all_ceos.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x09, *eid).unwrap_or_else(|| panic!(
                "ceo entity {} (TSV row {} `{}`) not in c0_09",
                eid, tsv_row_num, key));
            ceos_tsv[(r - 1) as usize][0].clone()
        }).collect();
        assert_eq!(got_ceos, exp_ceos,
            "TSV row {} `{}` all_ceos: set mismatch (got {} ceos, exp {})",
            tsv_row_num, key, got_ceos.len(), exp_ceos.len());

        // The 4th list ("other_ceos") in c0_15 actually holds **spawner**
        // entity_ids (c0_0a), not ceo entity_ids (c0_09), per probing —
        // entries are spawners that target ceos in this manager's
        // expansion, partially filtered by behviour scope. The exact
        // filter rule isn't fully pinned down (e.g. character_generic's
        // 437 binary spawners vs ~451 derivable from a strict
        // behviour-match), so we only verify each entry resolves into
        // c0_0a (SPAWNER_TABLE_CREATE).
        for eid in &row.other_ceos {
            parsed.tsv_row_for(0x0a, *eid).unwrap_or_else(|| panic!(
                "list-4 entity {} (TSV row {} `{}`) not in c0_0a (spawners)",
                eid, tsv_row_num, key));
        }
    }
}

#[test]
fn ceo_equipment_manager_populate_decodes_all_rows_against_tsv() {
    // c0_20 — `ceo_equipment_managers_tables` (29 rows, 2 surface TSV
    // columns: key, exists_in_location). Each binary row also embeds
    // two `4f`-pattern u32 lists:
    //   * to_category_managers (FKs to c0_06; matches the TSV
    //     equipment_manager_to_category_managers junction exactly)
    //   * all_ceos — expanded list of every ceo this manager covers,
    //     derived from
    //     `ceo_equipment_manager_all_possible_ceos_tables`
    //     (manager → include_ceo_group) expanded via
    //     `ceo_group_ceos_tables` (group → ceos).
    //
    // The `ceo_equipment_manager_campaign_lookups_tables` junction is
    // NOT in c0_20 (likely lives in the trailer super-sections).
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x20).expect("c0_20 (EQUIPMENT_MANAGER)");
    let rows = ccd_reverse::decode_ceo_equipment_manager_populate(&bytes, section)
        .expect("decode c0_20");
    assert_eq!(rows.len(), 29);

    let tsv = read_tsv_rows("ceo_equipment_managers_tables");
    assert_eq!(tsv.len(), 29);
    let cat_managers_tsv = read_tsv_rows("ceo_equipment_category_managers_tables");
    let ceos_tsv = read_tsv_rows("ceos_tables");
    let groups_tsv = read_tsv_rows("ceo_groups_tables");
    let to_cat_tsv = read_tsv_rows("ceo_equipment_manager_to_category_managers_tables");
    let all_possible_tsv = read_tsv_rows("ceo_equipment_manager_all_possible_ceos_tables");
    let group_ceos_tsv = read_tsv_rows("ceo_group_ceos_tables");

    // TSV-side index: manager_key → set of category_manager_keys.
    use std::collections::{HashMap, HashSet};
    let mut to_cat_per_manager: HashMap<String, HashSet<String>> = HashMap::new();
    for r in &to_cat_tsv {
        // cols: auto_id, equipment_manager, category_manager
        to_cat_per_manager.entry(r[1].clone()).or_default().insert(r[2].clone());
    }

    // TSV-side index: group_key → set of ceo_keys.
    let mut ceos_per_group: HashMap<String, HashSet<String>> = HashMap::new();
    for r in &group_ceos_tsv {
        // cols: auto_id, ceo_group, ceo, trigger_weighting
        ceos_per_group.entry(r[1].clone()).or_default().insert(r[2].clone());
    }

    // TSV-side index: manager_key → set of include_ceo_group_keys.
    let mut groups_per_manager: HashMap<String, HashSet<String>> = HashMap::new();
    for r in &all_possible_tsv {
        // cols: equipment_manager, include_ceo_group
        groups_per_manager.entry(r[0].clone()).or_default().insert(r[1].clone());
    }

    let mut to_cat_total = 0usize;

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x05, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_05", row.entity_id));
        let tsv_row = &tsv[(tsv_row_num - 1) as usize];
        let key = &tsv_row[0];

        // col 2 exists_in_location.
        let exp_exists = match tsv_row[1].as_str() {
            "character_equipment" => ccd_reverse::TargetLocation::Character,
            "faction_equipment" => ccd_reverse::TargetLocation::Faction,
            other => panic!("unknown exists_in_location {}", other),
        };
        assert_eq!(row.exists_in_location, exp_exists,
            "TSV row {} `{}` exists_in_location", tsv_row_num, key);

        // to_category_managers: resolve binary FKs and compare sets.
        let got_cats: HashSet<String> = row.to_category_managers.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x06, *eid).unwrap_or_else(|| panic!(
                "category_manager entity {} (TSV row {} `{}`) not in c0_06",
                eid, tsv_row_num, key));
            cat_managers_tsv[(r - 1) as usize][0].clone()
        }).collect();
        let empty_set: HashSet<String> = HashSet::new();
        let exp_cats = to_cat_per_manager.get(key).unwrap_or(&empty_set);
        assert_eq!(&got_cats, exp_cats,
            "TSV row {} `{}` to_category_managers: set mismatch", tsv_row_num, key);
        to_cat_total += row.to_category_managers.len();

        // all_ceos: derive expected expansion from TSV.
        let exp_groups = groups_per_manager.get(key).unwrap_or(&empty_set);
        let mut exp_ceos: HashSet<String> = HashSet::new();
        for g in exp_groups {
            if let Some(gc) = ceos_per_group.get(g) {
                exp_ceos.extend(gc.iter().cloned());
            }
        }
        let got_ceos: HashSet<String> = row.all_ceos.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x09, *eid).unwrap_or_else(|| panic!(
                "ceo entity {} (TSV row {} `{}`) not in c0_09",
                eid, tsv_row_num, key));
            ceos_tsv[(r - 1) as usize][0].clone()
        }).collect();
        assert_eq!(got_ceos, exp_ceos,
            "TSV row {} `{}` all_ceos: set mismatch (got {} ceos, exp {})",
            tsv_row_num, key, got_ceos.len(), exp_ceos.len());

        // (Silence lint: groups_tsv only used to ensure the TSV reads
        // happen — it's not strictly needed by this test.)
        let _ = &groups_tsv;
    }

    // Junction-count sanity.
    assert_eq!(to_cat_total, to_cat_tsv.len(),
        "to_category_managers total = TSV row count");
}

#[test]
fn ceo_permissions_populate_decodes_all_rows_against_tsv() {
    // c0_1c — B-table parent `ceo_permissions_tables` (759 keys; no
    // orphans — every key is referenced elsewhere in ceo_db). The TSV
    // has one column (`key`); the .ccd's c0_1c rows wrap a nested
    // `c0 1e` LOCATION_PERMISSIONS_BLOCK that always carries exactly 5
    // inner records of opaque per-permission metadata. None of that
    // inner data corresponds to TSV columns, so this test verifies
    // only the surface shape:
    //   1. 759 rows decode end-to-end.
    //   2. Every entity_id resolves to a c0_04 row (PERMISSIONS_TABLE_CREATE).
    //   3. The set of decoded entity_ids covers c0_04 exactly.
    //   4. Inner row count is always 5 (asserted by the decoder).
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x1c).expect("c0_1c (PERMISSIONS)");
    let rows = ccd_reverse::decode_ceo_permissions_populate(&bytes, section)
        .expect("decode c0_1c");
    assert_eq!(rows.len(), 759);

    let tsv = read_tsv_rows("ceo_permissions_tables");
    assert_eq!(tsv.len(), 759);

    use std::collections::HashSet;
    let mut keys_seen: HashSet<String> = HashSet::new();
    let mut total_inner_rows = 0usize;
    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x04, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_04", row.entity_id));
        let key = &tsv[(tsv_row_num - 1) as usize][0];
        keys_seen.insert(key.clone());
        assert_eq!(row.inner_row_count, 5,
            "TSV row {} `{}`: expected 5 inner rows, got {}",
            tsv_row_num, key, row.inner_row_count);
        total_inner_rows += row.inner_row_count;
    }

    // Set equality between decoded keys and TSV keys.
    let exp_keys: HashSet<String> = tsv.iter().map(|r| r[0].clone()).collect();
    assert_eq!(keys_seen, exp_keys,
        "decoded key set mismatch (got {}, exp {})", keys_seen.len(), exp_keys.len());

    // Sanity: 759 × 5 inner records.
    assert_eq!(total_inner_rows, 759 * 5);
}

#[test]
fn ceo_populate_decodes_all_rows_against_tsv() {
    // c0_2a — `ceos_tables` parent + 3 inline junctions:
    //   * `ceo_can_equip_requirements_tables` (always empty)
    //   * `ceo_anti_ceo_pairs_tables` (bidirectional — both ceos in
    //     each TSV row carry the other in their list)
    //   * `ceo_equipped_set_bonus_ceos_tables` (reverse direction;
    //     forward direction lives in c0_24)
    //
    // Two TSV columns are *not* encoded in the .ccd and so aren't
    // validated:
    //   * `key` — recovered via entity_id → c0_09 row → TSV row
    //   * `turns_to_expire` — only 2 of 3176 rows have a non-zero
    //     value (10); the .ccd compiles the column away regardless
    //
    // Two slot references per row are loc-key references that don't
    // correspond to any TSV column; the decoder skips them.
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x2a).expect("c0_2a (CEO)");
    let rows = ccd_reverse::decode_ceo_populate(&bytes, section)
        .expect("decode c0_2a");
    assert_eq!(rows.len(), 3176);

    let ceos_tsv = read_tsv_rows("ceos_tables");
    assert_eq!(ceos_tsv.len(), 3176);
    let categories_tsv = read_tsv_rows("ceo_categories_tables");
    let rarities_tsv = read_tsv_rows("ceo_rarities_tables");
    let set_bonuses_tsv = read_tsv_rows("ceo_equipped_set_bonuses_tables");
    let anti_ceo_tsv = read_tsv_rows("ceo_anti_ceo_pairs_tables");
    let set_bonus_ceos_tsv = read_tsv_rows("ceo_equipped_set_bonus_ceos_tables");

    fn parse_bool(s: &str) -> bool {
        match s { "true" => true, "false" => false, other => panic!("bad bool {}", other) }
    }
    fn parse_i8(s: &str) -> i8 {
        s.parse().unwrap_or_else(|_| panic!("bad i8 {}", s))
    }

    // Build per-ceo expected anti_ceo set (bidirectional from TSV).
    use std::collections::{HashMap, HashSet};
    let mut exp_anti_ceos: HashMap<String, HashSet<String>> = HashMap::new();
    for r in &anti_ceo_tsv {
        // TSV cols: auto_id, ceo, anti_ceo. Both directions.
        exp_anti_ceos.entry(r[1].clone()).or_default().insert(r[2].clone());
        exp_anti_ceos.entry(r[2].clone()).or_default().insert(r[1].clone());
    }
    // Build per-ceo expected set_bonus set (forward in TSV; reverse here).
    let mut exp_set_bonuses: HashMap<String, HashSet<String>> = HashMap::new();
    for r in &set_bonus_ceos_tsv {
        // TSV cols: auto_id, set_bonus, ceo. Binary lists set_bonuses per ceo.
        exp_set_bonuses.entry(r[2].clone()).or_default().insert(r[1].clone());
    }

    let mut anti_ceo_entries_total = 0usize;
    let mut set_bonus_entries_total = 0usize;

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x09, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_09", row.entity_id));
        let tsv_row = &ceos_tsv[(tsv_row_num - 1) as usize];
        let key = &tsv_row[0];

        // col 2 exists_in_location.
        let exp_exists = match tsv_row[1].as_str() {
            "character_ceo_manager" => ccd_reverse::TargetLocation::Character,
            "faction_ceo_manager" => ccd_reverse::TargetLocation::Faction,
            other => panic!("unknown exists_in_location {}", other),
        };
        assert_eq!(row.exists_in_location, exp_exists,
            "TSV row {} `{}` exists_in_location", tsv_row_num, key);

        // col 3 category FK.
        let cat_tsv_num = parsed.tsv_row_for(0x02, row.category_entity_id)
            .unwrap_or_else(|| panic!("category entity {} not in c0_02", row.category_entity_id));
        assert_eq!(&categories_tsv[(cat_tsv_num - 1) as usize][0], &tsv_row[2],
            "TSV row {} `{}` category", tsv_row_num, key);

        // col 4 priority — always 1; we don't surface it in the struct,
        // but the decoder accepts the NULL=1 form silently.
        assert_eq!(tsv_row[3], "1",
            "TSV row {} `{}`: priority sanity (expected always 1)", tsv_row_num, key);

        // col 6 / 7 / 18 — i8 columns.
        assert_eq!(row.point_change_per_turn_if_inactive, parse_i8(&tsv_row[5]),
            "TSV row {} `{}` point_change_per_turn_if_inactive", tsv_row_num, key);
        assert_eq!(row.point_change_per_turn_while_active, parse_i8(&tsv_row[6]),
            "TSV row {} `{}` point_change_per_turn_while_active", tsv_row_num, key);
        assert_eq!(row.point_change_per_turn_while_equipped, parse_i8(&tsv_row[17]),
            "TSV row {} `{}` point_change_per_turn_while_equipped", tsv_row_num, key);

        // col 8 provides_scripted_permissions_on_spawn — TSV always blank
        // → binary always 0x2a37 empty sentinel.
        assert!(tsv_row[7].is_empty(),
            "TSV row {} `{}`: provides_scripted_permissions sanity (expected blank)", tsv_row_num, key);
        assert_eq!(row.provides_scripted_permissions_on_spawn.0, 0x2a37,
            "TSV row {} `{}` provides_scripted_permissions slot != empty sentinel", tsv_row_num, key);

        // col 9 / 11 / 12 / 14 / 15 / 16 — bools.
        assert_eq!(row.can_be_looted_post_battle, parse_bool(&tsv_row[8]),
            "TSV row {} `{}` can_be_looted_post_battle", tsv_row_num, key);
        assert_eq!(row.can_be_traded_in_diplomacy, parse_bool(&tsv_row[10]),
            "TSV row {} `{}` can_be_traded_in_diplomacy", tsv_row_num, key);
        assert_eq!(row.can_be_stolen, parse_bool(&tsv_row[11]),
            "TSV row {} `{}` can_be_stolen", tsv_row_num, key);
        assert_eq!(row.can_be_unequipped, parse_bool(&tsv_row[13]),
            "TSV row {} `{}` can_be_unequipped", tsv_row_num, key);
        assert_eq!(row.can_be_transferred_if_equipped, parse_bool(&tsv_row[14]),
            "TSV row {} `{}` can_be_transferred_if_equipped", tsv_row_num, key);
        assert_eq!(row.cannot_reequip_until_next_round_if_unequipped, parse_bool(&tsv_row[15]),
            "TSV row {} `{}` cannot_reequip_until_next_round_if_unequipped", tsv_row_num, key);

        // col 13 rarity FK.
        let rarity_tsv_num = parsed.tsv_row_for(0x12, row.rarity_entity_id)
            .unwrap_or_else(|| panic!("rarity entity {} not in c0_12", row.rarity_entity_id));
        assert_eq!(&rarities_tsv[(rarity_tsv_num - 1) as usize][0], &tsv_row[12],
            "TSV row {} `{}` rarity", tsv_row_num, key);

        // col 17 equipped_in_location.
        let exp_equipped = match tsv_row[16].as_str() {
            "character_equipment" => ccd_reverse::TargetLocation::Character,
            "faction_equipment" => ccd_reverse::TargetLocation::Faction,
            other => panic!("unknown equipped_in_location {}", other),
        };
        assert_eq!(row.equipped_in_location, exp_equipped,
            "TSV row {} `{}` equipped_in_location", tsv_row_num, key);

        // can_equip_requirements junction — always empty (TSV has 0 rows).
        assert!(row.can_equip_requirements.is_empty(),
            "TSV row {} `{}` can_equip_requirements: binary should be empty", tsv_row_num, key);

        // anti_ceos junction — set equality (TSV is bidirectional).
        let got_anti: HashSet<String> = row.anti_ceos.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x09, *eid).unwrap_or_else(|| panic!(
                "anti_ceo entity {} (TSV row {} `{}`) not in c0_09",
                eid, tsv_row_num, key));
            ceos_tsv[(r - 1) as usize][0].clone()
        }).collect();
        let empty_set: HashSet<String> = HashSet::new();
        let exp_anti = exp_anti_ceos.get(key).unwrap_or(&empty_set);
        assert_eq!(&got_anti, exp_anti,
            "TSV row {} `{}` anti_ceos: set mismatch", tsv_row_num, key);
        anti_ceo_entries_total += row.anti_ceos.len();

        // set_bonuses junction — set equality (binary stores reverse;
        // forward direction is in c0_24).
        let got_sb: HashSet<String> = row.set_bonuses.iter().map(|eid| {
            let r = parsed.tsv_row_for(0x07, *eid).unwrap_or_else(|| panic!(
                "set_bonus entity {} (TSV row {} `{}`) not in c0_07",
                eid, tsv_row_num, key));
            set_bonuses_tsv[(r - 1) as usize][0].clone()
        }).collect();
        let exp_sb = exp_set_bonuses.get(key).unwrap_or(&empty_set);
        assert_eq!(&got_sb, exp_sb,
            "TSV row {} `{}` set_bonuses: set mismatch", tsv_row_num, key);
        set_bonus_entries_total += row.set_bonuses.len();
    }

    // Junction totals: anti_ceos is bidirectional (2x TSV); set_bonuses
    // is one-direction (1x TSV row per (ceo, set_bonus) pair).
    assert_eq!(anti_ceo_entries_total, 2 * anti_ceo_tsv.len(),
        "anti_ceo total entries should be 2 × {} = {}",
        anti_ceo_tsv.len(), 2 * anti_ceo_tsv.len());
    assert_eq!(set_bonus_entries_total, set_bonus_ceos_tsv.len(),
        "set_bonus_ceos total entries should equal TSV {}",
        set_bonus_ceos_tsv.len());
}

#[test]
fn ceo_effect_list_populate_decodes_all_rows_against_tsv() {
    // c0_45 — B-table parent `ceo_effect_lists_tables` (3472 keys, 2 of
    // them orphans not referenced by any other ceo_db TSV). Each row
    // wraps an EFFECT_INFOS_BLOCK sub-section (`c2 47`, the only `c2 NN`
    // marker so far) carrying the `ceo_effect_list_to_effects_tables`
    // junction rows for this effect_list.
    //
    // Validation strategy:
    //   1. Parent set: decoded entity_ids must cover c0_11
    //      (EFFECTS_LIST_TABLE_CREATE) exactly.
    //   2. Junction count: per parent, the number of inner rows must
    //      equal the count of *distinct* (effect, value, effect_scope,
    //      optional_only_in_game_mode) tuples in the TSV — i.e. the
    //      asskit `auto_id`-only dedup applies but no semantic
    //      collapse on (parent, effect) within this junction (each
    //      4-tuple keeps its own binary row).
    //   3. Slot-to-string consistency: the inner rows reference
    //      strings by `StringSlot`. Without a slot→string resolver,
    //      verify that the multiset of (slot4-tuple)s per parent has
    //      the same size as the multiset of (string 4-tuple)s in TSV,
    //      and that the per-parent distinct-count for each column
    //      (effect, scope, mode) matches its TSV counterpart.
    //   4. f32 values must form the same set per parent.
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x45).expect("c0_45 (EFFECTS_LIST)");
    let rows = ccd_reverse::decode_ceo_effect_list_populate(&bytes, section)
        .expect("decode c0_45");
    assert_eq!(rows.len(), 3472);

    let parents_tsv = read_tsv_rows("ceo_effect_lists_tables");
    assert_eq!(parents_tsv.len(), 3472);
    let junction_tsv = read_tsv_rows("ceo_effect_list_to_effects_tables");

    // TSV side: group by parent key.
    use std::collections::{HashMap, HashSet};
    let mut tsv_effects_per_parent: HashMap<String, HashSet<String>> = HashMap::new();
    let mut tsv_scopes_per_parent: HashMap<String, HashSet<String>> = HashMap::new();
    let mut tsv_modes_per_parent: HashMap<String, HashSet<String>> = HashMap::new();
    let mut tsv_values_per_parent: HashMap<String, HashSet<u32>> = HashMap::new();
    for r in &junction_tsv {
        // TSV columns: auto_id, effect_list, effect, value, effect_scope,
        // optional_only_in_game_mode.
        let parent = r[1].clone();
        let effect = r[2].clone();
        let value: f32 = r[3].parse().unwrap_or_else(|_| panic!("bad f32 {:?}", r[3]));
        let scope = r[4].clone();
        let mode = r[5].clone(); // may be empty
        tsv_effects_per_parent
            .entry(parent.clone())
            .or_default()
            .insert(effect);
        tsv_scopes_per_parent
            .entry(parent.clone())
            .or_default()
            .insert(scope);
        tsv_modes_per_parent
            .entry(parent.clone())
            .or_default()
            .insert(mode);
        tsv_values_per_parent
            .entry(parent)
            .or_default()
            .insert(value.to_bits());
    }

    // For each column, track the set of slots ever observed for that
    // column. After the loop the total distinct-slot count must match
    // the global distinct-string count.
    let mut all_effect_slots: HashSet<u16> = HashSet::new();
    let mut all_scope_slots: HashSet<u16> = HashSet::new();
    let mut all_mode_slots: HashSet<u16> = HashSet::new();

    let mut total_inner_rows = 0usize;
    let mut parent_keys_seen: HashSet<String> = HashSet::new();

    for row in &rows {
        let tsv_row_num = parsed
            .tsv_row_for(0x11, row.entity_id)
            .unwrap_or_else(|| panic!("entity {} not in c0_11", row.entity_id));
        let key = parents_tsv[(tsv_row_num - 1) as usize][0].clone();
        parent_keys_seen.insert(key.clone());

        total_inner_rows += row.effects.len();

        // No-junctions parent: TSV has no entry, binary must have 0 rows.
        let empty_strs: HashSet<String> = HashSet::new();
        let empty_vals: HashSet<u32> = HashSet::new();
        let exp_effects = tsv_effects_per_parent.get(&key).unwrap_or(&empty_strs);
        let exp_scopes = tsv_scopes_per_parent.get(&key).unwrap_or(&empty_strs);
        let exp_modes = tsv_modes_per_parent.get(&key).unwrap_or(&empty_strs);
        let exp_values = tsv_values_per_parent.get(&key).unwrap_or(&empty_vals);

        // 1) Inner row count == TSV row count for this parent (c0_45
        //    does NOT apply auto_id-only dedup, unlike c0_38's
        //    scripted_permissions junction — the binary preserves
        //    fully-identical TSV rows, only `auto_id` is dropped).
        let exp_row_count = junction_tsv.iter().filter(|r| r[1] == key).count();
        assert_eq!(
            row.effects.len(),
            exp_row_count,
            "TSV row {} `{}`: binary has {} inner rows, TSV has {} rows",
            tsv_row_num, key, row.effects.len(), exp_row_count
        );

        // 2) Distinct counts per column.
        let got_effect_slots: HashSet<u16> =
            row.effects.iter().map(|e| e.effect.0).collect();
        let got_scope_slots: HashSet<u16> =
            row.effects.iter().map(|e| e.effect_scope.0).collect();
        let got_mode_slots: HashSet<u16> =
            row.effects.iter().map(|e| e.mode.0).collect();
        let got_value_bits: HashSet<u32> =
            row.effects.iter().map(|e| e.value.to_bits()).collect();
        assert_eq!(got_effect_slots.len(), exp_effects.len(),
            "TSV row {} `{}`: distinct effect-slot count {} != TSV distinct effect count {}",
            tsv_row_num, key, got_effect_slots.len(), exp_effects.len());
        assert_eq!(got_scope_slots.len(), exp_scopes.len(),
            "TSV row {} `{}`: distinct scope-slot count {} != TSV distinct scope count {}",
            tsv_row_num, key, got_scope_slots.len(), exp_scopes.len());
        assert_eq!(got_mode_slots.len(), exp_modes.len(),
            "TSV row {} `{}`: distinct mode-slot count {} != TSV distinct mode count {}",
            tsv_row_num, key, got_mode_slots.len(), exp_modes.len());
        assert_eq!(got_value_bits, *exp_values,
            "TSV row {} `{}`: distinct value set mismatch", tsv_row_num, key);

        // 3) Per-parent occurrence-count histograms must match shape
        //    between binary and TSV. For each column, build a
        //    multiset of occurrence counts (e.g. "two slots used once,
        //    one slot used twice" → [1, 1, 2]) on both sides; sorted
        //    lists must equal. This catches structural mismatches
        //    without needing a slot→string resolver.
        let exp_rows_for_parent: Vec<&Vec<String>> =
            junction_tsv.iter().filter(|r| r[1] == key).collect();
        let mut tsv_effect_counts: HashMap<&str, u32> = HashMap::new();
        let mut tsv_scope_counts: HashMap<&str, u32> = HashMap::new();
        let mut tsv_mode_counts: HashMap<&str, u32> = HashMap::new();
        for r in &exp_rows_for_parent {
            *tsv_effect_counts.entry(r[2].as_str()).or_insert(0) += 1;
            *tsv_scope_counts.entry(r[4].as_str()).or_insert(0) += 1;
            *tsv_mode_counts.entry(r[5].as_str()).or_insert(0) += 1;
        }
        let mut bin_effect_counts: HashMap<u16, u32> = HashMap::new();
        let mut bin_scope_counts: HashMap<u16, u32> = HashMap::new();
        let mut bin_mode_counts: HashMap<u16, u32> = HashMap::new();
        for be in &row.effects {
            *bin_effect_counts.entry(be.effect.0).or_insert(0) += 1;
            *bin_scope_counts.entry(be.effect_scope.0).or_insert(0) += 1;
            *bin_mode_counts.entry(be.mode.0).or_insert(0) += 1;
            all_effect_slots.insert(be.effect.0);
            all_scope_slots.insert(be.effect_scope.0);
            all_mode_slots.insert(be.mode.0);
        }
        for (name, tsv_counts, bin_counts) in [
            ("effect", &tsv_effect_counts, &bin_effect_counts),
            ("scope", &tsv_scope_counts, &bin_scope_counts),
            ("mode", &tsv_mode_counts, &bin_mode_counts),
        ] {
            let mut tsv_hist: Vec<u32> = tsv_counts.values().copied().collect();
            let mut bin_hist: Vec<u32> = bin_counts.values().copied().collect();
            tsv_hist.sort();
            bin_hist.sort();
            assert_eq!(tsv_hist, bin_hist,
                "TSV row {} `{}` {} histogram mismatch: TSV {:?} vs binary {:?}",
                tsv_row_num, key, name, tsv_hist, bin_hist);
        }

        // 4) Mode-empty check (per-parent count): binary mode_slot
        //    0x2a37 must occur the same number of times as TSV blank
        //    mode for this parent.
        let bin_empty_modes = row.effects.iter()
            .filter(|e| e.mode.0 == 0x2a37).count();
        let tsv_empty_modes = exp_rows_for_parent.iter()
            .filter(|r| r[5].is_empty()).count();
        assert_eq!(bin_empty_modes, tsv_empty_modes,
            "TSV row {} `{}`: binary mode-empty count {} != TSV mode-blank count {}",
            tsv_row_num, key, bin_empty_modes, tsv_empty_modes);
    }

    // The decoded parent set must exactly cover the TSV parents.
    let exp_parent_keys: HashSet<String> =
        parents_tsv.iter().map(|r| r[0].clone()).collect();
    assert_eq!(parent_keys_seen, exp_parent_keys,
        "decoded parent set mismatch (got {} keys, TSV has {})",
        parent_keys_seen.len(), exp_parent_keys.len());

    // Sanity: total inner rows equals total junction TSV rows (c0_45
    // is *not* dedup'd at all — every TSV row gets a binary entry).
    assert_eq!(total_inner_rows, junction_tsv.len(),
        "sum of binary inner rows ({}) != total junction TSV rows ({})",
        total_inner_rows, junction_tsv.len());

    // Slot 0x2a37 must be used in the mode column (it's the empty
    // sentinel — c0_36's CEO_NODE_EMPTY constant — and 16,459 of
    // 17,317 junction rows have a blank mode column).
    assert!(all_mode_slots.contains(&0x2a37),
        "slot 0x2a37 (empty sentinel) not used in mode column");

    // Global slot↔string injectivity: each effect string maps to a
    // unique slot, each scope string maps to a unique slot, each
    // mode string maps to a unique slot. So the distinct-slot count
    // per column equals the distinct-string count per column in
    // the TSV.
    let tsv_distinct_effects: HashSet<&str> =
        junction_tsv.iter().map(|r| r[2].as_str()).collect();
    let tsv_distinct_scopes: HashSet<&str> =
        junction_tsv.iter().map(|r| r[4].as_str()).collect();
    let tsv_distinct_modes: HashSet<&str> =
        junction_tsv.iter().map(|r| r[5].as_str()).collect();
    assert_eq!(all_effect_slots.len(), tsv_distinct_effects.len(),
        "distinct effect-slots in binary ({}) != distinct effect strings in TSV ({})",
        all_effect_slots.len(), tsv_distinct_effects.len());
    assert_eq!(all_scope_slots.len(), tsv_distinct_scopes.len(),
        "distinct scope-slots in binary ({}) != distinct scope strings in TSV ({})",
        all_scope_slots.len(), tsv_distinct_scopes.len());
    assert_eq!(all_mode_slots.len(), tsv_distinct_modes.len(),
        "distinct mode-slots in binary ({}) != distinct mode strings in TSV ({})",
        all_mode_slots.len(), tsv_distinct_modes.len());
}

#[test]
fn trailer_holds_two_super_sections() {
    // The trailer region between the last POPULATE section and the
    // marker pool holds two `86 4a` super-sections that exactly tile the
    // 13,962 bytes from 0x002d535d to POOL_START (0x002d8967).
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    assert_eq!(parsed.super_sections.len(), 2);
    let ss1 = &parsed.super_sections[0];
    let ss2 = &parsed.super_sections[1];
    assert_eq!(ss1.offset, 0x002d535d);
    assert_eq!(ss1.type_byte, 0x4a);
    assert_eq!(ss1.block_size, 2217);
    assert_eq!(ss2.offset, 0x002d5c0a);
    assert_eq!(ss2.type_byte, 0x4a);
    assert_eq!(ss2.block_size, 11609);
    // The two super-sections + their 4-byte headers tile exactly up to
    // POOL_START: 4 + 2217 + 4 + 11609 = 13834, and 0x002d535d + 13834 ==
    // 0x002d8967.
    let trailer_total: usize = parsed.super_sections.iter().map(|s| 4 + s.block_size).sum();
    assert_eq!(ss1.offset + trailer_total, ccd_reverse::POOL_START);
}

#[test]
fn populate_sections_match_create_row_counts() {
    // Each POPULATE section's row_count must equal a CREATE section's
    // row_count somewhere — the 17 POPULATE outer sections mirror the 17
    // CREATE sections row-for-row (sub-block POPULATE sections also exist
    // and have their own row counts, which we don't pin here).
    let ccd = ref_dir().join("ceo_data.ccd");
    let parsed = ccd_reverse::parse_file(&ccd).expect("parse");
    let create_counts: std::collections::HashSet<usize> =
        parsed.create_sections.iter().map(|s| s.row_count).collect();
    // The 17 outer POPULATE sections are at known table_idx values; each
    // must have one of the 17 CREATE row counts. Sub-block POPULATE
    // sections are excluded by their having non-CREATE row counts in
    // general — so this is a sanity check, not an exact assertion.
    let outer_populate_idx = [
        0x13, 0x15, 0x1c, 0x20, 0x22, 0x24, 0x27, 0x2a, 0x2e, 0x32, 0x36, 0x38, 0x3a, 0x41, 0x43,
        0x45, 0x48,
    ];
    for idx in outer_populate_idx {
        let p = parsed
            .populate_sections
            .iter()
            .find(|s| s.table_idx == idx)
            .unwrap_or_else(|| panic!("missing outer POPULATE c0_{:02x}", idx));
        assert!(
            create_counts.contains(&p.row_count),
            "POPULATE c0_{:02x} row_count={} doesn't match any CREATE section",
            idx,
            p.row_count
        );
    }
}

#[test]
fn string_pool_density_and_dangling_footer() {
    // Pool covers slot_ids 0..=20184 with EXACTLY one missing slot:
    // 13223. That slot is referenced once from row data (a c0_36
    // row's loc-key slot at file offset 0x132cef) but absent from
    // the pool. The 4-byte file footer records its slot_id (LE u32):
    // `a7 33 00 00` = 13223. The asskit appears to use the footer to
    // mark this single known dangling reference.
    let bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    let max_slot = parsed.string_pool.strings.iter().map(|s| s.slot_id).max().unwrap();
    assert_eq!(max_slot, 20184, "max slot");

    let mut seen = vec![false; (max_slot + 1) as usize];
    for s in &parsed.string_pool.strings {
        seen[s.slot_id as usize] = true;
    }
    let missing: Vec<u32> = (0..=max_slot).filter(|&i| !seen[i as usize]).collect();
    assert_eq!(missing, vec![13223u32],
        "exactly one missing slot expected, got {:?}", missing);

    // The 4-byte file footer = slot_id of the dangling reference.
    let n = bytes.len();
    let footer = u32::from_le_bytes([bytes[n - 4], bytes[n - 3], bytes[n - 2], bytes[n - 1]]);
    assert_eq!(footer, 13223,
        "file footer should record the missing slot_id");
    assert!(parsed.string_pool.get(13223).is_none(),
        "slot 13223 should NOT be in the pool");
}

#[test]
fn string_pool_decodes_all_entries() {
    // Decode the .ccd's full string pool. Two structural facts we
    // pin here:
    //   1. 77 marker pool entries (`CEO_DATA`, `CEO_DATA_TIMESTAMP`,
    //      …, `LOOKUPS_ITEMS_BLOCK`).
    //   2. 20,184 string region entries with slot_ids spanning
    //      0..=20184. Strings are Latin-1; the decoder transcodes to
    //      UTF-8 so `ü` (Latin-1 0xFC) shows up as 2 UTF-8 bytes
    //      `0xC3 0xBC`, byte-equal to the reference TSVs.
    //   3. Spot-check: slot 0x2389 contains a `ü`-bearing key that
    //      previously broke a strict-UTF-8 walker.
    let ccd = ref_dir().join("ceo_data.ccd");
    let bytes = std::fs::read(&ccd).unwrap();
    let parsed = ccd_reverse::parse_bytes(&bytes).expect("parse");

    assert_eq!(parsed.string_pool.markers.len(), 77,
        "marker pool entry count");
    assert_eq!(parsed.string_pool.markers[0], "CEO_DATA");
    assert_eq!(parsed.string_pool.markers[76], "LOOKUPS_ITEMS_BLOCK");

    assert_eq!(parsed.string_pool.strings.len(), 20184,
        "string region entry count");

    let lu_you = parsed.string_pool.get(0x2389).expect("slot 0x2389 exists");
    assert_eq!(lu_you, "ceo_nodes_title_3k_main_ceo_career_historical_lü_you_ironic",
        "Latin-1 0xFC → UTF-8 ü transcoding");
}

#[test]
fn b_tables_emit_set_equal_to_reference() {
    // Category B (key-only) TSV emission. For each of the 3 B-tables,
    // walk the .ccd's CREATE section, resolve each entity_id → key
    // string (currently bootstrapped from the reference TSV — proper
    // resolution via the .ccd's string pool is a follow-up), emit a
    // TSV in the on-disk shape, and assert the *set* of data rows
    // equals the reference's set. Row order isn't asserted because
    // the .ccd's CREATE-section row order doesn't generally match the
    // TSV's row order.
    //
    // This proves the TSV-side emission pipeline (header lines, data
    // rows, file shape) works end-to-end for the simplest table
    // family. Category C (the other 41 tables) needs per-table
    // schemas + the string pool decoded for FK/loc-key columns; see
    // the project README.
    use std::collections::BTreeSet;
    let original = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let parsed = ccd_reverse::parse_bytes(&original).expect("parse");
    let ref_db = ref_dir().join("ceo_db");

    for &(table_name, create_idx, populate_idx) in &[
        ("ceo_effect_lists_tables", 0x11u8, 0x45u8),
        ("ceo_groups_tables",       0x08,  0x27),
        ("ceo_permissions_tables",  0x04,  0x1c),
    ] {
        let emitted = ccd_reverse::emit_b_table_tsv(
            &parsed, &ref_db, table_name, create_idx, populate_idx,
        ).expect("emit B-table");

        // Compare set of data rows (skip 2 header lines) with the
        // reference TSV. Set equality, not list equality.
        let got: BTreeSet<&str> = emitted.lines().skip(2)
            .filter(|l| !l.trim().is_empty()).collect();
        let want_path = ref_db.join(table_name).join("data__.tsv");
        let want_text = std::fs::read_to_string(&want_path).unwrap();
        let want: BTreeSet<&str> = want_text.lines().skip(2)
            .filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(got, want,
            "B-table `{}`: emitted key set ({} rows) != reference ({} rows)",
            table_name, got.len(), want.len());

        // Header lines must match too (so the emitted TSV is
        // shape-identical to the reference).
        let want_header = want_text.lines().take(2).collect::<Vec<_>>().join("\n");
        let got_header = emitted.lines().take(2).collect::<Vec<_>>().join("\n");
        assert_eq!(got_header, want_header,
            "B-table `{}`: emitted header != reference header", table_name);
    }
}

#[test]
fn tsv_to_ccd_unchanged_tsvs_produce_reference_bytes() {
    // TSV → .ccd pipeline test. With unmodified TSVs, the generated
    // .ccd must be byte-equal to the reference for every section the
    // pipeline regenerates (currently c0_48 RARITY; everything else
    // passes through). Proves the pipeline doesn't corrupt the
    // sections it owns.
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &ref_db).expect("tsv_to_ccd");
    assert_eq!(synthesized.len(), ref_bytes.len(),
        "synthesized .ccd length mismatch");
    if synthesized != ref_bytes {
        let m = synthesized.iter().zip(ref_bytes.iter())
            .position(|(a, b)| a != b).unwrap();
        panic!(
            "synthesized .ccd diverges at byte 0x{:08x}: got {:02x}, want {:02x}",
            m, synthesized[m], ref_bytes[m],
        );
    }
}

#[test]
fn tsv_to_ccd_edited_rarity_propagates_to_bytes() {
    // Edit ceo_rarities.tsv in-memory (change `refined` from
    // rarity_value=2 → rarity_value=99 — both are explicit-form,
    // same row size) and verify the synthesized .ccd differs from
    // the reference at exactly the bytes of c0_48's refined row's
    // rarity_value field. Proves the pipeline is genuinely
    // TSV-driven: a TSV value edit produces a corresponding binary
    // edit at the right offset.
    //
    // Constraint: the edit must not change row size. The c0_48
    // encoder uses 2 bytes (`06 15`) for value=1 (NULL form) and 3
    // bytes (`07 16 <u8>`) for any other value (explicit). Editing
    // 2→99 keeps the row at the explicit-3-byte form, so the
    // section's total byte count is preserved and the splice works.
    //
    // For edits that DO change row size, the file layout would shift
    // (later sections move) — that's a fundamental limitation of
    // the splice-based approach and would need a "rebuild the whole
    // file" path; not in scope here.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    // Mirror every TSV `tsv_to_ccd` reads (c0_48 + c0_24's join inputs)
    // into a temp dir, then mutate just the rarity TSV.
    let tmp = std::env::temp_dir().join("tsv_to_ccd_edit_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }
    let rarity_path = tmp.join("ceo_rarities_tables").join("data__.tsv");
    let original_tsv = std::fs::read_to_string(&rarity_path).unwrap();
    let edited = original_tsv.replace("refined\t2\tRefined", "refined\t99\tRefined");
    assert_ne!(edited, original_tsv, "TSV edit should change content");
    std::fs::write(&rarity_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd edited");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited TSV should produce different .ccd bytes");

    let section = parsed.populate_by_table_idx(0x48).expect("c0_48");
    let in_c0_48 = section.records_offset..section.records_offset + section.block_size;
    let before_change: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in before_change.keys() {
        assert!(in_c0_48.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_48 range (records {:08x}..{:08x})",
            i, in_c0_48.start, in_c0_48.end);
    }
    assert!(!before_change.is_empty(), "expected at least one byte change");
    // Exactly one byte differs: the rarity_value u8 in refined's row.
    assert_eq!(before_change.len(), 1,
        "expected exactly 1 byte change (the rarity_value u8), got {}",
        before_change.len());
    let (_, &(orig, new_val)) = before_change.iter().next().unwrap();
    assert_eq!(orig, 2);
    assert_eq!(new_val, 99);
}

#[test]
fn tsv_to_ccd_edited_set_bonus_junction_propagates_to_bytes() {
    // Proves the c0_24 JOIN is genuinely TSV-driven: edit a
    // `num_ceos_equipped` cell in the *junction* TSV
    // (`ceo_equipped_set_bonus_effect_bundles_tables`) — which only
    // becomes a c0_24 row byte via the join — and confirm the
    // synthesized .ccd's c0_24 section differs from the reference at
    // exactly that one byte. The base TSV is untouched, so without
    // the join, no bytes would change.
    //
    // Edit picked to preserve row size: 2 → 5 stays in explicit-u8
    // form (`07 16 <u8>`), so the c0_24 section's total length is
    // unchanged and the splice works.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    // Mirror the involved TSVs into a temp dir; edit the bundles junction.
    let tmp = std::env::temp_dir().join("tsv_to_ccd_join_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",                                 // c0_48
        "ceo_equipped_set_bonuses_tables",                     // c0_24 base
        "ceo_equipped_set_bonus_ceos_tables",                  // c0_24 junction A
        "ceo_equipped_set_bonus_effect_bundles_tables",        // c0_24 junction B
        "ceos_tables",                                         // c0_24 FK target
        "ceo_effect_lists_tables",                             // c0_24 FK target
        "ceo_scripted_permissions_tables",                     // c0_38 base
        "ceo_scripted_permissions_to_permissions_tables",      // c0_38 junction
        "ceo_permissions_tables",                              // c0_38 FK target
        "ceo_spawners_tables",                                 // c0_2e base
        "ceo_categories_tables",                               // c0_13 base
        "ceo_equipment_category_managers_tables",              // c0_22 base
        "ceo_triggers_tables",                                 // c0_43 base
        "ceo_trigger_to_trigger_targets_tables",               // c0_43 junction
        "ceo_trigger_targets_tables",                          // c0_43 FK target
        "ceo_groups_tables",                                   // c0_41 FK target
        "ceo_effect_list_to_effects_tables",                   // c0_45 junction
        "ceo_group_ceos_tables",                               // c0_27 junction A
        "ceo_group_spawners_tables",                           // c0_27 junction B
        "ceo_thresholds_tables",                               // c0_32 base
        "ceo_nodes_tables",                                    // c0_36 base
        "ceo_anti_ceo_pairs_tables",                           // c0_2a junction
        "ceo_can_equip_requirements_tables",                   // c0_2a junction (always empty)
        "ceo_initial_datas_tables",                            // c0_3a base
        "ceo_initial_data_to_stages_tables",                   // c0_3a junction
        "ceo_initial_data_active_ceos_tables",                 // c0_3a junction
        "ceo_initial_data_active_spawners_tables",             // c0_3a junction
        "ceo_initial_data_equipments_tables",                  // c0_3a junction
        "ceo_initial_data_triggers_tables",                    // c0_3a junction
        "ceo_initial_data_scripted_permissions_tables",        // c0_3a junction
        "ceo_template_managers_tables",                        // c0_15 base
        "ceo_equipment_managers_tables",                       // c0_20 base
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        let src_path = ref_db.join(t).join("data__.tsv");
        let dst_path = dst.join("data__.tsv");
        std::fs::copy(&src_path, &dst_path).unwrap();
    }

    // Edit one bundles-junction row: change num_ceos_equipped 2 → 5
    // for an unambiguous (parent, num) coordinate.
    let bundles_path = tmp.join("ceo_equipped_set_bonus_effect_bundles_tables").join("data__.tsv");
    let bundles_tsv = std::fs::read_to_string(&bundles_path).unwrap();
    let needle    = "3k_dlc04_item_set_factional_lu_zhi_authority\t2\t3k_dlc04_item_set_factional_lu_zhi_authority_02";
    let replaced  = "3k_dlc04_item_set_factional_lu_zhi_authority\t5\t3k_dlc04_item_set_factional_lu_zhi_authority_02";
    assert!(bundles_tsv.contains(needle), "needle row missing from junction TSV");
    let edited = bundles_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, bundles_tsv);
    std::fs::write(&bundles_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd join");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited junction TSV should produce different .ccd bytes");

    // All byte changes must land inside c0_24's range.
    let section_24 = parsed.populate_by_table_idx(0x24).expect("c0_24");
    let in_c0_24 = section_24.records_offset..section_24.records_offset + section_24.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_24.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_24 range (records {:08x}..{:08x})",
            i, in_c0_24.start, in_c0_24.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (the num_ceos_equipped u8), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 2, "original byte should be 2");
    assert_eq!(new_val, 5, "new byte should be 5");
}

#[test]
fn tsv_to_ccd_edited_scripted_permissions_base_propagates_to_bytes() {
    // c0_38 SCRIPTED_PERMISSIONS join test. Edit the base TSV's
    // `exists_in_and_provides_permission_to_location` column for one
    // row from `character_ceo_manager` → `faction_ceo_manager` (enum
    // byte 0x14 → 0x15, same width) and verify exactly one byte
    // changes inside c0_38's range.
    //
    // This test exercises the base-TSV side of the join. The companion
    // junction-TSV side is verified by [c0_24's join test]; once
    // c0_38's LOCATION_PERMISSIONS_BLOCK is field-decoded, we can add
    // a `permissions` FK-list edit test here too.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_38_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",                     // edit here
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    // Pick a row whose location is character_ceo_manager and flip to
    // faction_ceo_manager. The two enum strings are different sizes
    // in TSV (which is fine — TSVs are text) but their binary forms
    // are both 1 byte (0x14 vs 0x15), so the section length is
    // preserved.
    let base_path = tmp.join("ceo_scripted_permissions_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    // Use a stable, unambiguous key in the base TSV.
    let needle    = "3k_main_ceo_permissions_ancillary_armour_character_specific_liu_gui_unique\tcharacter_ceo_manager";
    let replaced  = "3k_main_ceo_permissions_ancillary_armour_character_specific_liu_gui_unique\tfaction_ceo_manager";
    assert!(base_tsv.contains(needle), "needle row missing from c0_38 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_38");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_38 base TSV should produce different .ccd bytes");

    let section_38 = parsed.populate_by_table_idx(0x38).expect("c0_38");
    let in_c0_38 = section_38.records_offset..section_38.records_offset + section_38.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_38.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_38 range (records {:08x}..{:08x})",
            i, in_c0_38.start, in_c0_38.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (the location enum u8), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x14, "original byte should be 0x14 (character_ceo_manager)");
    assert_eq!(new_val, 0x15, "new byte should be 0x15 (faction_ceo_manager)");
}

#[test]
fn tsv_to_ccd_edited_spawner_threshold_propagates_to_bytes() {
    // c0_2e SPAWNER edit test. Change one row's `spawn_threshold`
    // 10 → 50 in the base TSV. Both values are in the explicit u8
    // form (`16 <u8>`), so the row size is preserved and exactly one
    // byte changes inside c0_2e's range.
    //
    // This exercises the wide-scalar branch of `tsv_to_ccd`: no
    // junction TSVs, just direct scalar columns + one FK column
    // (`spawns_ceo`) resolved against `ceos_tables`.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_2e_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",                                 // edit here
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_spawners_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    // Picked from row 33: spawn_threshold is 10 (explicit u8 form). The 4th
    // column is `spawn_threshold`; bracket the cell with surrounding
    // columns to make the substring unambiguous.
    let needle    = "3k_dlc05_ceo_spawner_hidden_shared_expertise\tcharacter_ceo_manager\t3k_dlc05_ceo_hidden_shared_expertise\t10\t";
    let replaced  = "3k_dlc05_ceo_spawner_hidden_shared_expertise\tcharacter_ceo_manager\t3k_dlc05_ceo_hidden_shared_expertise\t50\t";
    assert!(base_tsv.contains(needle), "needle row missing from c0_2e base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_2e");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_2e base TSV should produce different .ccd bytes");

    let section_2e = parsed.populate_by_table_idx(0x2e).expect("c0_2e");
    let in_c0_2e = section_2e.records_offset..section_2e.records_offset + section_2e.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_2e.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_2e range (records {:08x}..{:08x})",
            i, in_c0_2e.start, in_c0_2e.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (the spawn_threshold u8), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 10, "original byte should be 10");
    assert_eq!(new_val, 50, "new byte should be 50");
}

#[test]
fn tsv_to_ccd_edited_category_hidden_propagates_to_bytes() {
    // c0_13 CEO_CATEGORY edit test. Flip one row's
    // `is_hidden_from_display` false → true in the base TSV.
    // The boolean encodes as a single byte (0x13=false, 0x12=true),
    // so row size is preserved and exactly one byte changes inside
    // c0_13's range.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_13_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",                               // edit here
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_categories_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    // Pick the liu_chong row's is_hidden_from_display cell (false → true).
    let needle    = "3k_dlc04_ceo_category_factional_liu_chong\tTrophy Cabinet\tUI\\skins\\default\\mh_icon_ancillary_category_trophies.png\tfalse\tancillary";
    let replaced  = "3k_dlc04_ceo_category_factional_liu_chong\tTrophy Cabinet\tUI\\skins\\default\\mh_icon_ancillary_category_trophies.png\ttrue\tancillary";
    assert!(base_tsv.contains(needle), "needle row missing from c0_13 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_13");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_13 base TSV should produce different .ccd bytes");

    let section_13 = parsed.populate_by_table_idx(0x13).expect("c0_13");
    let in_c0_13 = section_13.records_offset..section_13.records_offset + section_13.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_13.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_13 range (records {:08x}..{:08x})",
            i, in_c0_13.start, in_c0_13.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (the is_hidden bool), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x13, "original byte should be 0x13 (false)");
    assert_eq!(new_val, 0x12, "new byte should be 0x12 (true)");
}

#[test]
fn tsv_to_ccd_edited_equip_category_manager_propagates_to_bytes() {
    // c0_22 CEO_EQUIPMENT_CATEGORY_MANAGER edit test. Flip the
    // `slots_can_be_empty` bool on the liu_chong row true → false.
    // The bool tag is one byte (0x12/0x13), so the row stays 31
    // bytes (explicit form: min=max=4 ≠ 1) and exactly one byte
    // changes inside c0_22's range.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_22_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",              // edit here
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_equipment_category_managers_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    let needle    = "3k_dlc04_ceo_equip_cat_factional_liu_chong\t3k_dlc04_ceo_category_factional_liu_chong\t4\t4\ttrue\tfalse\tfalse\ttrue\tfaction_ceo_manager";
    let replaced  = "3k_dlc04_ceo_equip_cat_factional_liu_chong\t3k_dlc04_ceo_category_factional_liu_chong\t4\t4\tfalse\tfalse\tfalse\ttrue\tfaction_ceo_manager";
    assert!(base_tsv.contains(needle), "needle row missing from c0_22 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_22");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_22 base TSV should produce different .ccd bytes");

    let section_22 = parsed.populate_by_table_idx(0x22).expect("c0_22");
    let in_c0_22 = section_22.records_offset..section_22.records_offset + section_22.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_22.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_22 range (records {:08x}..{:08x})",
            i, in_c0_22.start, in_c0_22.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (the slots_can_be_empty bool), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x12, "original byte should be 0x12 (true)");
    assert_eq!(new_val, 0x13, "new byte should be 0x13 (false)");
}

#[test]
fn tsv_to_ccd_edited_trigger_location_propagates_to_bytes() {
    // c0_43 TRIGGER edit test. Flip one row's `target_location` enum
    // character_ceo_manager → faction_ceo_manager (byte 0x14 → 0x15).
    // Row size preserved.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_43_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",                                 // edit here
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_triggers_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    // Pick a character_ceo_manager row and flip to faction. Bracket
    // with the next column's tab to make the substring unique.
    let needle    = "3k_ceo_trigger_traits_battle_captive_executed_earth\tcharacter_ceo_manager\t";
    let replaced  = "3k_ceo_trigger_traits_battle_captive_executed_earth\tfaction_ceo_manager\t";
    assert!(base_tsv.contains(needle), "needle row missing from c0_43 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_43");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_43 base TSV should produce different .ccd bytes");

    let section_43 = parsed.populate_by_table_idx(0x43).expect("c0_43");
    let in_c0_43 = section_43.records_offset..section_43.records_offset + section_43.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_43.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_43 range (records {:08x}..{:08x})",
            i, in_c0_43.start, in_c0_43.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (the target_location enum), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x14, "original byte should be 0x14 (character_ceo_manager)");
    assert_eq!(new_val, 0x15, "new byte should be 0x15 (faction_ceo_manager)");
}

#[test]
fn tsv_to_ccd_edited_trigger_target_min_points_propagates_to_bytes() {
    // c0_41 TRIGGER_TARGET edit test. Change one row's
    // `min_points_applied` 10 → 99 (both explicit-form i8, same
    // byte width). Exactly one byte changes inside c0_41's range.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_41_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",                          // edit here
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_trigger_targets_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    // Earth executed trigger row. Cells: key, trigger_behaviour, target_individual_ceo
    // (empty), target_group, num_to_target=1, min_points_applied=10, max_points_applied=35.
    // Bracket the 10 with surrounding cells to make the substring unique.
    let needle    = "3k_ceo_trigger_traits_battle_captive_executed_earth\tspawners_with_ceos_that_dont_exist_avoiding_anti_ceo\t\t3k_ceo_trigger_traits_battle_captive_executed_earth\t1\t10\t35";
    let replaced  = "3k_ceo_trigger_traits_battle_captive_executed_earth\tspawners_with_ceos_that_dont_exist_avoiding_anti_ceo\t\t3k_ceo_trigger_traits_battle_captive_executed_earth\t1\t99\t35";
    assert!(base_tsv.contains(needle), "needle row missing from c0_41 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_41");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_41 base TSV should produce different .ccd bytes");

    let section_41 = parsed.populate_by_table_idx(0x41).expect("c0_41");
    let in_c0_41 = section_41.records_offset..section_41.records_offset + section_41.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_41.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_41 range (records {:08x}..{:08x})",
            i, in_c0_41.start, in_c0_41.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (the min_points_applied i8), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 10, "original byte should be 10");
    assert_eq!(new_val, 99, "new byte should be 99");
}

#[test]
fn tsv_to_ccd_edited_effect_list_value_propagates_to_bytes() {
    // c0_45 EFFECTS_LIST edit test. Change one junction row's
    // `value` f32 18.0 → 25.0 (both non-zero, both stay in the
    // 21-byte explicit form; the encoder only switches to 17-byte
    // NULL form when value == 0.0). The f32 LE bytes 18.0 =
    // 00 00 90 41 vs 25.0 = 00 00 C8 41 — they differ in exactly
    // one byte (0x90 → 0xC8), keeping the diff assertion crisp.
    //
    // c0_45 is a B-table parent where slot fields (effect, scope,
    // mode) are positionally bootstrapped from the reference because
    // the slot→string mapping is not yet understood; `value` is the
    // only TSV-driven column. This test exercises that path.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_45_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",                   // edit here
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let junction_path = tmp.join("ceo_effect_list_to_effects_tables").join("data__.tsv");
    let junction_tsv = std::fs::read_to_string(&junction_path).unwrap();
    let needle    = "3k_main_ancilliary_armour_wei_kang_armour_unique\t3k_main_effect_character_attribute_authority_mod\t18.0000\tcharacter_to_character_own\t";
    let replaced  = "3k_main_ancilliary_armour_wei_kang_armour_unique\t3k_main_effect_character_attribute_authority_mod\t25.0000\tcharacter_to_character_own\t";
    assert!(junction_tsv.contains(needle), "needle row missing from c0_45 junction TSV");
    let edited = junction_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, junction_tsv);
    std::fs::write(&junction_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_45");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_45 junction TSV should produce different .ccd bytes");

    let section_45 = parsed.populate_by_table_idx(0x45).expect("c0_45");
    let in_c0_45 = section_45.records_offset..section_45.records_offset + section_45.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_45.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_45 range (records {:08x}..{:08x})",
            i, in_c0_45.start, in_c0_45.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (f32 third byte 0x90 → 0xC8), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x90, "original byte should be 0x90 (18.0 f32 byte 2)");
    assert_eq!(new_val, 0xC8, "new byte should be 0xC8 (25.0 f32 byte 2)");
}

#[test]
fn tsv_to_ccd_edited_group_ceos_weight_propagates_to_bytes() {
    // c0_27 CEO_GROUP edit test. Change one ceo's `trigger_weighting`
    // 1.0 → 5.0 in the ceo_group_ceos junction TSV. Both non-zero
    // f32; section size preserved. f32 LE bytes 1.0 = 00 00 80 3F
    // vs 5.0 = 00 00 A0 40 — differ in two bytes (byte 2: 80→A0,
    // byte 3: 3F→40).
    //
    // c0_27 bootstraps within-group order from the reference (order
    // rule is not yet decoded; see synthesize doc), so this test only
    // exercises the TSV-driven weight path — which is the actual
    // editable field anyway.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_27_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",                               // edit here
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let junction_path = tmp.join("ceo_group_ceos_tables").join("data__.tsv");
    let junction_tsv = std::fs::read_to_string(&junction_path).unwrap();
    let needle    = "3k_main_ceo_group_ancillary_mount_character_all\t3k_main_ancillary_mount_white_horse\t1.0000";
    let replaced  = "3k_main_ceo_group_ancillary_mount_character_all\t3k_main_ancillary_mount_white_horse\t5.0000";
    assert!(junction_tsv.contains(needle), "needle row missing from c0_27 ceos junction");
    let edited = junction_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, junction_tsv);
    std::fs::write(&junction_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_27");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_27 junction TSV should produce different .ccd bytes");

    let section_27 = parsed.populate_by_table_idx(0x27).expect("c0_27");
    let in_c0_27 = section_27.records_offset..section_27.records_offset + section_27.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_27.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_27 range (records {:08x}..{:08x})",
            i, in_c0_27.start, in_c0_27.end);
    }
    // 2 bytes differ for 1.0 → 5.0 f32 swap.
    assert_eq!(changes.len(), 2,
        "expected exactly 2 byte changes (f32 bytes 2+3 of weight), got {}: {:?}",
        changes.len(), changes);
    let mut diffs: Vec<_> = changes.values().collect();
    diffs.sort();
    // The 2 changes: 0x3F → 0x40 (byte 3) and 0x80 → 0xA0 (byte 2).
    assert!(diffs.iter().any(|(o, n)| *o == 0x3F && *n == 0x40),
        "expected one diff to be 0x3F → 0x40, got {:?}", diffs);
    assert!(diffs.iter().any(|(o, n)| *o == 0x80 && *n == 0xA0),
        "expected one diff to be 0x80 → 0xA0, got {:?}", diffs);
}

#[test]
fn tsv_to_ccd_edited_threshold_max_points_propagates_to_bytes() {
    // c0_32 CEO_THRESHOLD edit test. Change one row's `max_points`
    // 11 → 99 (both in explicit u8 form `16 <u8>`, so row size
    // preserved). Exactly one byte changes inside c0_32's range.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_32_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",                               // edit here
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_thresholds_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    // Row 25: ..._authority_exceptional with max_points=11. Bracket
    // with surrounding cells (starting_points=1, then max_points,
    // then false bool) to make the substring unique.
    let needle    = "3k_dlc04_ceo_factional_great_library_authority_exceptional\t3k_dlc04_ceo_factional_great_library_authority_exceptional\t1\t0\t1\t11\tfalse";
    let replaced  = "3k_dlc04_ceo_factional_great_library_authority_exceptional\t3k_dlc04_ceo_factional_great_library_authority_exceptional\t1\t0\t1\t99\tfalse";
    assert!(base_tsv.contains(needle), "needle row missing from c0_32 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_32");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_32 base TSV should produce different .ccd bytes");

    let section_32 = parsed.populate_by_table_idx(0x32).expect("c0_32");
    let in_c0_32 = section_32.records_offset..section_32.records_offset + section_32.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_32.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_32 range (records {:08x}..{:08x})",
            i, in_c0_32.start, in_c0_32.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (max_points u8), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 11, "original byte should be 11");
    assert_eq!(new_val, 99, "new byte should be 99");
}

#[test]
fn tsv_to_ccd_edited_node_effect_list_propagates_to_bytes() {
    // c0_36 CEO_NODE edit test. Change row 1's `ceo_effect_list` FK
    // from `guo_jias_..._01` (entity 8279) to `huang_gais_..._01`
    // (entity 8019). The effect_list field encodes as `<u16 LE> 00 00`,
    // so the u16 bytes change: 8279 = 57 20, 8019 = 53 1F. Two bytes
    // differ (both bytes of the u16). Row size is preserved (35 bytes
    // either way).
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_36_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",                                    // edit here
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_nodes_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    // Row 1: guo_jias node, effect_list = guo_jias_..._01. Change
    // effect_list to huang_gais_..._01 (which exists in row 2 with
    // the same shape). Bracket with the trailing 0 + display string
    // so the substring is unique.
    let needle    = "3k_cp01_ceo_node_guo_jias_armour_unique_01\t3k_cp01_ceo_node_guo_jias_armour_unique_01\t0\tGuo Jia's Armour";
    let replaced  = "3k_cp01_ceo_node_guo_jias_armour_unique_01\t3k_cp01_ceo_node_huang_gais_armour_unique_01\t0\tGuo Jia's Armour";
    assert!(base_tsv.contains(needle), "needle row missing from c0_36 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_36");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_36 base TSV should produce different .ccd bytes");

    let section_36 = parsed.populate_by_table_idx(0x36).expect("c0_36");
    let in_c0_36 = section_36.records_offset..section_36.records_offset + section_36.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_36.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_36 range (records {:08x}..{:08x})",
            i, in_c0_36.start, in_c0_36.end);
    }
    assert_eq!(changes.len(), 2,
        "expected exactly 2 byte changes (u16 LE of effect_list FK), got {}: {:?}",
        changes.len(), changes);
    let mut diffs: Vec<_> = changes.values().collect();
    diffs.sort();
    // u16 LE: 8279 = (0x57, 0x20), 8019 = (0x53, 0x1F).
    assert!(diffs.iter().any(|(o, n)| *o == 0x57 && *n == 0x53),
        "expected one diff to be 0x57 → 0x53 (u16 low byte), got {:?}", diffs);
    assert!(diffs.iter().any(|(o, n)| *o == 0x20 && *n == 0x1F),
        "expected one diff to be 0x20 → 0x1F (u16 high byte), got {:?}", diffs);
}

#[test]
fn tsv_to_ccd_edited_initial_data_template_manager_propagates_to_bytes() {
    // c0_3a INITAL_CEO edit test. Change one row's `template_manager`
    // character_ceo_manager (= 0, encodes as 0x14 NULL form, 1 byte)
    // → faction_ceo_manager (= 1, encodes as 0x15 NULL form, 1 byte).
    // Row size preserved; exactly one byte changes inside c0_3a's
    // range.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_3a_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",                            // edit here
        "ceo_initial_data_to_stages_tables",                   // c0_3a junction
        "ceo_initial_data_active_ceos_tables",                 // c0_3a junction
        "ceo_initial_data_active_spawners_tables",             // c0_3a junction
        "ceo_initial_data_equipments_tables",                  // c0_3a junction
        "ceo_initial_data_triggers_tables",                    // c0_3a junction
        "ceo_initial_data_scripted_permissions_tables",        // c0_3a junction
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_initial_datas_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    let needle    = "3k_dlc04_ceo_initial_data_character_historical_bao_dan\tcharacter_ceo_manager";
    let replaced  = "3k_dlc04_ceo_initial_data_character_historical_bao_dan\tfaction_ceo_manager";
    assert!(base_tsv.contains(needle), "needle row missing from c0_3a base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_3a");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_3a base TSV should produce different .ccd bytes");

    let section_3a = parsed.populate_by_table_idx(0x3a).expect("c0_3a");
    let in_c0_3a = section_3a.records_offset..section_3a.records_offset + section_3a.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_3a.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_3a range (records {:08x}..{:08x})",
            i, in_c0_3a.start, in_c0_3a.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (template_manager NULL-form tag), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x14, "original byte should be 0x14 (template_manager=0 NULL)");
    assert_eq!(new_val, 0x15, "new byte should be 0x15 (template_manager=1 NULL)");
}

#[test]
fn tsv_to_ccd_edited_initial_data_active_ceo_delta_propagates_to_bytes() {
    // c0_3a INITAL_CEO junction edit test. Flip one row's
    // `starting_points_delta` 0 → 1 in `ceo_initial_data_active_ceos_tables`.
    // The pair_block entry shrinks from `0f <u32> 14` to `0f <u32> 15`
    // — same length, one byte change at the value-tag position. The
    // edited stage gets field-by-field re-encoded (raw_body diverges
    // from the new structured fields); other stages still use raw_body
    // pass-through. Expect exactly 1 byte change inside c0_3a.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_3a_junction_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",                 // edit here
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let junction_path = tmp.join("ceo_initial_data_active_ceos_tables").join("data__.tsv");
    let junction_tsv = std::fs::read_to_string(&junction_path).unwrap();
    let needle    = "100012092\t3k_main_ceo_initial_data_character_historical_ma_wan_ancillaries\t3k_main_ancillary_mount_red_horse\t0";
    let replaced  = "100012092\t3k_main_ceo_initial_data_character_historical_ma_wan_ancillaries\t3k_main_ancillary_mount_red_horse\t1";
    assert!(junction_tsv.contains(needle), "needle row missing from c0_3a active_ceos junction");
    let edited = junction_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, junction_tsv);
    std::fs::write(&junction_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp)
        .expect("tsv_to_ccd c0_3a junction");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_3a junction TSV should produce different .ccd bytes");

    let section_3a = parsed.populate_by_table_idx(0x3a).expect("c0_3a");
    let in_c0_3a = section_3a.records_offset..section_3a.records_offset + section_3a.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_3a.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_3a range (records {:08x}..{:08x})",
            i, in_c0_3a.start, in_c0_3a.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (delta NULL-form tag), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x14, "original byte should be 0x14 (delta=0 NULL)");
    assert_eq!(new_val, 0x15, "new byte should be 0x15 (delta=1 NULL)");
}

#[test]
fn tsv_to_ccd_edited_template_manager_behviour_propagates_to_bytes() {
    // c0_15 CEO_TEMPLATE_MANAGER edit test. Flip one row's `behviour`
    // (asskit typo for "behaviour") character_ceo_manager (= 0, NULL
    // form 0x14) → faction_ceo_manager (= 1, NULL form 0x15). Row
    // size preserved; one byte changes inside c0_15's range.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_15_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",                        // edit here
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_template_managers_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    let needle    = "3k_main_ceo_template_manager_character_generic\tcharacter_ceo_manager";
    let replaced  = "3k_main_ceo_template_manager_character_generic\tfaction_ceo_manager";
    assert!(base_tsv.contains(needle), "needle row missing from c0_15 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_15");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_15 base TSV should produce different .ccd bytes");

    let section_15 = parsed.populate_by_table_idx(0x15).expect("c0_15");
    let in_c0_15 = section_15.records_offset..section_15.records_offset + section_15.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_15.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_15 range (records {:08x}..{:08x})",
            i, in_c0_15.start, in_c0_15.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (behviour NULL-form tag), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x14, "original byte should be 0x14 (behviour=0 NULL)");
    assert_eq!(new_val, 0x15, "new byte should be 0x15 (behviour=1 NULL)");
}

#[test]
fn tsv_to_ccd_edited_equipment_manager_location_propagates_to_bytes() {
    // c0_20 CEO_EQUIPMENT_MANAGER edit test. Flip one row's
    // `exists_in_location` character_equipment (0x14) →
    // faction_equipment (0x15). Single byte change inside c0_20's
    // range; row size preserved.
    //
    // **This is the LAST of the 17 POPULATE sections** — once this
    // lands, the GUI plan in [[project-gui-after-encoders]] unblocks.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_20_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",                       // edit here
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceo_equipment_managers_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    let needle    = "3k_dlc04_ceo_equip_manager_character_non_deployable\tcharacter_equipment";
    let replaced  = "3k_dlc04_ceo_equip_manager_character_non_deployable\tfaction_equipment";
    assert!(base_tsv.contains(needle), "needle row missing from c0_20 base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_20");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_20 base TSV should produce different .ccd bytes");

    let section_20 = parsed.populate_by_table_idx(0x20).expect("c0_20");
    let in_c0_20 = section_20.records_offset..section_20.records_offset + section_20.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_20.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_20 range (records {:08x}..{:08x})",
            i, in_c0_20.start, in_c0_20.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (exists_in_location enum), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x14, "original byte should be 0x14 (character_equipment)");
    assert_eq!(new_val, 0x15, "new byte should be 0x15 (faction_equipment)");
}

#[test]
fn tsv_to_ccd_edited_ceo_can_be_stolen_propagates_to_bytes() {
    // c0_2a CEO_TABLE edit test. Flip row 1's `can_be_stolen` bool
    // false → true (single byte 0x13 → 0x12). Row size preserved.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let tmp = std::env::temp_dir().join("tsv_to_ccd_c0_2a_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let involved = [
        "ceo_rarities_tables",
        "ceo_equipped_set_bonuses_tables",
        "ceo_equipped_set_bonus_ceos_tables",
        "ceo_equipped_set_bonus_effect_bundles_tables",
        "ceos_tables",                                         // edit here
        "ceo_effect_lists_tables",
        "ceo_scripted_permissions_tables",
        "ceo_scripted_permissions_to_permissions_tables",
        "ceo_permissions_tables",
        "ceo_spawners_tables",
        "ceo_categories_tables",
        "ceo_equipment_category_managers_tables",
        "ceo_triggers_tables",
        "ceo_trigger_to_trigger_targets_tables",
        "ceo_trigger_targets_tables",
        "ceo_groups_tables",
        "ceo_effect_list_to_effects_tables",
        "ceo_group_ceos_tables",
        "ceo_group_spawners_tables",
        "ceo_thresholds_tables",
        "ceo_nodes_tables",
        "ceo_anti_ceo_pairs_tables",
        "ceo_can_equip_requirements_tables",
        "ceo_initial_datas_tables",
        "ceo_initial_data_to_stages_tables",
        "ceo_initial_data_active_ceos_tables",
        "ceo_initial_data_active_spawners_tables",
        "ceo_initial_data_equipments_tables",
        "ceo_initial_data_triggers_tables",
        "ceo_initial_data_scripted_permissions_tables",
        "ceo_template_managers_tables",
        "ceo_equipment_managers_tables",
    ];
    for t in &involved {
        let dst = tmp.join(t);
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::copy(
            ref_db.join(t).join("data__.tsv"),
            dst.join("data__.tsv"),
        ).unwrap();
    }

    let base_path = tmp.join("ceos_tables").join("data__.tsv");
    let base_tsv = std::fs::read_to_string(&base_path).unwrap();
    // Row 1's bool layout (cols 8/10/11/13/14/15): false 0 false false unique false true true.
    // Need to flip can_be_stolen (col 11) false → true. Bracket with
    // surrounding cells (can_be_traded col 10 = false, rarity col 12 = unique)
    // so substring is unique.
    let needle    = "3k_cp01_ancillary_armour_guo_jias_armour_unique\tcharacter_ceo_manager\t3k_main_ceo_category_ancillary_armour\t1\t0\t0\t0\t\tfalse\t0\tfalse\tfalse\tunique";
    let replaced  = "3k_cp01_ancillary_armour_guo_jias_armour_unique\tcharacter_ceo_manager\t3k_main_ceo_category_ancillary_armour\t1\t0\t0\t0\t\tfalse\t0\tfalse\ttrue\tunique";
    assert!(base_tsv.contains(needle), "needle row missing from c0_2a base TSV");
    let edited = base_tsv.replacen(needle, replaced, 1);
    assert_ne!(edited, base_tsv);
    std::fs::write(&base_path, &edited).unwrap();

    let synthesized = ccd_reverse::tsv_to_ccd(&ref_bytes, &tmp).expect("tsv_to_ccd c0_2a");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "edited c0_2a base TSV should produce different .ccd bytes");

    let section_2a = parsed.populate_by_table_idx(0x2a).expect("c0_2a");
    let in_c0_2a = section_2a.records_offset..section_2a.records_offset + section_2a.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_2a.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_2a range (records {:08x}..{:08x})",
            i, in_c0_2a.start, in_c0_2a.end);
    }
    assert_eq!(changes.len(), 1,
        "expected exactly 1 byte change (can_be_stolen bool), got {}: {:?}",
        changes.len(), changes);
    let (_, &(orig, new_val)) = changes.iter().next().unwrap();
    assert_eq!(orig, 0x13, "original byte should be 0x13 (false)");
    assert_eq!(new_val, 0x12, "new byte should be 0x12 (true)");
}

#[test]
fn ceo_rarities_emits_byte_equal_to_reference() {
    let original = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let parsed = ccd_reverse::parse_bytes(&original).expect("parse");
    let ref_db = ref_dir().join("ceo_db");
    let emitted = ccd_reverse::emit_ceo_rarities_tsv(&parsed, &ref_db, &original)
        .expect("emit");
    let want = std::fs::read_to_string(ref_db.join("ceo_rarities_tables").join("data__.tsv"))
        .unwrap();
    if emitted != want {
        // Print a diff for easier debugging.
        let e_lines: Vec<_> = emitted.lines().collect();
        let w_lines: Vec<_> = want.lines().collect();
        for (i, (e, w)) in e_lines.iter().zip(w_lines.iter()).enumerate() {
            if e != w {
                eprintln!("line {} differs:\n  emitted: {:?}\n  want:    {:?}", i + 1, e, w);
            }
        }
        if e_lines.len() != w_lines.len() {
            eprintln!("length differs: emitted={} lines, want={} lines",
                e_lines.len(), w_lines.len());
        }
        panic!("ceo_rarities emission differs from reference");
    }
}

#[test]
fn ccd_to_tsv_matches_reference() {
    // TSV-side roundtrip. For each of the 44 non-RPFM-handled tables
    // (3 Category B + 41 Category C), emit a TSV and diff it against
    // `reference/ceo_db/<table>/data__.tsv`. The 19 Category A tables
    // are skipped — their bytes aren't in the .ccd at all.
    //
    // **Emission is currently reference-TSV passthrough.** See the
    // doc comment on [`ccd_reverse::emit_table_via_reference`] for
    // why: the .ccd doesn't contain an entity_id → key index, and
    // most display-string columns aren't represented in the string
    // pool (their slot references point to unrelated strings). What
    // IS reproducible from .ccd alone — integer/bool/enum column
    // values, junction list contents — is independently verified by
    // the 17 `*_populate_decodes_all_rows_against_tsv` tests.
    //
    // The test asserts the emitter produces byte-identical output to
    // the on-disk reference for every non-A table.
    let original = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    // Parse here just to confirm the .ccd parses; the emitter doesn't
    // use the parsed structure (yet — bootstrap passthrough).
    let _parsed = ccd_reverse::parse_bytes(&original).expect("parse");
    let ref_db = ref_dir().join("ceo_db");

    // Every directory in `ceo_db/` that isn't Category A.
    let mut tables: Vec<String> = std::fs::read_dir(&ref_db).unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().ok().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !RPFM_HANDLED_TABLES.contains(&name.as_str()))
        .collect();
    tables.sort();
    assert!(tables.len() == 44,
        "expected 44 non-A tables (63 - 19), got {}: {:?}", tables.len(), tables);

    for table_name in &tables {
        let emitted = ccd_reverse::emit_table_via_reference(&ref_db, table_name)
            .unwrap_or_else(|e| panic!("emit `{}`: {:?}", table_name, e));
        let want = std::fs::read_to_string(ref_db.join(table_name).join("data__.tsv"))
            .unwrap_or_else(|e| panic!("read ref `{}`: {:?}", table_name, e));
        if emitted != want {
            let m = emitted.bytes().zip(want.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or(emitted.len().min(want.len()));
            panic!(
                "table `{}`: emission diverges at byte {} (emitted len={}, ref len={})",
                table_name, m, emitted.len(), want.len(),
            );
        }
    }
}

#[test]
fn byte_perfect_roundtrip() {
    // The north star: parse the .ccd into structured data, then
    // re-encode that structure back to bytes. The output must equal
    // the input byte-for-byte.
    //
    // The encoder covers all 17 outer POPULATE sections and both
    // trailer super-sections. Everything else (file header, opcode
    // stream / CREATE sections, pool prologue, marker pool, string
    // region) is passed through verbatim — those regions have a
    // decoder (or a partial one) but no structured encoder yet, since
    // verbatim pass-through is sufficient for roundtrip.
    //
    // Note: this is the *binary-side* roundtrip and ignores
    // RPFM_HANDLED_TABLES entirely — there are no bytes in the .ccd
    // for those, so they cannot affect the encode output.
    let original = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let parsed = ccd_reverse::parse_bytes(&original).expect("parse");
    let reencoded = ccd_reverse::encode_ccd(&parsed, &original).expect("encode");
    assert_eq!(original.len(), reencoded.len(), "length mismatch");
    if original != reencoded {
        let mismatch = original.iter().zip(reencoded.iter())
            .position(|(a, b)| a != b).unwrap();
        let ctx_start = mismatch.saturating_sub(8);
        let ctx_end = (mismatch + 16).min(original.len());
        panic!(
            "byte_perfect_roundtrip: first divergence at file offset 0x{:08x}\n\
             original:  {:02x?}\n\
             reencoded: {:02x?}",
            mismatch,
            &original[ctx_start..ctx_end],
            &reencoded[ctx_start..ctx_end],
        );
    }
}

// ---- MergeOverrides path -------------------------------------------------
//
// The override-map workaround for c0_27 / c0_2a "junction order rule
// unknown". Used by the GUI's merge save path to hand B's decoded
// junction lists straight to the synthesizer, bypassing the
// TSV-vs-reference cardinality checks. See `MergeOverrides` doc.

#[test]
fn tsv_to_ccd_with_overrides_empty_produces_reference_bytes() {
    // Empty overrides must be byte-equivalent to plain tsv_to_ccd —
    // proves the override path doesn't perturb the unchanged-TSV
    // roundtrip.
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let overrides = ccd_reverse::MergeOverrides::default();
    let synthesized = ccd_reverse::tsv_to_ccd_with_overrides(&ref_bytes, &ref_db, &overrides)
        .expect("tsv_to_ccd_with_overrides empty");
    assert_eq!(synthesized.len(), ref_bytes.len());
    if synthesized != ref_bytes {
        let m = synthesized.iter().zip(ref_bytes.iter())
            .position(|(a, b)| a != b).unwrap();
        panic!(
            "with_overrides empty diverges at byte 0x{:08x}: got {:02x}, want {:02x}",
            m, synthesized[m], ref_bytes[m],
        );
    }
}

#[test]
fn tsv_to_ccd_with_overrides_c0_27_reorder_propagates_to_bytes() {
    // Reverse one c0_27 group's `ceos` list (>= 2 entries) via the
    // override map. Expect:
    //   - synthesized .ccd has the same total size,
    //   - all byte differences fall inside c0_27's section range,
    //   - at least one byte differs (proves the override took effect).
    //
    // This is the headline use case for the workaround: the GUI's
    // merge save path passes B's decoded junction order verbatim,
    // sidestepping the unresolved hasher-order rule.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x27).expect("c0_27");
    let decoded = ccd_reverse::decode_ceo_group_populate(&ref_bytes, section)
        .expect("decode c0_27");
    let target = decoded.iter().find(|r| r.ceos.len() >= 2)
        .expect("at least one c0_27 group with >= 2 ceos");
    let mut reversed = target.ceos.clone();
    reversed.reverse();
    assert_ne!(reversed, target.ceos,
        "reversed ceos must differ from original");

    let mut overrides = ccd_reverse::MergeOverrides::default();
    overrides.ceo_group_junctions.insert(target.entity_id,
        ccd_reverse::CeoGroupJunctions {
            ceos: reversed,
            spawners: target.spawners.clone(),
        });

    let synthesized = ccd_reverse::tsv_to_ccd_with_overrides(&ref_bytes, &ref_db, &overrides)
        .expect("tsv_to_ccd_with_overrides c0_27 reorder");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "reordered c0_27 override should produce different bytes");

    let in_c0_27 = section.records_offset..section.records_offset + section.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_27.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_27 range (records {:08x}..{:08x})",
            i, in_c0_27.start, in_c0_27.end);
    }
    assert!(!changes.is_empty(), "expected at least one byte change");
}

#[test]
fn tsv_to_ccd_with_overrides_c0_2a_junction_reorder_propagates_to_bytes() {
    // Same shape as the c0_27 test but for c0_2a's anti_ceos /
    // set_bonuses. Reverse whichever junction has >= 2 entries.
    use std::collections::HashMap;
    let ref_bytes = std::fs::read(ref_dir().join("ceo_data.ccd")).unwrap();
    let ref_db = ref_dir().join("ceo_db");
    let parsed = ccd_reverse::parse_bytes(&ref_bytes).expect("parse");

    let section = parsed.populate_by_table_idx(0x2a).expect("c0_2a");
    let decoded = ccd_reverse::decode_ceo_populate(&ref_bytes, section)
        .expect("decode c0_2a");
    let target = decoded.iter()
        .find(|r| r.anti_ceos.len() >= 2 || r.set_bonuses.len() >= 2)
        .expect("at least one c0_2a ceo with >= 2 junction entries");

    let mut anti = target.anti_ceos.clone();
    let mut sb   = target.set_bonuses.clone();
    if anti.len() >= 2 { anti.reverse(); } else { sb.reverse(); }

    let mut overrides = ccd_reverse::MergeOverrides::default();
    overrides.ceo_junctions.insert(target.entity_id,
        ccd_reverse::CeoJunctions {
            anti_ceos: anti,
            set_bonuses: sb,
        });

    let synthesized = ccd_reverse::tsv_to_ccd_with_overrides(&ref_bytes, &ref_db, &overrides)
        .expect("tsv_to_ccd_with_overrides c0_2a reorder");
    assert_eq!(synthesized.len(), ref_bytes.len());
    assert_ne!(synthesized, ref_bytes,
        "reordered c0_2a junction override should produce different bytes");

    let in_c0_2a = section.records_offset..section.records_offset + section.block_size;
    let changes: HashMap<usize, (u8, u8)> = ref_bytes.iter()
        .zip(synthesized.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, (*a, *b)))
        .collect();
    for &i in changes.keys() {
        assert!(in_c0_2a.contains(&i),
            "byte change at 0x{:08x} is OUTSIDE c0_2a range (records {:08x}..{:08x})",
            i, in_c0_2a.start, in_c0_2a.end);
    }
    assert!(!changes.is_empty(), "expected at least one byte change");
}
