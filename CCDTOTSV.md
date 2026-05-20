# CCD → TSV emit spec

Implementation lives in `src/lib.rs` (`emit_*_tsv` family) and is wired into
the `extract` CLI subcommand in `src/main.rs`. Run:

```
cargo run --release -- extract <ccd> <out_dir>
```

to produce one `<out_dir>/<table_name>/data__.tsv` per supported section.

## Scope

`reference/ceo_db/` contains 63 TSV directories. The CCD encodes **44** of
them; the other 19 are Category A — RPFM-handled, not in the .ccd at all
(see `docs/tables.md`). Excluded by design.

All 44 in-scope tables emit on every run, even when content can't be
fully reconstructed from binary alone.

## Coverage at a glance

| Group | Count | Tables |
|------|------:|--------|
| Perfect match (100% sorted-row equality) | 24 | see § Perfect-match tables |
| Near-perfect, known-rationale gap | 10 | see § Near-perfect tables |
| Display-string differences (binary fields correct; loc-keys vs resolved) | 5 | `ceo_categories`, `ceo_equipped_set_bonuses`, `ceo_nodes`, `ceo_rarities`, `ceo_triggers` |
| **Synth-key emit (4 c0_3a junctions)** — data captured but stage_keys synthesized | 4 | `ceo_initial_data_active_ceos`, `ceo_initial_data_active_spawners`, `ceo_initial_data_equipments`, `ceo_initial_data_triggers` |
| Empty by design (0 rows in reference) | 3 | `ceo_can_equip_requirements`, `ceo_spawner_can_spawn_requirements`, `ceo_trigger_target_requirements` |

### Perfect-match tables (24)

| Section / source | TSV |
|---|---|
| c0_13 inner walk | (display-string only, see below) |
| c0_15 g[4]∪g[5] | `ceo_template_manager_supported_categories_tables` |
| c0_15 LIMITS_GROUP × 2 | (near-perfect, see below) |
| c0_15 SPAWN_LIMITS_BLOCK | `ceo_template_manager_ceo_spawn_limits_tables` |
| c0_15 parent | `ceo_template_managers_tables` |
| c0_15 static enum | `ceo_template_manager_types_tables` |
| c0_20 g[1] | `ceo_equipment_manager_to_category_managers_tables` |
| c0_20 parent | `ceo_equipment_managers_tables` |
| c0_20 static enum | `ceo_equipment_manager_types_tables` |
| c0_22 inner walk | `ceo_equipment_category_managers_tables` |
| c0_24 inner g[1] | `ceo_equipped_set_bonus_ceos_tables` |
| c0_24 inner g[2] | `ceo_equipped_set_bonus_effect_bundles_tables` |
| c0_27 parent (B keys) | `ceo_groups_tables` |
| c0_2a inner walk | (near-perfect — 2 rows bootstrap, see below) |
| c0_2e inner walk | `ceo_spawners_tables` |
| c0_32 inner walk | `ceo_thresholds_tables` |
| c0_32 g[6] | `ceo_threshold_nodes_tables` |
| c0_38 parent | `ceo_scripted_permissions_tables` |
| c0_41 inner walk | `ceo_trigger_targets_tables` |
| c0_45 inner walk | `ceo_effect_list_to_effects_tables` |
| c0_45 parent (B keys) | `ceo_effect_lists_tables` |
| c0_1c parent (B keys) | `ceo_permissions_tables` |
| 86_4a super-section 0 | `ceo_template_manager_campaign_lookups_tables` |
| 86_4a super-section 1 | `ceo_equipment_manager_campaign_lookups_tables` |
| c0_3a parent | `ceo_initial_datas_tables` |
| (header-only, 0 rows in ref) | `ceo_can_equip_requirements_tables`, `ceo_spawner_can_spawn_requirements_tables`, `ceo_trigger_target_requirements_tables` |

### Near-perfect tables (10)

| TSV | Match | Reason |
|---|---|---|
| `ceos_tables` | 3174 / 3176 | **`turns_to_expire = 10` is unrecoverable for two specific rows** (`3k_main_ceo_trait_physical_heartbroken`, `3k_main_ceo_trait_physical_lovestruck`). c0_2a g[2] stores `turns_to_expire` for every ceo and reads `0` for these two rows — but the reference TSV has `10`. The asskit must source the override from somewhere outside c0_2a (likely a trailer super-section or another denormalised column that's not yet decoded). Our emitter writes `0` for both rows; downstream tools should either tolerate this 2-row drift or bootstrap from the reference TSV. **No action planned** — search of the .ccd for the value `10` produces too many hits to disambiguate, and editing these two ceos via TSV roundtrip wouldn't be able to preserve the `10` either (.ccd → .ccd still byte-perfect because the value isn't *in* c0_2a). |
| `ceo_anti_ceo_pairs_tables` | 243 / 247 | Asskit ordering rule unknown — binary is fully symmetric (494 directed = 2 × 247), we canonicalise via `ceo < anti_ceo` alpha sort; 4 pairs are reversed in reference for unknown reasons |
| `ceo_group_ceos_tables` | 8042 / 8308 | Asskit collapses `(group, ceo)` duplicates in the binary (1 reference group has 312 TSV rows → 163 binary entries) |
| `ceo_group_spawners_tables` | 1619 / 1621 | Same asskit dedup, 2 duplicates collapsed |
| `ceo_scripted_permissions_to_permissions_tables` | 758 / 759 | Same asskit dedup |
| `ceo_template_manager_ceo_limits_tables` | 1564 / 1567 | Same asskit dedup |
| `ceo_trigger_to_trigger_targets_tables` | 210 / 214 | `process_order_priority` is not stored in c0_43 — asskit reorders by priority at export but stores only the ordering, not the value; we emit 0 for every row |
| `ceo_permissions_groups_tables` | 761 / 763 | Asskit dedup — `gao_gan` and `lu_xun` each appear as 2 identical reference rows with different auto_ids; binary stores one bitmap, we emit one row |
| `ceo_equipment_manager_all_possible_ceos_tables` | 439 / 450 (97%) | c0_20 g[2] stores the asskit-EXPANDED `all_ceos` per manager, not the source `include_ceo_group` list. Two-stage recovery: (1) candidate filter = groups whose ceos ⊆ all_ceos AND name doesn't contain `_trigger_`; (2) keep **all maximal-subset** candidates (not strictly contained in another). 11 ref-only remaining = 9 empty `ep_*_armour_faction_<element>` placeholders + 1 `_non_deployable` empty + 1 `_equipment_permissions_zhao_yun` overlap; 3 ours-only = `_sword_one_handed` over-emits for 3 managers. See § Reverse-engineering all_possible_ceos. |
| `ceo_template_manager_all_possible_ceos_tables` | 119 / 120 (99%) | Same algorithm as equipment_manager (over c0_15 g[6]). Only 1 ref-only row missing (`_equipment_permissions_zhao_yun` for character_generic). |

### Synth-key emit — c0_3a junctions (4)

These 4 junction tables reference `initial_data_stage` (a FK into `ceo_initial_data_stages_tables`, which is **Category A** — not in the .ccd). Stage definitions live entirely outside the binary; c0_3a parent rows just inline each stage's content per row. We capture the per-stage content but synthesize the `initial_data_stage` column as `<parent_key>_stage_<i>` (deterministic but not matching reference).

| TSV | Ours | Ref | Notes |
|---|---|---|---|
| `ceo_initial_data_active_ceos_tables` | 29407 | 12375 | 2733 unique `(ceo, delta)` content tuples — 2722 match reference, 11 ref-only (those ceos appear in Cat A stages with no c0_3a parent referencing them). Over-emit factor ~2.4× because parents share stage content but the .ccd inlines each instance. |
| `ceo_initial_data_active_spawners_tables` | 3339 | 5 | 2 unique `(spawner, points)` tuples — both match. Over-emit ~668× (only 5 ref stages reference spawners, but their content is inlined across ~3300 parent rows). |
| `ceo_initial_data_equipments_tables` | 5181 | 2334 | 857 unique `(category, slot, ceo, target)` tuples — 852 match, 5 ref-only. Over-emit ~2.2×. **`target` column uses the `*_equipment` enum**, not `*_ceo_manager` (gotcha consistent with c0_2a `equipped_in_location`). |
| `ceo_initial_data_triggers_tables` | 4029 | 137 | 10 unique `(trigger, priority)` tuples — all match. `process_order_priority` not stored in c0_3a (same as c0_43); we emit 0 for every row. Over-emit ~29×. |

Why the over-emit can't be fixed without external data: the asskit's source TSV defines each unique stage once in `ceo_initial_data_stages_tables` (Cat A), then references it from many `ceo_initial_datas_tables` rows via the `to_stages` join. The .ccd loses this normalisation — each c0_3a parent row inlines its stage content verbatim. We can dedup by content to shrink the output, but the asskit may give different stage_keys to identically-contented stages (5 different `_wealth_*` stage keys for one `(wealth_spawner, 0)` content tuple), so dedup-by-content under-emits by a different amount.

### Display-string differences (5)

Binary fields all correct; some columns hold loc-keys (`ceo_categories_title_...`) or empty/sentinel slots that the asskit resolves through external `.loc` files at export. Cannot roundtrip without those files.

| TSV | Affected columns |
|---|---|
| `ceo_categories_tables` | `title` (blank in our output vs `"Armour"` etc) |
| `ceo_equipped_set_bonuses_tables` | `title`, `description` (loc-keys vs display) |
| `ceo_nodes_tables` | `title`, `description` (blank per spec); reference `icon_path` resolves loc-key |
| `ceo_triggers_tables` | `payload_description` (blank per spec vs `"HIDDEN:..."` strings) |
| `ceo_rarities_tables` | `rarity_name` (`ceo_rarities_rarity_name_common` vs `Common`); use bootstrap variant `emit_ceo_rarities_tsv(parsed, ref_db_dir, bytes)` if you need the display strings |

## Field mappings

Walk `populate_record(name).children` — each child is a 2-node group `[Ascii(key), Record(inner)]` unless noted.

### c0_1c — PERMISSIONS_TABLE_POPULATE → 2 TSVs

**`ceo_permissions_tables`** — B-table key column. The outer `Ascii(key)` per row is the entire TSV row (1 column).

**`ceo_permissions_groups_tables`** — decoded from the inner `LOCATION_PERMISSIONS_BLOCK` bitfield.

Inner shape per permission row:

```
group = {
    Ascii = key
    Record(PERMISSIONS_DATA_SECTION) = {
        Record(LOCATION_PERMISSIONS_BLOCK) = {  // 5 groups, indexed by Unknown25(0..4) location enum
            group = {
                Unknown25(N)   // N = 0..4 (location index)
                Record(CEO_AND_SPAWNER_PERMISSIONS_SECTION) = {
                    U64Array[8]   // 8 bitmaps per location
                        // arrays[0..4] = ceo overrides: point_gain_enabled,
                        //                point_gain_disabled, state_active, state_inactive
                        // arrays[4..8] = spawner equivalents (skipped — different TSV)
                }
            }
        }
    }
}
```

**Bit decoding** (verified via `analysis/probe_c0_1c_ceo_bits.rs`, 9278/10886 bits matched):
- Each set bit's index = the **`val`** (1-based compile-order id) of a c0_09 ceo.
- Resolve val → ceo entity_id via c0_09's CREATE `(entity_id, val)` pairs.

**Picking the group column per (perm, bit-set):**
1. **Candidates** = groups whose ceo set ⊆ the affected ceo set (from c0_27 reverse index).
2. **Maximal filter** — drop any candidate strictly contained in another.
3. **Group by identical ceo-set fingerprint** (multiple groups can share membership).
4. **Tie-break per cluster**:
   - Exact match to `perm_key.replace("_ceo_permissions_", "_ceo_group_")` → just that.
   - Else any candidate whose key *starts with* the canonical → those (handles `_protagonist` → `_protagonist_all`).
   - Else emit all candidates in the cluster (handles `_follower_enable` → both `follower_faction_all` + `follower_faction_han_chinese`).

The 4 bool override columns: for each output row, `flags[ai]` (ai ∈ 0..4) is `true` iff any ceo in the chosen group had its bit set in array `ai` of any of the 5 LPB groups.

### c0_13 — CEO_CATEGORY_TABLE_POPULATE → `ceo_categories_tables`

```
group = {
    Ascii        = key
    Record(inner) = {
        Ascii      = title          ← IGNORE (loc-key; blank in TSV)
        Ascii      = icon_path
        Bool       = is_hidden_from_display
        Unknown23  = event_feed_category    (0 → "default", 1 → "ancillary")
    }
}
```

### c0_15 — CEO_TEMPLATE_MANAGER_TABLE_POPULATE → 6 TSVs

Inner record has 8 children:

| Idx | Type | TSV use |
|---|---|---|
| 0 | U32 | `ceo_template_managers_tables.behviour` (enum: 0=character/1=faction/2=world/3=only_display) |
| 1 | Record (`80 17`) LIMITS_GROUP | `ceo_template_manager_ceo_limits_tables` with `scoped_limit_or_local_only_limit=false` |
| 2 | Record (`80 17`) LIMITS_GROUP | same TSV with `=true` |
| 3 | Record (`c0 1b`) SPAWN_LIMITS_BLOCK | `ceo_template_manager_ceo_spawn_limits_tables` |
| 4 | AsciiArray | spawn-categories — `ceo_template_manager_supported_categories_tables` with `can_spawn_ceos=true` |
| 5 | AsciiArray | own-categories — same TSV with `can_own_ceos=true` (union of g[4] and g[5] = one row per category with both bools) |
| 6 | AsciiArray | expanded `all_ceos` — sources `ceo_template_manager_all_possible_ceos_tables` via greedy set cover (see § Reverse-engineering all_possible_ceos) |
| 7 | AsciiArray | second ceo list, semantics unresolved |

Each LIMITS_GROUP has 3 NESTED_BLOCKS sub-records (c0_18/c0_19/c0_1a) for category/ceo/node limits. Each entry is a 2-child group `[Ascii(key), U32(max_limit)]` (no sub-record wrapper, unlike c0_32 threshold_nodes).

SPAWN_LIMITS_BLOCK entries are 2-child groups `[Ascii(ceo), U32(spawn_limit)]`.

### c0_20 — CEO_EQUIPMENT_MANAGER_TABLE_POPULATE → 4 TSVs

Inner record has 3 children:

| Idx | Type | TSV use |
|---|---|---|
| 0 | U32 | `ceo_equipment_managers_tables.exists_in_location` (0=character_equipment, 1=faction_equipment) |
| 1 | AsciiArray | `ceo_equipment_manager_to_category_managers_tables.category_manager` |
| 2 | AsciiArray | expanded `all_ceos` — sources `ceo_equipment_manager_all_possible_ceos_tables` via greedy set cover (see § Reverse-engineering all_possible_ceos) |

### c0_22 — CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_POPULATE → `ceo_equipment_category_managers_tables`

```
group = {
    Ascii        = key
    Record(inner) = {
        Ascii  = category
        U32    = minimum_slots
        U32    = maximum_slots
        Bool   = slots_can_be_empty
        Bool   = slots_allow_equipped_inactive_ceos
        Bool   = slot_ceos_are_permanent_once_equipped
        Bool   = slot_ceos_are_selectable
        U64    = ceo_source_location_bitmask
    }
}
```

Bitmask → 3 ordered source-location columns:
- `0` → all three blank
- `1` → `("character_ceo_manager", "", "")`
- `2` → `("faction_ceo_manager",   "", "")`
- `3` → `("faction_ceo_manager",   "character_ceo_manager", "")`

### c0_24 — EQUIPPED_SET_BONUS_TABLE_POPULATE → 3 TSVs

```
group = {
    Ascii        = key
    Record(inner) = {
        U32         = location          (0 → "character_equipment", 1 → "faction_equipment")
        AsciiArray  = ceos_in_set       → ceo_equipped_set_bonus_ceos_tables (auto_id, key, ceo)
        Record(EFFECT_BUNDLES_IN_ORDER_BLOCK) → ceo_equipped_set_bonus_effect_bundles_tables (no auto_id; keyed by (key, num_ceos))
            each entry = [U32(num_ceos_equipped), Ascii(ceo_effect_list)]
        Ascii       = title             ← loc-key in binary; reference TSV has display
        Ascii       = description       ← loc-key in binary; reference TSV has display
        Ascii       = icon_path
        I32         = sort_order
    }
}
```

### c0_27 — CEO_GROUP_TABLE_POPULATE → 3 TSVs

`ceo_groups_tables` (B-table parent) = outer `Ascii(ceo_group)`.

Inner record `CEO_GROUP_DATA_SECTION` has one group with 2 children:

```
Record(CEO_GROUP_DATA_SECTION) {
    group = {
        Record(CEOS_BLOCK)         ← ceo_group_ceos_tables (auto_id, ceo_group, ceo, F32 trigger_weighting)
        AsciiArray = spawners      ← ceo_group_spawners_tables (auto_id, ceo_group, ceo_spawner)
    }
}
```

`auto_id` is sequential u32 from 1 (.ccd does not store auto_id — synthesized at export time).

**Asskit dedup caveat:** the binary collapses entries that share `(group, ceo)`. Re-emitted rowcount ≤ reference for groups with duplicates — one reference group has 312 entries that collapse to 163 in the .ccd.

### c0_2a — CEO_TABLE_POPULATE → 4 TSVs

Inner `CEO_RECORD` has 23 children:

| Idx | Type | TSV use |
|---|---|---|
| 0 | Ascii | `ceos_tables.category` |
| 1 | U32 | `ceos_tables.priority` |
| 2 | U32 | `ceos_tables.turns_to_expire` (almost always 0; 2 rows store value 10 elsewhere, in trailer super-section — bootstrap gap) |
| 3 | I32 | `ceos_tables.point_change_per_turn_if_inactive` |
| 4 | I32 | `ceos_tables.point_change_per_turn_while_active` |
| 5 | I32 | `ceos_tables.point_change_per_turn_while_equipped` |
| 6 | U32 | `ceos_tables.exists_in_location` (_ceo_manager enum) |
| 7 | U32 | `ceos_tables.equipped_in_location` (**_equipment enum**; spec line 76's "ceo_manager" wording is misleading, verified against ref) |
| 8 | Record | CEO_REQUIREMENTS_SECTION (empty in reference) — skip |
| 9 | Record | CEO_REQUIREMENTS_SECTION (empty) — skip |
| 10 | AsciiArray | → `ceo_can_equip_requirements_tables` (empty in reference; we emit header-only) |
| 11 | Ascii | `ceos_tables.provides_scripted_permissions_on_spawn` |
| 12 | AsciiArray | → `ceo_anti_ceo_pairs_tables` (binary stores bidirectional pairs; canonicalised via alpha sort, 4 ref pairs use unknown reverse rule) |
| 13 | Ascii | loc-key for threshold table — skip |
| 14 | Bool | `ceos_tables.can_be_looted_post_battle` |
| 15 | U16 | `ceos_tables.inheritance_chance` |
| 16 | Bool | `ceos_tables.can_be_traded_in_diplomacy` |
| 17 | Bool | `ceos_tables.can_be_stolen` |
| 18 | Ascii | `ceos_tables.rarity` |
| 19 | AsciiArray | set_bonuses — appears in `ceo_equipped_set_bonus_ceos_tables` via c0_24 instead (no separate junction TSV here) |
| 20 | Bool | `ceos_tables.can_be_unequipped` |
| 21 | Bool | `ceos_tables.can_be_transferred_if_equipped` |
| 22 | Bool | `ceos_tables.cannot_reequip_until_next_round_if_unequipped` |

### c0_2e — SPAWNER_TABLE_POPULATE → `ceo_spawners_tables` (+ empty `ceo_spawner_can_spawn_requirements_tables`)

Inner `SPAWNER_DATA_SECTION` has 14 children:

```
0  U32   spawn_threshold
1  U32   min_points
2  U32   max_points
3  I32   points_change_per_turn_if_spawing_enabled    [sic — column name from asskit]
4  I32   points_change_per_turn_if_spawing_disabled
5  Bool  reset_if_point_gain_disabled
6  Bool  reset_if_spawning_disabled
7  Bool  destroy_if_point_gain_disabled
8  Bool  destroy_if_spawning_disabled
9  U32   exists_in_location (0=character_ceo_manager, 1=faction_ceo_manager)
10 Ascii spawns_ceo
11 Record(empty c0_31 sub-block) — skip
12 Record(empty c0_31 sub-block) — skip
13 Ascii provides_scripted_permissions_on_spawn
```

### c0_32 — CEO_THRESHOLD_TABLE_POPULATE → 2 TSVs

```
group = {
    Ascii = key
    Record(CEO_THRESHOLD_DATA_SECTION) = {
        U32   = point_threshold_to_activate     ← apply u24_swap_if_high
        U32   = point_threshold_to_destroy      ← apply u24_swap_if_high  (note asskit typo: `point_theshold_to_destroy`)
        U32   = starting_points                 ← apply u24_swap_if_high
        U32   = max_points                      ← apply u24_swap_if_high
        Bool  = resets_to_starting_points_when_deactivated
        Ascii = ceo
        Record(THRESHOLD_NODES_DATA_SECTION) → ceo_threshold_nodes_tables
            each entry = 1-child group wrapping a sub-record [Ascii(ceo_node), U32(threshold), Bool(can_downgrade)]
    }
}
```

The `ceo_threshold_nodes_tables.ceo_threshold` column FKs to the OUTER threshold key, not the inner `ceo` field.

`u24_swap_if_high`: TK's .ccd stores tag `0x18` (U32_24BIT) big-endian, contradicting ESF spec's little-endian. Helper byte-swaps the lower 24 bits when value > `u16::MAX`.

### c0_36 — CEO_NODE_TABLE_POPULATE → `ceo_nodes_tables`

```
group = {
    Ascii = key
    Record(inner) = {
        Ascii = ceo_effect_list
        I32   = point_change_per_turn_if_active
        Ascii = title           ← IGNORE (blank in TSV)
        Ascii = description     ← IGNORE (blank in TSV)
        Ascii = icon_path       ← binary stores loc-key, reference has resolved path
        Ascii = opinion_topic_modifier
    }
}
```

### c0_38 — SCRIPTED_PERMISSIONS_TABLE_POPULATE → 2 TSVs

```
group = {
    Ascii = key
    Record(inner) = {
        U32  = exists_in_and_provides_permission_to_location
               (0=character_ceo_manager, 1=faction_ceo_manager)
        AsciiArray   ← ceo_scripted_permissions_to_permissions_tables (auto_id, key, permission)
        Record(LOCATION_PERMISSIONS_BLOCK)  ← skip (opaque)
    }
}
```

### c0_41 — TRIGGER_TARGET_TABLE_POPULATE → `ceo_trigger_targets_tables` (+ empty requirements)

```
group = {
    Ascii = key
    Record(inner) = {
        U32   = trigger_behaviour    ← enum 0..=6 (see table below)
        Ascii = target_individual_ceo
        Ascii = target_group
        U32   = num_to_target
        I32   = min_points_applied
        I32   = max_points_applied
        Record(empty c0_31)          ← skip
        Record(empty c0_31)          ← skip
    }
}
```

`trigger_behaviour` enum (note the gap at 4):

| u32 | string |
|-----|--------|
| 0 | `all_ceos_and_spawners` |
| 1 | `ceos_and_spawners_with_ceos_that_are_equipped` |
| 2 | `ceos_and_spawners_with_ceos_that_exist` |
| 3 | `spawners_with_ceos_that_dont_exist` |
| 5 | `spawners_with_ceos_that_dont_exist_avoiding_anti_ceo` |
| 6 | `spawners_that_can_get_points_and_spawn` |

### c0_43 — TRIGGER_TABLE_POPULATE → 2 TSVs

```
group = {
    Ascii = key
    Record(inner) = {
        U32  = target_location  (0=character_ceo_manager, 1=faction_ceo_manager)
        AsciiArray = targets → ceo_trigger_to_trigger_targets_tables (auto_id, key, target, 0)
        Ascii                   ← IGNORE (`payload_description` blank in TSV; reference has `HIDDEN:…` strings)
    }
}
```

`process_order_priority` is not in c0_43 — the asskit reorders targets by priority at export and stores only the ordering, not the value. We emit `0` for every row (matches 210/214; 4 ref rows with priority=1 unrecoverable).

### c0_45 — EFFECTS_LIST_TABLE_POPULATE → 2 TSVs

B-table parent: `ceo_effect_lists_tables` (outer Ascii key only).

```
group = {
    Ascii = effect_list
    Record(data_section) = {
        Record(EFFECT_INFOS_BLOCK) = {
            group = {
                Ascii = effect
                F32   = value           ← 4-decimal format
                Ascii = effect_scope
                Ascii = optional_only_in_game_mode
            }
        }
    }
}
```

`auto_id` sequential u32 from 1.

### c0_48 — RARITY_TABLE_POPULATE → `ceo_rarities_tables`

```
group = {
    Ascii = key
    Record(inner) = {
        U32   = rarity_value
        Ascii = rarity_name   ← loc-key in binary; reference TSV has display name
    }
}
```

Tree-side emitter: `emit_ceo_rarities_tsv_from_tree`. Bootstrap variant: `emit_ceo_rarities_tsv(parsed, ref_db_dir, bytes)` reads the display names from the reference TSV.

### 86_4a trailer super-sections → 2 campaign_lookups TSVs

Both `MANAGER_LOOKUP_SECTION` super-sections in the trailer:

| Super-section | TSV | Manager FK |
|---|---|---|
| 0 | `ceo_template_manager_campaign_lookups_tables` | c0_03 → template_manager |
| 1 | `ceo_equipment_manager_campaign_lookups_tables` | c0_05 → equipment_manager |

Each item carries 6 string-pool slot ids + 1 manager entity FK. Combined with the parent group's outer slot, the 7 string columns map as:

| Source | TSV column |
|---|---|
| `group.group_slot` resolved string, stripped of trailing behaviour-enum suffix | `campaign` |
| `item.slots[0]` | `faction` |
| `item.slots[1]` | `subculture` |
| `item.slots[2]` | `culture` |
| `item.manager_entity_id` → key | `template_manager` / `equipment_manager` |
| `item.slots[3]` | `agent` |
| `item.slots[4]` | `agent_subtype` |
| `item.slots[5]` | `character_generation_template` |

The behaviour-enum suffix on the group slot is one of:
- super-section 0: `character_ceo_manager`, `faction_ceo_manager`, `world_ceo_manager`, `only_display`
- super-section 1: `character_equipment`, `faction_equipment`

## Reverse-engineering all_possible_ceos

c0_15 g[6] and c0_20 g[2] both store flat `all_ceos` AsciiArrays — the asskit's expansion of each manager's `include_ceo_group` list. The recovery is shared between both emitters in `pick_include_ceo_groups()`:

1. **Candidates** = c0_27 groups whose ceo set ⊆ manager's all_ceos **AND** whose name does **NOT contain `_trigger_`**. (The asskit never uses trigger groups as `include_ceo_group` references — they're spawner-side bookkeeping. Excluding them eliminates all OURS-only false picks.)
2. **Maximal-subset filter** — keep candidates whose ceo set isn't strictly contained in another candidate's. (Not greedy set cover — the asskit lists multiple overlapping/redundant groups like `_ancillary_title` for every manager whose all_ceos covers all 41 title ceos. Greedy minimal-cover would skip those.)
3. Emit `(manager_key, group_key)` per chosen group, sorted alphabetically.

**Why it's not 100%** — three sources of remaining drift:

- **Empty placeholder groups** (~9 rows) — `ep_ceo_group_ancillary_armour_faction_<element>` with 0 ceos are listed by the asskit as future-content stubs but can't appear in our candidate set (they don't index any ceo, and an empty group is vacuously subset of everything — too many false positives if we included them).
- **Editorial cross-overlaps** (~1-2 rows) — e.g. `3k_mtu_ceo_equipment_permissions_zhao_yun` referenced from `character_generic`, where the relationship between manager and group can't be inferred from the binary alone.
- **Maximal over-emits** (3 rows) — `_ancillary_weapon_character_sword_one_handed` appears for 3 managers (nanman / generic / zhao_yun) where ref doesn't include it. Likely a domain-specific exclusion rule we don't have.

Earlier iterations of this algorithm tested and rejected:
- **Pure greedy set cover** (90%) — missed all 33 editorial-overlap redundancies because they don't add new coverage.
- **Smallest-first incremental cover** (way over-emit) — picked too many specific singletons.

## Roundtrip semantics

Per `CLAUDE.md`'s north star, the goal is `.ccd → in-memory → .ccd`
byte-perfect roundtrip — TSV byte-perfect roundtrip is **not** a
goal. TSV diffs in the following categories are expected and
accepted:

1. **Row order** — reference TSVs are alphabetically sorted by key; emitted TSVs follow binary order. Sort both to compare.
2. **Display strings** — title, description, payload_description, rarity_name, and the c0_24 set-bonus title/desc are loc-keys (or blank) in binary. The asskit resolves them via external `.loc` files at export. Cannot roundtrip these without the `.loc`s.
3. **auto_id values** — sequential u32 from 1, not the billion-range pseudo-random values in reference. The .ccd does not store auto_id (CLAUDE.md "auto_id is export-only" finding).
4. **Asskit junction dedup** — `(group, ceo)` and similar key tuples collapse in the binary; 6 tables have a small number of duplicate-collapsed rows (`ceo_group_ceos`, `ceo_group_spawners`, `ceo_scripted_permissions_to_permissions`, `ceo_template_manager_ceo_limits`, `ceo_permissions_groups` for `gao_gan` + `lu_xun`, plus the `ceos_tables` adjacent gap below).
5. **`turns_to_expire = 10` for 2 ceo rows is unrecoverable** — `3k_main_ceo_trait_physical_heartbroken` and `3k_main_ceo_trait_physical_lovestruck` have `turns_to_expire=10` in the reference TSV, but c0_2a's `g[2] U32` reads `0` for both. The override is sourced from somewhere outside c0_2a (likely a trailer super-section not yet decoded). The .ccd byte-roundtrips perfectly anyway — the value isn't *in* c0_2a to begin with. Accept the drift; do not attempt to "patch" the emitter to inject `10` since editing those two ceos via TSV roundtrip wouldn't preserve it either.
6. **`process_order_priority` is not in c0_43** — the asskit reorders trigger targets by priority at export but stores only the ordering, not the value. 4 `ceo_trigger_to_trigger_targets_tables` rows have priority=1 in reference; we emit 0 for all.
7. **Expanded vs source** — c0_15 / c0_20 store flat `all_ceos` lists, not the source `include_ceo_group` keys. The two `*_all_possible_ceos_tables` TSVs are reconstructed via greedy set cover over c0_27 groups (≈90% match; asskit's editorial overlaps and empty placeholder groups are lost). See § Reverse-engineering all_possible_ceos.
