# Table classification

> Project-level facts about which TSV directories the .ccd actually encodes.
> Binary-format facts belong in `format.md` instead.

Each of the 63 directories under `reference/ceo_db/` is tagged as **A**,
**B**, **C** (top-level), or **C-sub** (sub-block of a parent C section):

- **A** — Not in `ceo_data.ccd`. The assembly kit dumps these TSVs but the
  .ccd compiler ignores them. Pass-through input; excluded from roundtrip.
- **B** — Key-only / anchor. TSV has a single column. Keys appear in the
  .ccd's string region and are recovered by parsing the B section directly
  — *not* by harvesting from referencing payload rows (orphan keys exist).
- **C** (top-level) — Payload table with its own `*_TABLE_CREATE` marker in
  the section-marker pool at `0x002d8968`.
- **C-sub** — Payload table embedded as a sub-block of a parent C/B
  section. No marker of its own; resolved by the parser walking the
  parent's payload.

## The 17 `*_TABLE_CREATE` markers map cleanly to TSV directories

Each marker names one parent (B or C top-level). Most parents have one or
more children (C-sub) attached in the same section. The 17 markers,
extracted from `0x002d8987` through `0x002d8b6c`:

| # | Marker | Parent (B or C top) | Sub-blocks (C-sub) |
|---|---|---|---|
| 1 | `CEO_CATEGORY_TABLE_CREATE` | `ceo_categories_tables` | — |
| 2 | `CEO_TEMPLATE_MANAGER_TABLE_CREATE` | `ceo_template_managers_tables` | `ceo_template_manager_types_tables`, `ceo_template_manager_campaign_lookups_tables`, `ceo_template_manager_ceo_limits_tables`, `ceo_template_manager_ceo_spawn_limits_tables`, `ceo_template_manager_supported_categories_tables`, `ceo_template_manager_all_possible_ceos_tables` |
| 3 | `PERMISSIONS_TABLE_CREATE` | `ceo_permissions_tables` (B) | `ceo_permissions_groups_tables` |
| 4 | `CEO_EQUIPMENT_MANAGER_TABLE_CREATE` | `ceo_equipment_managers_tables` | `ceo_equipment_manager_types_tables`, `ceo_equipment_manager_campaign_lookups_tables`, `ceo_equipment_manager_to_category_managers_tables`, `ceo_equipment_manager_all_possible_ceos_tables` |
| 5 | `CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_CREATE` | `ceo_equipment_category_managers_tables` | — |
| 6 | `EQUIPPED_SET_BONUS_TABLE_CREATE` | `ceo_equipped_set_bonuses_tables` | `ceo_equipped_set_bonus_effect_bundles_tables`, `ceo_equipped_set_bonus_ceos_tables` |
| 7 | `CEO_GROUP_TABLE_CREATE` | `ceo_groups_tables` (B) | `ceo_group_ceos_tables`, `ceo_group_spawners_tables` |
| 8 | `CEO_TABLE_CREATE` | `ceos_tables` | `ceo_anti_ceo_pairs_tables`, `ceo_can_equip_requirements_tables` |
| 9 | `SPAWNER_TABLE_CREATE` | `ceo_spawners_tables` | `ceo_spawner_can_spawn_requirements_tables` |
| 10 | `CEO_THRESHOLD_TABLE_CREATE` | `ceo_thresholds_tables` | `ceo_threshold_nodes_tables` |
| 11 | `CEO_NODE_TABLE_CREATE` | `ceo_nodes_tables` | — |
| 12 | `SCRIPTED_PERMISSIONS_TABLE_CREATE` | `ceo_scripted_permissions_tables` | `ceo_scripted_permissions_to_permissions_tables` |
| 13 | `INITAL_CEO_TABLE_CREATE` *(sic)* | `ceo_initial_datas_tables` | `ceo_initial_data_active_ceos_tables`, `ceo_initial_data_active_spawners_tables`, `ceo_initial_data_equipments_tables`, `ceo_initial_data_triggers_tables` |
| 14 | `TRIGGER_TARGET_TABLE_CREATE` | `ceo_trigger_targets_tables` | `ceo_trigger_target_requirements_tables` |
| 15 | `TRIGGER_TABLE_CREATE` | `ceo_triggers_tables` | `ceo_trigger_to_trigger_targets_tables` |
| 16 | `EFFECTS_LIST_TABLE_CREATE` | `ceo_effect_lists_tables` (B) | `ceo_effect_list_to_effects_tables` |
| 17 | `RARITY_TABLE_CREATE` | `ceo_rarities_tables` | — |

Marker → parent assignment is by name match; sub-block assignment is by
naming convention (`<parent>_<child>` or `<child>_<parent>_junctions`).
The 14th-listed marker is misspelled `INITAL` (not `INITIAL`) in the
binary; preserve that spelling when matching.

**Rule that drops out of the marker pool:** a TSV directory is in the .ccd
iff its name (or its parent's name) matches a marker. Directories without
any marker association are Category A.

## Methodology

Three independent signals were combined:

1. **String probing.** `find_string` for a table-distinctive key. Zero
   hits ⇒ table likely absent. For short generic strings, length-prefixed
   form (`<u16 LE length> <bytes>`).
2. **Marker pool membership.** Each marker names a parent or block; any
   TSV that maps to a marker (directly or via naming convention) is in
   the .ccd.
3. **Integer payload probing.** Payload integers in C tables (e.g.
   `point_threshold_to_activate=15001` in `ceo_thresholds_tables`) were
   found in the .ccd as raw u32 LE bytes (`99 3a 00 00`), confirming
   integer payloads are stored inline.

**Key negative result** — `auto_id` values are export-only synthetic IDs,
not stored in the .ccd. Even a known-C table's auto_id returns 0 hits
when searched as u32 LE bytes. Auto_id absence is therefore *not*
evidence of table absence.

## Category A (19 — not in `.ccd`)

### Original 7 from session handoff (5 directly verified)

| Directory | Test string | .ccd hits |
|---|---|---|
| `ceos_to_equipment_variants_tables` | `3k_cp01_hero_guo_jia_unique` | 0 |
| `ceos_to_incident_junctions_tables` | — (0 data rows; vacuous) | n/a |
| `ceos_to_duel_outcome_modifiers_tables` | — (no distinctive string available) | n/a |
| `ceo_to_target_province_junctions_tables` | `3k_main_province_jianye` | 0 |
| `ceo_to_target_junction_reasons_tables` | `LIU_BEI_FACTION_FEATURE` | 0 |
| `ceo_to_target_factions_tables` | `NANMAN_FEALTY_FEATURE` | 0 |
| `ceo_to_target_ceo_junctions_tables` | `LU_BU_FACTION_FEATURE` | 0 |

### +10 from prior session's U-probing pass

| Directory | Evidence | .ccd hits |
|---|---|---|
| `ceo_sets_tables` | 13 random `key` samples | 0 / 13 |
| `ceo_event_feed_categories_tables` | Length-prefixed `09 00 "ancillary"` / `07 00 "default"` | 0 / 2 |
| `ceo_location_enums_tables` | Length-prefixed `character`, `faction`, `world` | 0 / 3 |
| `ceo_to_ui_display_junctions_tables` | 9 `male_image` values | 0 / 9 |
| `ceo_set_items_tables` | 13 `ceo_set` values; FK to A-table | 0 / 13 |
| `ceo_initial_data_stages_tables` | 15 random + 22 orphan keys | 0 / 37 |
| `ceo_initial_data_to_stages_tables` | FK chain leads to A-table; no marker association | 0 (col 3 probes) |
| `ceo_initial_data_scripted_permissions_tables` | Same reasoning | 0 (col 2 probes) |
| `ceo_active_permissions_tables` | 0 data rows; vacuous | n/a |
| `ceo_equipped_set_bonuses_to_incident_junctions_tables` | Table-exclusive set key 0 hits | 0 |

### +2 newly discovered this session

| Directory | Evidence | .ccd hits |
|---|---|---|
| `ceo_post_battle_loot_chances_tables` | All 5 `campaign_group` keys (FK to outside-ceo_db table) | 0 / 5 |
| `ceo_trigger_behaviour_enums_tables` | All 7 length-prefixed `key` values (`all_ceos_and_spawners` etc.) | 0 / 7 |

Both have no `*_TABLE_*` marker association in the section-marker pool —
consistent with A. The session handoff classification of these as C was
wrong (they are RPFM-handled enum dictionaries referenced by-string from
other tables that *are* in the .ccd).

## Category B (3 — keys present in `.ccd`)

| Directory | Marker | Rows | Orphan keys | Notes |
|---|---|---|---|---|
| `ceo_effect_lists_tables` | `EFFECTS_LIST_TABLE_CREATE` | 3472 | 2 | Both orphans (`3k_main_ancillary_armour_jiang_wei_armour_unique`, `3k_main_ancilliary_armour_dong_min_armour_unique`) are present in the .ccd. Parse the B section directly — harvesting from references misses them. |
| `ceo_groups_tables` | `CEO_GROUP_TABLE_CREATE` | 973 | 0 | Probed samples present in .ccd. |
| `ceo_permissions_tables` | `PERMISSIONS_TABLE_CREATE` | 759 | 0 | Probed samples present in .ccd. |

## Category C top-level (14 — own `*_TABLE_CREATE` marker)

| Directory | Marker |
|---|---|
| `ceo_categories_tables` | `CEO_CATEGORY_TABLE_CREATE` |
| `ceo_equipment_category_managers_tables` | `CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_CREATE` |
| `ceo_equipment_managers_tables` | `CEO_EQUIPMENT_MANAGER_TABLE_CREATE` |
| `ceo_equipped_set_bonuses_tables` | `EQUIPPED_SET_BONUS_TABLE_CREATE` |
| `ceo_initial_datas_tables` | `INITAL_CEO_TABLE_CREATE` |
| `ceo_nodes_tables` | `CEO_NODE_TABLE_CREATE` |
| `ceo_rarities_tables` | `RARITY_TABLE_CREATE` |
| `ceo_scripted_permissions_tables` | `SCRIPTED_PERMISSIONS_TABLE_CREATE` |
| `ceo_spawners_tables` | `SPAWNER_TABLE_CREATE` |
| `ceo_template_managers_tables` | `CEO_TEMPLATE_MANAGER_TABLE_CREATE` |
| `ceo_thresholds_tables` | `CEO_THRESHOLD_TABLE_CREATE` |
| `ceo_trigger_targets_tables` | `TRIGGER_TARGET_TABLE_CREATE` |
| `ceo_triggers_tables` | `TRIGGER_TABLE_CREATE` |
| `ceos_tables` | `CEO_TABLE_CREATE` |

## Category C-sub (27 — embedded in a parent's section)

Includes the 7 former Category-U junctions, now resolved:

| Directory | Parent marker |
|---|---|
| `ceo_anti_ceo_pairs_tables` | `CEO_TABLE_CREATE` |
| `ceo_can_equip_requirements_tables` (0 rows) | `CEO_TABLE_CREATE` |
| `ceo_effect_list_to_effects_tables` | `EFFECTS_LIST_TABLE_CREATE` |
| `ceo_equipment_manager_all_possible_ceos_tables` | `CEO_EQUIPMENT_MANAGER_TABLE_CREATE` |
| `ceo_equipment_manager_campaign_lookups_tables` | `CEO_EQUIPMENT_MANAGER_TABLE_CREATE` |
| `ceo_equipment_manager_to_category_managers_tables` | `CEO_EQUIPMENT_MANAGER_TABLE_CREATE` |
| `ceo_equipment_manager_types_tables` | `CEO_EQUIPMENT_MANAGER_TABLE_CREATE` |
| `ceo_equipped_set_bonus_ceos_tables` | `EQUIPPED_SET_BONUS_TABLE_CREATE` |
| `ceo_equipped_set_bonus_effect_bundles_tables` | `EQUIPPED_SET_BONUS_TABLE_CREATE` |
| `ceo_group_ceos_tables` | `CEO_GROUP_TABLE_CREATE` |
| `ceo_group_spawners_tables` | `CEO_GROUP_TABLE_CREATE` |
| `ceo_initial_data_active_ceos_tables` | `INITAL_CEO_TABLE_CREATE` |
| `ceo_initial_data_active_spawners_tables` | `INITAL_CEO_TABLE_CREATE` |
| `ceo_initial_data_equipments_tables` | `INITAL_CEO_TABLE_CREATE` |
| `ceo_initial_data_triggers_tables` | `INITAL_CEO_TABLE_CREATE` |
| `ceo_permissions_groups_tables` | `PERMISSIONS_TABLE_CREATE` |
| `ceo_scripted_permissions_to_permissions_tables` | `SCRIPTED_PERMISSIONS_TABLE_CREATE` |
| `ceo_spawner_can_spawn_requirements_tables` (0 rows) | `SPAWNER_TABLE_CREATE` |
| `ceo_template_manager_all_possible_ceos_tables` | `CEO_TEMPLATE_MANAGER_TABLE_CREATE` |
| `ceo_template_manager_campaign_lookups_tables` | `CEO_TEMPLATE_MANAGER_TABLE_CREATE` |
| `ceo_template_manager_ceo_limits_tables` | `CEO_TEMPLATE_MANAGER_TABLE_CREATE` |
| `ceo_template_manager_ceo_spawn_limits_tables` | `CEO_TEMPLATE_MANAGER_TABLE_CREATE` |
| `ceo_template_manager_supported_categories_tables` | `CEO_TEMPLATE_MANAGER_TABLE_CREATE` |
| `ceo_template_manager_types_tables` | `CEO_TEMPLATE_MANAGER_TABLE_CREATE` |
| `ceo_threshold_nodes_tables` | `CEO_THRESHOLD_TABLE_CREATE` |
| `ceo_trigger_target_requirements_tables` (0 rows) | `TRIGGER_TARGET_TABLE_CREATE` |
| `ceo_trigger_to_trigger_targets_tables` | `TRIGGER_TABLE_CREATE` |

Three C-sub tables have 0 data rows. Whether the .ccd carries a "0 rows"
header for them under their parent section is a question for the parser
to answer — it doesn't affect functional correctness.

## Counts

- A: 19 (no marker; not in .ccd)
- B: 3 (own marker; key-only payload)
- C top-level: 14 (own marker; full payload)
- C-sub: 27 (embedded in parent's section)
- U: 0
- **Total: 63** ✓

## Notes for the parser

1. **17 sections, not 63 tables.** The parser walks 17 `*_TABLE_CREATE`
   markers. For each section, it emits 1 (the parent) or more (parent +
   sub-blocks) TSVs.
2. **`auto_id` is export-only.** When emitting C-sub TSVs that have an
   `auto_id` column, the parser must synthesize a value. The roundtrip
   north star only requires `.ccd ↔ .ccd` byte equality; reproducing
   `data__.tsv` byte-for-byte is *not* required and may be impossible
   because auto_id values are likely a deterministic hash generated by
   the assembly kit at export time.
3. **String table.** All strings are length-prefixed (`<u16 LE> <N
   bytes>`) and appear to be interned: a string typically appears at most
   once in the .ccd regardless of how many table rows reference it. Row
   data refers to strings by offset/ID, not by inline copy.
4. **Section-marker pool also contains `*_TABLE_POPULATE` and `*_BLOCK`
   markers.** The `_POPULATE` markers likely delimit the per-row payload
   region within each section; `_BLOCK` markers (e.g.
   `CEO_LIMITS_BLOCK`, `NODE_LIMITS_BLOCK`, `CEO_SPAWN_LIMITS_BLOCK`)
   correspond to column groupings within
   `ceo_template_manager_ceo_limits_tables`. Documenting these belongs in
   `format.md`, not here.

## Recommendation on the byte-perfect roundtrip goal

The north star ("`.ccd → in-memory → .ccd` identical to original bytes")
is now well-scoped:

1. **Category A (19 TSVs) are pass-through inputs**, not in the .ccd, not
   roundtripped.
2. **Category B (3 TSVs) are parsed directly** from their B section as
   key lists. Orphans are recovered because the section stores every key,
   not just referenced ones.
3. **Category C top-level (14) + C-sub (27) = 41 TSVs are the
   roundtrip surface.** All 17 marker sections must be parsed and
   re-encoded byte-for-byte.
4. **TSV-set equality is not part of the success criterion.** Auto_id
   values and possibly row ordering in C-sub TSVs are export-only
   artifacts; the bytes the .ccd actually encodes are what must
   roundtrip.

**Proposed north-star phrasing (`CLAUDE.md`):**

> Byte-perfect roundtrip of `ceo_data.ccd`: `bytes_in == bytes_out`. TSV
> output is a useful intermediate but not a success criterion — Category
> A TSVs are RPFM-only, and some columns (notably `auto_id`) are
> export-time artifacts not stored in the binary.
