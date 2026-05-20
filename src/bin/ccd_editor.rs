//! ccd_editor — egui desktop app for editing and merging Total War:
//! Three Kingdoms `ceo_data.ccd` files.
//!
//! **Current scope:**
//! - Load a .ccd via file picker; list all 17 POPULATE sections with row counts.
//! - Read-only typed table view for every section.
//! - Open a `ceo_db/` source-TSV directory; edit cells in 3 representative
//!   sections (c0_48 RARITY value; c0_13 CEO_CATEGORY is_hidden + event_feed_category;
//!   c0_2e SPAWNER spawn_threshold). Save back through `ccd_reverse::tsv_to_ccd`
//!   to a user-chosen output path. The source TSVs on disk are not mutated —
//!   edits are staged in a temp dir before the encoder runs.
//! - Load a second .ccd (`Open second .ccd…`) to enter **merge mode**:
//!   sidebar shows per-section conflict counts; central panel shows
//!   side-by-side rows for the selected section. c0_48 RARITY has full
//!   per-row take-A / take-B resolution wired; other sections show
//!   "differs: N rows" placeholders pending resolution UI. Save Merged
//!   applies the resolutions to the ceo_db's TSV and runs `tsv_to_ccd`.
//!
//! **Merge-mode assumption:** A.ccd and B.ccd share the same entity_id
//! allocation — typical when both are derivations of the same base
//! game .ccd. Two .ccds built from independent baselines wouldn't
//! match by entity_id and would need key-based reconciliation, which
//! is out of scope for the current MVP.
//!
//! **Pattern for extending edits to other sections:** mirror `render_rarity`.
//! When `ceo_db.is_some()`, decode the row, look up the corresponding TSV row by
//! `(create_table_idx, entity_id)`, render `egui::DragValue` / `Checkbox` /
//! `ComboBox` on the TSV cell strings, and mark `ceo_db.dirty = true` on change.
//! `tsv_to_ccd` already wires every column that's TSV-driven (see `tests/roundtrip.rs`
//! `tsv_to_ccd_edited_*`), so the encoder picks the edit up automatically on save.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ccd_reverse::{
    Ccd, CreateSection, PopulateSection, parse_bytes,
    tsv_to_ccd, tsv_to_ccd_with_overrides,
    CeoGroupJunctions, CeoJunctions, MergeOverrides,
    table_idx_for_record_name,
    esf::{NodeType, RecordNode},
    // Tree-based decoders (M5b): all take `(parsed, bytes)` and
    // operate on the already-decoded ESF tree, eliminating the
    // per-call re-parse the byte-based wrappers would do.
    decode_ceo_category_populate_tree,
    decode_ceo_equipment_category_manager_populate_tree,
    decode_ceo_equipment_manager_populate_tree,
    decode_ceo_equipped_set_bonus_populate_tree,
    decode_ceo_effect_list_populate_tree,
    decode_ceo_group_populate_tree,
    decode_ceo_initial_data_populate_tree,
    decode_ceo_node_populate_tree,
    decode_ceo_permissions_populate_tree,
    decode_ceo_populate_tree,
    decode_ceo_rarity_populate_tree,
    decode_ceo_scripted_permissions_populate_tree,
    decode_ceo_spawner_populate_tree,
    decode_ceo_template_manager_populate_tree,
    decode_ceo_threshold_populate_tree,
    decode_ceo_trigger_populate_tree,
    decode_ceo_trigger_target_populate_tree,
    // CCD → TSV emitters (Extract tab).
    emit_ceo_categories_tsv, emit_ceo_equipped_set_bonuses_tsv,
    emit_ceo_equipment_category_managers_tsv, emit_ceo_group_ceos_tsv,
    emit_ceos_tsv, emit_ceo_thresholds_tsv, emit_ceo_nodes_tsv,
    emit_ceo_scripted_permissions_tsv, emit_ceo_effect_list_to_effects_tsv,
    emit_ceo_triggers_tsv, emit_ceo_trigger_targets_tsv, emit_ceo_spawners_tsv,
    emit_ceo_rarities_tsv_from_tree,
    emit_ceo_groups_tsv, emit_ceo_permissions_tsv, emit_ceo_effect_lists_tsv,
    emit_ceo_can_equip_requirements_tsv, emit_ceo_spawner_can_spawn_requirements_tsv,
    emit_ceo_trigger_target_requirements_tsv,
    emit_ceo_anti_ceo_pairs_tsv, emit_ceo_group_spawners_tsv,
    emit_ceo_equipped_set_bonus_ceos_tsv,
    emit_ceo_scripted_permissions_to_permissions_tsv,
    emit_ceo_equipped_set_bonus_effect_bundles_tsv, emit_ceo_threshold_nodes_tsv,
    emit_ceo_trigger_to_trigger_targets_tsv,
    emit_ceo_template_managers_tsv, emit_ceo_template_manager_types_tsv,
    emit_ceo_equipment_managers_tsv, emit_ceo_equipment_manager_types_tsv,
    emit_ceo_template_manager_supported_categories_tsv,
    emit_ceo_template_manager_all_possible_ceos_tsv,
    emit_ceo_equipment_manager_to_category_managers_tsv,
    emit_ceo_equipment_manager_all_possible_ceos_tsv,
    emit_ceo_template_manager_ceo_limits_tsv,
    emit_ceo_template_manager_ceo_spawn_limits_tsv,
    emit_ceo_template_manager_campaign_lookups_tsv,
    emit_ceo_equipment_manager_campaign_lookups_tsv,
    emit_ceo_permissions_groups_tsv,
    // c0_3a INITAL_CEO sub-tables.
    emit_ceo_initial_datas_tsv, emit_ceo_initial_data_active_ceos_tsv,
    emit_ceo_initial_data_active_spawners_tsv, emit_ceo_initial_data_equipments_tsv,
    emit_ceo_initial_data_triggers_tsv,
    emit_ceo_initial_data_stages_tsv, emit_ceo_initial_data_to_stages_tsv,
    emit_ceo_initial_data_scripted_permissions_tsv,
};

/// Sections we've wired editable widgets for. Used to badge the
/// sidebar so users can discover where editing is available. The
/// 3 excluded sections (c0_1c, c0_27, c0_45) have no TSV-editable
/// parent-row columns — their editable fields live in junction TSVs
/// whose widgets would need junction-row insert/update/delete UX
/// rather than per-cell edits (future work).
const EDITABLE_SECTIONS: &[u8] = &[
    0x13, 0x15, 0x20, 0x22, 0x24,
    0x2a, 0x2e, 0x32, 0x36, 0x38,
    0x3a, 0x41, 0x43, 0x48,
];

/// Sections whose `apply_*_merge` writes TSV cells or whose junctions
/// are propagated through the override-map workaround. Take-B
/// resolutions for sections NOT in this list are accepted in state
/// but produce no change in the saved .ccd (the encoder will still
/// use A's TSV values).
///
/// Junction-aware apply is wired for c0_24 (both junctions), c0_43
/// (refs), and c0_45 (value, positional). For c0_27 (entire row =
/// junctions only) and c0_2a (anti_ceos / set_bonuses junctions),
/// the "order rule unknown" problem prevents TSV-only propagation —
/// instead, [`build_merge_overrides`] passes B's already-decoded
/// junction lists to `tsv_to_ccd_with_overrides`, bypassing the
/// synthesizer's TSV validation for those rows. The only excluded
/// section is c0_1c (PERMISSIONS), which has no TSV-editable column
/// at all (truly opaque).
const MERGE_APPLY_SECTIONS: &[u8] = &[
    0x13, 0x15, 0x20, 0x22, 0x24,
    0x27, 0x2a, 0x2e, 0x32, 0x36, 0x38,
    0x3a, 0x41, 0x43, 0x45, 0x48,
];

/// Display name for each POPULATE section's `table_idx`. These are the
/// `*_TABLE_POPULATE` marker names from the .ccd's section-marker pool
/// (see `properorder.txt`). Returns the raw `c0_NN` hex form as a
/// fallback for any unknown index — none of the 17 known sections hit
/// that branch in practice.
fn marker_name_for(table_idx: u8) -> String {
    match table_idx {
        0x13 => "CEO_CATEGORY_TABLE_POPULATE".into(),
        0x15 => "CEO_TEMPLATE_MANAGER_TABLE_POPULATE".into(),
        0x1c => "PERMISSIONS_TABLE_POPULATE".into(),
        0x20 => "CEO_EQUIPMENT_MANAGER_TABLE_POPULATE".into(),
        0x22 => "CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_POPULATE".into(),
        0x24 => "EQUIPPED_SET_BONUS_TABLE_POPULATE".into(),
        0x27 => "CEO_GROUP_TABLE_POPULATE".into(),
        0x2a => "CEO_TABLE_POPULATE".into(),
        0x2e => "SPAWNER_TABLE_POPULATE".into(),
        0x32 => "CEO_THRESHOLD_TABLE_POPULATE".into(),
        0x36 => "CEO_NODE_TABLE_POPULATE".into(),
        0x38 => "SCRIPTED_PERMISSIONS_TABLE_POPULATE".into(),
        0x3a => "INITAL_CEO_TABLE_POPULATE".into(),
        0x41 => "TRIGGER_TARGET_TABLE_POPULATE".into(),
        0x43 => "TRIGGER_TABLE_POPULATE".into(),
        0x45 => "EFFECTS_LIST_TABLE_POPULATE".into(),
        0x48 => "RARITY_TABLE_POPULATE".into(),
        other => format!("c0_{other:02x}"),
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_title("ccd_editor"),
        ..Default::default()
    };
    eframe::run_native(
        "ccd_editor",
        options,
        Box::new(|_cc| Box::<App>::default()),
    )
}

#[derive(Default)]
struct App {
    loaded: Option<LoadedCcd>,
    /// Optional second file. When set, the central panel switches to
    /// merge mode (side-by-side diff + per-row + per-field resolution).
    loaded_b: Option<LoadedCcd>,
    /// Optional base file for 3-way merge with auto-resolve. When
    /// loaded, [`run_auto_resolve`] populates `merge_resolutions`
    /// (and `auto_resolved_keys`) with per-row defaults derived from
    /// "which side diverged from base". Apply still consumes
    /// `merge_resolutions` directly.
    loaded_base: Option<LoadedCcd>,
    ceo_db: Option<CeoDb>,
    selected_table_idx: Option<u8>,
    /// Index into `esf_tree.root_node.children[0]` for the
    /// currently-selected top-level record. Lets the sidebar surface
    /// non-POPULATE entries (CREATE sections, MANAGER_LOOKUP_SECTION)
    /// too — `selected_table_idx` only covers the 17 POPULATEs.
    /// When a POPULATE is clicked both indices are set; otherwise
    /// `selected_table_idx` is `None` and the central panel renders
    /// the ESF tree of the selected record.
    selected_tree_idx: Option<usize>,
    /// Per-resolution choice. Keyed by `(table_idx, entity_id,
    /// field_name)`. The reserved field name [`ROW_FIELD`] = `"_row"`
    /// represents the per-row default (the user clicked "take A" or
    /// "take B" at the row level). Other field names override
    /// individual cells; the override wins over the row default in
    /// `take_b_field`.
    merge_resolutions: HashMap<(u8, u32, &'static str), Side>,
    /// Subset of `merge_resolutions` keys whose value was set by
    /// `run_auto_resolve` (not by the user). The apply path doesn't
    /// distinguish — both produce the same .ccd bytes — but the UI
    /// marks auto-resolved cells with `⚡`, and any explicit user
    /// click on such a cell removes it from this set (becoming a
    /// regular user choice that can survive a future re-auto-resolve).
    auto_resolved_keys: std::collections::HashSet<(u8, u32, &'static str)>,
    status: Option<String>,
    /// M6: which view to render in the central panel for the currently
    /// selected section. Typed = per-section structured table (the
    /// long-standing default). EsfTree = generic NodeType walker showing
    /// the raw ESF structure beneath the section. Single global mode —
    /// toggled near the section heading.
    section_view_mode: SectionViewMode,
    /// When true the central panel shows the whole ESF tree from the
    /// root (RPFM-style explorer) instead of the per-section view.
    /// Toolbar toggle. Bypasses section selection.
    show_full_tree: bool,
    /// Top-level view mode. `EditMerge` (default) keeps the existing
    /// sidebar + per-section/merge UI. `Extract` swaps the central
    /// panel for the CCD → TSV extraction tool.
    main_view_mode: MainViewMode,
    /// State for the Extract tab.
    extract: ExtractState,
    /// Edit/Merge search query. Drives three layers:
    /// 1. Sidebar — section-name substring filter (case-insensitive).
    /// 2. Sidebar "Find in rows" — global key-substring matches across
    ///    every POPULATE section, click to jump.
    /// 3. Central panel — typed view filters rows whose key matches.
    search: String,
    /// Cached global-find results. Rebuilt only when `search` changes
    /// or the loaded file changes, since walking 17 POPULATEs on every
    /// frame would be wasteful. `(table_idx, key, child_index)`.
    search_cache: Option<SearchCache>,
}

struct SearchCache {
    query: String,
    /// File-load fingerprint so we invalidate when the file changes.
    file_path: Option<PathBuf>,
    hits: Vec<SearchHit>,
}

#[derive(Debug, Clone)]
struct SearchHit {
    /// POPULATE table_idx (the section the key lives in).
    table_idx: u8,
    /// The matched key string.
    key: String,
    /// Index into `populate_record(name).children` — same index used
    /// by the typed-view row loop, so a click can both jump-to-section
    /// and set the row-level filter.
    child_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum MainViewMode {
    #[default]
    EditMerge,
    Extract,
}

#[derive(Default)]
struct ExtractState {
    /// Output directory for the 39 emitted `<table>/data__.tsv` files.
    out_dir: Option<PathBuf>,
    /// Optional reference `ceo_db/` for row-count + sorted-row comparison.
    /// When unset, status falls back to known-category classification only.
    reference_dir: Option<PathBuf>,
    /// Per-table results from the last extract run.
    results: Vec<ExtractResult>,
}

#[derive(Debug, Clone)]
struct ExtractResult {
    table_name: String,
    /// Path to the emitted TSV (for click-to-open).
    output_path: PathBuf,
    /// Number of data rows emitted (excludes the 2-line header).
    rows_emitted: usize,
    /// Number of data rows in the reference TSV (`None` if no reference dir).
    rows_in_ref: Option<usize>,
    /// Number of sorted rows that matched the reference (auto_id stripped
    /// for junctions). `None` if no reference dir.
    matched_rows: Option<usize>,
    status: ExtractStatus,
    /// `None` on success; populated on emitter failure.
    error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExtractStatus {
    /// 100% sorted-row equality with reference (or both are empty).
    Perfect,
    /// Documented gap < 5%. Reason explains the source.
    NearPerfect(&'static str),
    /// Binary fields match exactly; only display-string columns differ
    /// because the asskit resolves loc-keys at export.
    DisplayDiff(&'static str),
    /// Header-only emit by design (decode deferred / source-data lost).
    HeaderOnly(&'static str),
    /// 0 rows by design (the 3 *_requirements_tables tables).
    Empty,
    /// No reference dir — only the per-table category is known.
    NoReference(&'static str),
    /// Emitter failed.
    Error,
}

impl ExtractStatus {
    fn label(&self) -> &str {
        match self {
            Self::Perfect           => "PERFECT",
            Self::NearPerfect(_)    => "NEAR-PERFECT",
            Self::DisplayDiff(_)    => "DISPLAY-DIFF",
            Self::HeaderOnly(_)     => "HEADER-ONLY",
            Self::Empty             => "EMPTY",
            Self::NoReference(_)    => "?",
            Self::Error             => "ERROR",
        }
    }
    fn color(&self) -> egui::Color32 {
        match self {
            Self::Perfect        => egui::Color32::from_rgb(60, 180, 80),
            Self::NearPerfect(_) => egui::Color32::from_rgb(200, 200, 60),
            Self::DisplayDiff(_) => egui::Color32::from_rgb(100, 180, 220),
            Self::HeaderOnly(_)  => egui::Color32::from_rgb(180, 140, 80),
            Self::Empty          => egui::Color32::from_rgb(140, 140, 140),
            Self::NoReference(_) => egui::Color32::from_rgb(160, 160, 160),
            Self::Error          => egui::Color32::from_rgb(220, 80, 80),
        }
    }
    fn detail(&self) -> &'static str {
        match self {
            Self::Perfect           => "all sorted rows match reference",
            Self::NearPerfect(r)    => r,
            Self::DisplayDiff(r)    => r,
            Self::HeaderOnly(r)     => r,
            Self::Empty             => "0 rows in reference by design",
            Self::NoReference(r)    => r,
            Self::Error             => "emitter failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SectionViewMode {
    #[default]
    Typed,
    EsfTree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side { A, B }

/// Special field name in `App.merge_resolutions` that represents the
/// per-row default. Per-field overrides use the field's actual name
/// and take precedence over this row-level fallback.
const ROW_FIELD: &str = "_row";

struct LoadedCcd {
    path: PathBuf,
    bytes: Vec<u8>,
    parsed: Ccd,
}

/// In-memory editable view of the source TSV directory. TSVs are
/// lazy-loaded on first access by the section's render function. Edits
/// are kept in memory; `save_ccd` stages them into a temp dir before
/// invoking `tsv_to_ccd`, so the user's ceo_db files on disk are never
/// mutated by edits — only by an explicit Save.
struct CeoDb {
    dir: PathBuf,
    tsvs: HashMap<String, Tsv>,
    dirty: bool,
}

struct Tsv {
    /// Header line 1: tab-separated column names.
    header_line1: String,
    /// Header line 2: `#<table_name>;0;ceo_db/<table_name>/data__` plus trailing tabs.
    header_line2: String,
    /// Data rows, each tab-split.
    rows: Vec<Vec<String>>,
}

impl CeoDb {
    fn load_tsv(&mut self, table_name: &str) -> Result<&mut Tsv, String> {
        if !self.tsvs.contains_key(table_name) {
            let path = self.dir.join(table_name).join("data__.tsv");
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("read {}: {e}", path.display()))?;
            let tsv = parse_tsv(&text)
                .map_err(|e| format!("parse {}: {e}", path.display()))?;
            self.tsvs.insert(table_name.to_string(), tsv);
        }
        Ok(self.tsvs.get_mut(table_name).unwrap())
    }
}

fn parse_tsv(text: &str) -> Result<Tsv, String> {
    let mut lines = text.lines();
    let h1 = lines.next().ok_or("empty file")?.to_string();
    let h2 = lines.next().ok_or("missing line 2")?.to_string();
    let rows = lines
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').map(|s| s.to_string()).collect::<Vec<_>>())
        .collect();
    Ok(Tsv { header_line1: h1, header_line2: h2, rows })
}

fn write_tsv(path: &Path, tsv: &Tsv) -> std::io::Result<()> {
    let mut out = String::new();
    out.push_str(&tsv.header_line1);
    out.push('\n');
    out.push_str(&tsv.header_line2);
    out.push('\n');
    for row in &tsv.rows {
        out.push_str(&row.join("\t"));
        out.push('\n');
    }
    std::fs::write(path, out)
}

impl App {
    fn open_ccd_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Total War CEO data (*.ccd)", &["ccd"])
            .pick_file()
        else { return };
        self.load_ccd(path);
    }

    fn load_ccd(&mut self, path: PathBuf) {
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => { self.status = Some(format!("Read error: {e}")); return; }
        };
        let parsed = match parse_bytes(&bytes) {
            Ok(p) => p,
            Err(e) => { self.status = Some(format!("Parse error: {e}")); return; }
        };
        self.status = Some(format!(
            "Loaded {} ({} bytes, {} POPULATE sections)",
            path.display(), bytes.len(), parsed.populate_sections.len(),
        ));
        // Default selection: the first POPULATE section (so the
        // typed view shows something useful on open). Tree-idx 18 in
        // the standard CEO_DATA layout (after timestamp + 17 CREATEs).
        self.selected_table_idx = parsed.populate_sections.first().map(|s| s.table_idx);
        self.selected_tree_idx = parsed.populate_sections.first().and_then(|_| {
            if let NodeType::Record(root) = &parsed.esf_tree.root_node {
                let top = root.children.first()?;
                top.iter().position(|n| matches!(n,
                    NodeType::Record(r) if table_idx_for_record_name(&r.name)
                        .is_some_and(|(_, is_create)| !is_create)))
            } else { None }
        });
        self.loaded = Some(LoadedCcd { path, bytes, parsed });
    }

    fn open_second_ccd_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Total War CEO data (*.ccd)", &["ccd"])
            .pick_file()
        else { return };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => { self.status = Some(format!("Read error: {e}")); return; }
        };
        let parsed = match parse_bytes(&bytes) {
            Ok(p) => p,
            Err(e) => { self.status = Some(format!("Parse error: {e}")); return; }
        };
        self.status = Some(format!(
            "Second .ccd loaded ({} bytes) — merge mode active",
            bytes.len(),
        ));
        self.merge_resolutions.clear();
        self.auto_resolved_keys.clear();
        self.loaded_b = Some(LoadedCcd { path, bytes, parsed });
        self.maybe_run_auto_resolve();
    }

    fn open_base_ccd_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Total War CEO data (*.ccd)", &["ccd"])
            .pick_file()
        else { return };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => { self.status = Some(format!("Read error: {e}")); return; }
        };
        let parsed = match parse_bytes(&bytes) {
            Ok(p) => p,
            Err(e) => { self.status = Some(format!("Parse error: {e}")); return; }
        };
        self.status = Some(format!(
            "Base .ccd loaded ({} bytes) — running auto-resolve…",
            bytes.len(),
        ));
        self.loaded_base = Some(LoadedCcd { path, bytes, parsed });
        // Reset both maps before re-running so we don't accumulate
        // stale auto-resolutions from a previous base file.
        self.merge_resolutions.clear();
        self.auto_resolved_keys.clear();
        self.maybe_run_auto_resolve();
    }

    fn maybe_run_auto_resolve(&mut self) {
        let (Some(a), Some(b), Some(base)) =
            (&self.loaded, &self.loaded_b, &self.loaded_base)
        else { return; };
        let before = self.auto_resolved_keys.len();
        run_auto_resolve(
            &a.bytes, &a.parsed,
            &b.bytes, &b.parsed,
            &base.bytes, &base.parsed,
            &mut self.merge_resolutions,
            &mut self.auto_resolved_keys,
        );
        let added = self.auto_resolved_keys.len() - before;
        self.status = Some(format!(
            "3-way merge active — auto-resolved {added} rows; \
             check the merge view for the remaining conflicts.",
        ));
    }

    fn save_merged_dialog(&mut self) {
        let (Some(a), Some(_b), Some(db)) =
            (&self.loaded, &self.loaded_b, &self.ceo_db)
        else {
            self.status = Some("Save Merged needs A.ccd + B.ccd + ceo_db.".into());
            return;
        };
        let default_name = "merged.ccd".to_string();
        let Some(out_path) = rfd::FileDialog::new()
            .add_filter("Total War CEO data (*.ccd)", &["ccd"])
            .set_file_name(&default_name)
            .save_file()
        else { return };
        // For now, only c0_48 RARITY merges are wired. Other sections'
        // resolutions are ignored even if present.
        match save_merged_via_tsv_to_ccd(
            &a.bytes, &self.loaded_b.as_ref().unwrap().bytes,
            &a.parsed, &self.loaded_b.as_ref().unwrap().parsed,
            &db.dir, &db.tsvs, &self.merge_resolutions, &out_path,
        ) {
            Ok(n) => {
                // Count the rows where at least one resolution (row
                // default or field override) is take-B.
                let take_b_eids: std::collections::HashSet<(u8, u32)> = self.merge_resolutions
                    .iter()
                    .filter(|(_, s)| **s == Side::B)
                    .map(|((idx, eid, _), _)| (*idx, *eid))
                    .collect();
                self.status = Some(format!(
                    "Wrote {n} bytes to {} (merge: {} resolved rows)",
                    out_path.display(), take_b_eids.len(),
                ));
            }
            Err(e) => self.status = Some(format!("Save failed: {e}")),
        }
    }

    /// Close A and cascade-clear everything else: B, base, all merge
    /// resolutions, auto-resolved keys, the selected section, and any
    /// pending status from A-specific paths. B/base only make sense
    /// alongside A, so they go too.
    fn close_a(&mut self) {
        self.loaded = None;
        self.loaded_b = None;
        self.loaded_base = None;
        self.merge_resolutions.clear();
        self.auto_resolved_keys.clear();
        self.selected_table_idx = None;
        self.selected_tree_idx = None;
        self.status = Some("Closed all loaded .ccd files.".into());
    }

    /// Close B (and the base, since base requires B for 3-way merge).
    /// Clears merge resolutions because they're keyed against B's
    /// rows. A and ceo_db stay loaded.
    fn close_b(&mut self) {
        self.loaded_b = None;
        self.loaded_base = None;
        self.merge_resolutions.clear();
        self.auto_resolved_keys.clear();
        self.status = Some("Closed second .ccd; merge mode exited.".into());
    }

    /// Close base only. The 2-way merge between A and B keeps working
    /// — base just provides the 3-way auto-resolve heuristic.
    fn close_base(&mut self) {
        self.loaded_base = None;
        self.auto_resolved_keys.clear();
        self.status = Some("Closed base .ccd; 3-way auto-resolve exited.".into());
    }

    fn close_ceo_db(&mut self) {
        let was_dirty = self.ceo_db.as_ref().is_some_and(|db| db.dirty);
        self.ceo_db = None;
        self.status = Some(if was_dirty {
            "Closed ceo_db (in-memory edits discarded).".into()
        } else {
            "Closed ceo_db.".into()
        });
    }

    fn open_ceo_db_dialog(&mut self) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
        // Sanity check: the dir should contain at least one well-known
        // sub-directory.
        let probe = dir.join("ceo_rarities_tables").join("data__.tsv");
        if !probe.exists() {
            self.status = Some(format!(
                "Picked directory doesn't look like ceo_db — missing {}",
                probe.display(),
            ));
            return;
        }
        self.status = Some(format!("ceo_db loaded: {}", dir.display()));
        self.ceo_db = Some(CeoDb { dir, tsvs: HashMap::new(), dirty: false });
    }

    fn save_ccd_dialog(&mut self) {
        let Some(loaded) = &self.loaded else {
            self.status = Some("Open a .ccd first.".into()); return;
        };
        let Some(ceo_db) = &self.ceo_db else {
            self.status = Some("Open a ceo_db first (Save needs TSV source).".into()); return;
        };
        let default_name = loaded.path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "edited.ccd".into());
        let Some(out_path) = rfd::FileDialog::new()
            .add_filter("Total War CEO data (*.ccd)", &["ccd"])
            .set_file_name(&default_name)
            .save_file()
        else { return };

        match save_via_tsv_to_ccd(&loaded.bytes, &ceo_db.dir, &ceo_db.tsvs, &out_path) {
            Ok(written) => {
                self.status = Some(format!(
                    "Wrote {written} bytes to {}", out_path.display(),
                ));
            }
            Err(e) => self.status = Some(format!("Save failed: {e}")),
        }
    }
}

fn save_via_tsv_to_ccd(
    bytes: &[u8],
    ceo_db_dir: &Path,
    edits: &HashMap<String, Tsv>,
    out_path: &Path,
) -> Result<usize, String> {
    let staging = std::env::temp_dir().join("ccd_editor_staging");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("mkdir staging: {e}"))?;

    // Copy every <table>/data__.tsv from ceo_db into staging so
    // tsv_to_ccd can find every TSV it needs (it reads many beyond
    // the ones we've edited). Cheap (total ~tens of MB).
    let entries = std::fs::read_dir(ceo_db_dir)
        .map_err(|e| format!("read_dir {}: {e}", ceo_db_dir.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let src_tsv = entry.path().join("data__.tsv");
        if !src_tsv.is_file() { continue }
        let dst_dir = staging.join(&name);
        std::fs::create_dir_all(&dst_dir).map_err(|e| format!("mkdir: {e}"))?;
        std::fs::copy(&src_tsv, dst_dir.join("data__.tsv"))
            .map_err(|e| format!("copy {}: {e}", src_tsv.display()))?;
    }

    // Overlay in-memory edits.
    for (table_name, tsv) in edits {
        let dst_dir = staging.join(table_name);
        std::fs::create_dir_all(&dst_dir).map_err(|e| format!("mkdir: {e}"))?;
        write_tsv(&dst_dir.join("data__.tsv"), tsv)
            .map_err(|e| format!("write edited {table_name}: {e}"))?;
    }

    let new_bytes = tsv_to_ccd(bytes, &staging)
        .map_err(|e| format!("tsv_to_ccd: {e}"))?;
    std::fs::write(out_path, &new_bytes)
        .map_err(|e| format!("write {}: {e}", out_path.display()))?;
    Ok(new_bytes.len())
}

/// Save a merged .ccd. Same staging pattern as `save_via_tsv_to_ccd`
/// but applies merge resolutions on top of the existing in-memory
/// edits. Currently wires c0_48 RARITY only — for resolved rows where
/// the user picked `Side::B`, overlays B's `rarity_value` onto the
/// staged TSV before running the encoder. Other sections' resolutions
/// are accepted in the map but not yet applied (they'll need
/// per-section "apply resolutions to TSV" logic, mirroring rarity).
fn save_merged_via_tsv_to_ccd(
    a_bytes: &[u8],
    b_bytes: &[u8],
    a_parsed: &Ccd,
    b_parsed: &Ccd,
    ceo_db_dir: &Path,
    edits: &HashMap<String, Tsv>,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
    out_path: &Path,
) -> Result<usize, String> {
    let staging = std::env::temp_dir().join("ccd_editor_merge_staging");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("mkdir staging: {e}"))?;

    // Copy ceo_db tree into staging.
    let entries = std::fs::read_dir(ceo_db_dir)
        .map_err(|e| format!("read_dir {}: {e}", ceo_db_dir.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let src_tsv = entry.path().join("data__.tsv");
        if !src_tsv.is_file() { continue }
        let dst_dir = staging.join(&name);
        std::fs::create_dir_all(&dst_dir).map_err(|e| format!("mkdir: {e}"))?;
        std::fs::copy(&src_tsv, dst_dir.join("data__.tsv"))
            .map_err(|e| format!("copy {}: {e}", src_tsv.display()))?;
    }

    // Overlay user's in-memory edits (from edit-mode work).
    for (table_name, tsv) in edits {
        let dst_dir = staging.join(table_name);
        std::fs::create_dir_all(&dst_dir).map_err(|e| format!("mkdir: {e}"))?;
        write_tsv(&dst_dir.join("data__.tsv"), tsv)
            .map_err(|e| format!("write edited {table_name}: {e}"))?;
    }

    // Apply merge resolutions per section. Each apply_*_merge mirrors
    // the corresponding synthesize_*_rows function's TSV-column writes.
    apply_rarity_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_category_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_spawner_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_template_manager_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_equipment_manager_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_equipment_category_manager_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_equipped_set_bonus_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_ceo_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_threshold_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_node_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_scripted_permissions_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_initial_data_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_trigger_target_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_trigger_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    // Junction-aware appliers — operate on TSVs whose rows are
    // joined into a parent section's payload.
    apply_trigger_junction_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_effect_list_junction_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;
    apply_set_bonus_junction_merge(&staging, b_bytes, a_parsed, b_parsed, resolutions)?;

    // c0_27 (whole row = junctions only) and c0_2a junctions ride the
    // override-map path instead of TSV apply, because we can't compute
    // junction order from data for added/removed entries — see
    // synthesize_ceo_group_rows / synthesize_ceo_rows.
    let overrides = build_merge_overrides(b_bytes, b_parsed, resolutions)?;

    let new_bytes = tsv_to_ccd_with_overrides(a_bytes, &staging, &overrides)
        .map_err(|e| format!("tsv_to_ccd: {e}"))?;
    std::fs::write(out_path, &new_bytes)
        .map_err(|e| format!("write {}: {e}", out_path.display()))?;
    Ok(new_bytes.len())
}

/// Build a [`MergeOverrides`] payload from B's already-decoded c0_27
/// and c0_2a sections for any row where the user resolved a junction
/// take-B (either via row default or explicit `ceos`/`spawners`/
/// `anti_ceos`/`set_bonuses` field choice). The override hands B's
/// junction list straight to the synthesizer, bypassing the
/// TSV-vs-reference cardinality checks that would otherwise refuse
/// any add/remove.
fn build_merge_overrides(
    b_bytes: &[u8],
    b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<MergeOverrides, String> {
    let mut out = MergeOverrides::default();

    if let Some(_b_sec) = b_parsed.populate_by_table_idx(0x27) {
        let b_rows = decode_ceo_group_populate_tree(b_parsed, b_bytes)
            .map_err(|e| format!("decode B c0_27: {e}"))?;
        let eids = junction_take_b_eids(resolutions, 0x27, &["ceos", "spawners"]);
        for eid in eids {
            let br = b_rows.iter().find(|r| r.entity_id == eid)
                .ok_or_else(|| format!("eid {eid} missing from B's c0_27"))?;
            out.ceo_group_junctions.insert(eid, CeoGroupJunctions {
                ceos: br.ceos.clone(),
                spawners: br.spawners.clone(),
            });
        }
    }

    if let Some(_b_sec) = b_parsed.populate_by_table_idx(0x2a) {
        let b_rows = decode_ceo_populate_tree(b_parsed, b_bytes)
            .map_err(|e| format!("decode B c0_2a: {e}"))?;
        let eids = junction_take_b_eids(resolutions, 0x2a, &["anti_ceos", "set_bonuses"]);
        for eid in eids {
            let br = b_rows.iter().find(|r| r.entity_id == eid)
                .ok_or_else(|| format!("eid {eid} missing from B's c0_2a"))?;
            out.ceo_junctions.insert(eid, CeoJunctions {
                anti_ceos: br.anti_ceos.clone(),
                set_bonuses: br.set_bonuses.clone(),
            });
        }
    }

    Ok(out)
}

/// Eids in `table_idx` where either the row default OR any of
/// `junction_fields` resolved to Side::B. Used by override-map
/// build to decide which rows hand their junctions to B.
fn junction_take_b_eids(
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
    table_idx: u8,
    junction_fields: &[&str],
) -> Vec<u32> {
    let mut set: std::collections::HashSet<u32> = std::collections::HashSet::new();
    for ((idx, eid, field), side) in resolutions {
        if *idx != table_idx || *side != Side::B { continue; }
        if *field == ROW_FIELD || junction_fields.contains(field) {
            set.insert(*eid);
        }
    }
    let mut v: Vec<u32> = set.into_iter().collect();
    v.sort();
    v
}

fn apply_rarity_merge(
    staging: &Path,
    b_bytes: &[u8],
    a_parsed: &Ccd,
    b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x48);
    if take_b.is_empty() { return Ok(()); }
    let _b_section = b_parsed.populate_by_table_idx(0x48)
        .ok_or("B has no c0_48 section")?;
    let b_rows = decode_ceo_rarity_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_48: {e}"))?;
    let tsv_path = staging.join("ceo_rarities_tables").join("data__.tsv");
    let text = std::fs::read_to_string(&tsv_path)
        .map_err(|e| format!("read {}: {e}", tsv_path.display()))?;
    let mut tsv = parse_tsv(&text).map_err(|e| format!("parse staged rarities: {e}"))?;
    for eid in take_b {
        // Resolve eid → TSV row number via A's c0_12 CREATE
        // (entity_ids match by the merge-mode assumption).
        let val = a_parsed.tsv_row_for(0x12, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_12 CREATE"))?;
        let b_row = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_48"))?;
        if take_b_field(resolutions, 0x48, eid, "rarity_value") {
            tsv.rows[(val - 1) as usize][1] = b_row.rarity_value.to_string();
        }
    }
    write_tsv(&tsv_path, &tsv).map_err(|e| format!("write merged rarities: {e}"))?;
    Ok(())
}

fn apply_category_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x13);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x13).ok_or("B has no c0_13")?;
    let b_rows = decode_ceo_category_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_13: {e}"))?;
    let tsv_path = staging.join("ceo_categories_tables").join("data__.tsv");
    let text = std::fs::read_to_string(&tsv_path)
        .map_err(|e| format!("read {}: {e}", tsv_path.display()))?;
    let mut tsv = parse_tsv(&text).map_err(|e| format!("parse staged categories: {e}"))?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x02, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_02 CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_13"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x13, eid, "is_hidden") {
            row[3] = if br.is_hidden { "true" } else { "false" }.into();
        }
        if take_b_field(resolutions, 0x13, eid, "event_feed_category") {
            row[4] = br.event_feed_category.as_tsv_str().into();
        }
    }
    write_tsv(&tsv_path, &tsv).map_err(|e| format!("write merged categories: {e}"))?;
    Ok(())
}

fn apply_spawner_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x2e);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x2e).ok_or("B has no c0_2e")?;
    let b_rows = decode_ceo_spawner_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_2e: {e}"))?;
    let tsv_path = staging.join("ceo_spawners_tables").join("data__.tsv");
    let text = std::fs::read_to_string(&tsv_path)
        .map_err(|e| format!("read {}: {e}", tsv_path.display()))?;
    let mut tsv = parse_tsv(&text).map_err(|e| format!("parse staged spawners: {e}"))?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x0a, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_0a CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_2e"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        // Edit-mode parity: only spawn_threshold is wired.
        if take_b_field(resolutions, 0x2e, eid, "spawn_threshold") {
            row[3] = br.spawn_threshold.to_string();
        }
    }
    write_tsv(&tsv_path, &tsv).map_err(|e| format!("write merged spawners: {e}"))?;
    Ok(())
}

// ---- shared apply helpers --------------------------------------------------

/// Collect entity_ids for `table_idx` where ANY resolution
/// (per-row default OR per-field override) is take-B. Used as the
/// "rows to maybe touch" candidate set in each apply_*_merge.
fn take_b_eids(
    resolutions: &HashMap<(u8, u32, &'static str), Side>, table_idx: u8,
) -> Vec<u32> {
    let mut set: std::collections::HashSet<u32> = std::collections::HashSet::new();
    for ((idx, eid, _), side) in resolutions {
        if *idx == table_idx && *side == Side::B { set.insert(*eid); }
    }
    let mut v: Vec<u32> = set.into_iter().collect();
    v.sort();
    v
}

/// Per-field resolution lookup. Returns `true` iff the user wants
/// B's value for this field, considering both the explicit per-field
/// override (if any) and the per-row default ([`ROW_FIELD`]).
fn take_b_field(
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
    table_idx: u8, eid: u32, field: &'static str,
) -> bool {
    if let Some(s) = resolutions.get(&(table_idx, eid, field)) {
        return *s == Side::B;
    }
    matches!(resolutions.get(&(table_idx, eid, ROW_FIELD)), Some(Side::B))
}

/// Build a `(entity_id → TSV key)` map for an FK target table by
/// reading the target TSV from the staging dir.
fn fk_index_from_staging(
    staging: &Path, parsed: &Ccd, create_idx: u8, table_name: &str,
) -> Result<HashMap<u32, String>, String> {
    let path = staging.join(table_name).join("data__.tsv");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    let tsv = parse_tsv(&text).map_err(|e| format!("parse {table_name}: {e}"))?;
    let create = parsed.create_by_table_idx(create_idx)
        .ok_or_else(|| format!("no c0_{create_idx:02x} CREATE"))?;
    let mut out = HashMap::new();
    for r in &create.records {
        if let Some(row) = tsv.rows.get((r.val - 1) as usize) {
            out.insert(r.entity_id, row[0].clone());
        }
    }
    Ok(out)
}

fn bool_str(v: bool) -> String { if v { "true" } else { "false" }.into() }
fn loc_str(t: ccd_reverse::TargetLocation) -> String { t.as_tsv_str().into() }

/// Load + parse a TSV from staging. Returns owned `Tsv`.
fn load_staged_tsv(staging: &Path, table_name: &str) -> Result<Tsv, String> {
    let path = staging.join(table_name).join("data__.tsv");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    parse_tsv(&text).map_err(|e| format!("parse {table_name}: {e}"))
}

fn save_staged_tsv(staging: &Path, table_name: &str, tsv: &Tsv) -> Result<(), String> {
    let path = staging.join(table_name).join("data__.tsv");
    write_tsv(&path, tsv).map_err(|e| format!("write merged {table_name}: {e}"))
}

// ---- per-section apply ---------------------------------------------------

fn apply_template_manager_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x15);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x15).ok_or("B has no c0_15")?;
    let b_rows = decode_ceo_template_manager_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_15: {e}"))?;
    let mut tsv = load_staged_tsv(staging, "ceo_template_managers_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x03, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_03 CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_15"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x15, eid, "behviour") {
            row[1] = tm_name(br.behviour).into();
        }
    }
    save_staged_tsv(staging, "ceo_template_managers_tables", &tsv)
}

fn apply_equipment_manager_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x20);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x20).ok_or("B has no c0_20")?;
    let b_rows = decode_ceo_equipment_manager_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_20: {e}"))?;
    let mut tsv = load_staged_tsv(staging, "ceo_equipment_managers_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x05, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_05 CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_20"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        // c0_20 uses the _equipment enum strings, not _ceo_manager.
        if take_b_field(resolutions, 0x20, eid, "exists_in_location") {
            row[1] = match br.exists_in_location {
                ccd_reverse::TargetLocation::Character => "character_equipment".into(),
                ccd_reverse::TargetLocation::Faction   => "faction_equipment".into(),
            };
        }
    }
    save_staged_tsv(staging, "ceo_equipment_managers_tables", &tsv)
}

fn apply_equipment_category_manager_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x22);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x22).ok_or("B has no c0_22")?;
    let b_rows = decode_ceo_equipment_category_manager_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_22: {e}"))?;
    let cat_keys = fk_index_from_staging(staging, a_parsed, 0x02, "ceo_categories_tables")?;
    let mut tsv = load_staged_tsv(staging, "ceo_equipment_category_managers_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x06, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_06 CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_22"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x22, eid, "category") {
            row[1] = cat_keys.get(&br.category_entity_id)
                .ok_or_else(|| format!("c0_22 eid {eid}: category {} not in cat_keys",
                    br.category_entity_id))?
                .clone();
        }
        if take_b_field(resolutions, 0x22, eid, "min_slots") {
            row[2] = br.min_slots.to_string();
        }
        if take_b_field(resolutions, 0x22, eid, "max_slots") {
            row[3] = br.max_slots.to_string();
        }
        if take_b_field(resolutions, 0x22, eid, "slots_can_be_empty") {
            row[4] = bool_str(br.slots_can_be_empty);
        }
        if take_b_field(resolutions, 0x22, eid, "slots_allow_equipped_inactive_ceos") {
            row[5] = bool_str(br.slots_allow_equipped_inactive_ceos);
        }
        if take_b_field(resolutions, 0x22, eid, "slot_ceos_are_permanent_once_equipped") {
            row[6] = bool_str(br.slot_ceos_are_permanent_once_equipped);
        }
        if take_b_field(resolutions, 0x22, eid, "slot_ceos_are_selectable") {
            row[7] = bool_str(br.slot_ceos_are_selectable);
        }
        // location_mask → 3 TSV columns. Treated as a single
        // field; can't take A's first bit + B's second bit
        // independently because the mask folds them.
        if take_b_field(resolutions, 0x22, eid, "location_mask") {
            let mut locs = Vec::new();
            if br.location_mask & 0b01 != 0 { locs.push("character_ceo_manager"); }
            if br.location_mask & 0b10 != 0 { locs.push("faction_ceo_manager"); }
            while locs.len() < 3 { locs.push(""); }
            row[8]  = locs[0].into();
            row[9]  = locs[1].into();
            row[10] = locs[2].into();
        }
    }
    save_staged_tsv(staging, "ceo_equipment_category_managers_tables", &tsv)
}

fn apply_equipped_set_bonus_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x24);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x24).ok_or("B has no c0_24")?;
    let b_rows = decode_ceo_equipped_set_bonus_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_24: {e}"))?;
    let mut tsv = load_staged_tsv(staging, "ceo_equipped_set_bonuses_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x07, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_07 CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_24"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x24, eid, "location") {
            row[1] = br.location.as_tsv_str().into();
        }
        if take_b_field(resolutions, 0x24, eid, "sort_order") {
            row[5] = br.sort_order.to_string();
        }
        // ceos_in_set + effect_bundles junctions are propagated by
        // apply_set_bonus_junction_merge.
    }
    save_staged_tsv(staging, "ceo_equipped_set_bonuses_tables", &tsv)
}

fn apply_ceo_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x2a);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x2a).ok_or("B has no c0_2a")?;
    let b_rows = decode_ceo_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_2a: {e}"))?;
    let cat_keys    = fk_index_from_staging(staging, a_parsed, 0x02, "ceo_categories_tables")?;
    let rarity_keys = fk_index_from_staging(staging, a_parsed, 0x12, "ceo_rarities_tables")?;
    let mut tsv = load_staged_tsv(staging, "ceos_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x09, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_09 CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_2a"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        // TSV columns per synthesize_ceo_rows: 1, 2, 5, 6, 8, 10, 11,
        // 12, 13, 14, 15, 16, 17 are TSV-driven (synthesize verifies
        // cols 3=priority and 7=provides_perms are TSV constants).
        if take_b_field(resolutions, 0x2a, eid, "exists_in_location") {
            row[1] = loc_str(br.exists_in_location);
        }
        if take_b_field(resolutions, 0x2a, eid, "category") {
            row[2] = cat_keys.get(&br.category_entity_id)
                .ok_or_else(|| format!("c0_2a eid {eid}: category {} not in cat_keys",
                    br.category_entity_id))?
                .clone();
        }
        if take_b_field(resolutions, 0x2a, eid, "point_change_per_turn_if_inactive") {
            row[5] = br.point_change_per_turn_if_inactive.to_string();
        }
        if take_b_field(resolutions, 0x2a, eid, "point_change_per_turn_while_active") {
            row[6] = br.point_change_per_turn_while_active.to_string();
        }
        if take_b_field(resolutions, 0x2a, eid, "can_be_looted_post_battle") {
            row[8] = bool_str(br.can_be_looted_post_battle);
        }
        if take_b_field(resolutions, 0x2a, eid, "can_be_traded_in_diplomacy") {
            row[10] = bool_str(br.can_be_traded_in_diplomacy);
        }
        if take_b_field(resolutions, 0x2a, eid, "can_be_stolen") {
            row[11] = bool_str(br.can_be_stolen);
        }
        if take_b_field(resolutions, 0x2a, eid, "rarity") {
            row[12] = rarity_keys.get(&br.rarity_entity_id)
                .ok_or_else(|| format!("c0_2a eid {eid}: rarity {} not in rarity_keys",
                    br.rarity_entity_id))?
                .clone();
        }
        if take_b_field(resolutions, 0x2a, eid, "can_be_unequipped") {
            row[13] = bool_str(br.can_be_unequipped);
        }
        if take_b_field(resolutions, 0x2a, eid, "can_be_transferred_if_equipped") {
            row[14] = bool_str(br.can_be_transferred_if_equipped);
        }
        if take_b_field(resolutions, 0x2a, eid, "cannot_reequip_until_next_round_if_unequipped") {
            row[15] = bool_str(br.cannot_reequip_until_next_round_if_unequipped);
        }
        if take_b_field(resolutions, 0x2a, eid, "equipped_in_location") {
            // c0_2a's equipped_in_location uses character_equipment /
            // faction_equipment (not _ceo_manager) — distinct from
            // exists_in_location.
            row[16] = match br.equipped_in_location {
                ccd_reverse::TargetLocation::Character => "character_equipment".into(),
                ccd_reverse::TargetLocation::Faction   => "faction_equipment".into(),
            };
        }
        if take_b_field(resolutions, 0x2a, eid, "point_change_per_turn_while_equipped") {
            row[17] = br.point_change_per_turn_while_equipped.to_string();
        }
        // anti_ceos, set_bonuses, can_equip_requirements junctions not
        // applied here.
    }
    save_staged_tsv(staging, "ceos_tables", &tsv)
}

fn apply_threshold_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x32);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x32).ok_or("B has no c0_32")?;
    let b_rows = decode_ceo_threshold_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_32: {e}"))?;
    let ceo_keys = fk_index_from_staging(staging, a_parsed, 0x09, "ceos_tables")?;
    let mut tsv = load_staged_tsv(staging, "ceo_thresholds_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x0b, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_0b CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_32"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x32, eid, "ceo") {
            row[1] = ceo_keys.get(&br.ceo_entity_id)
                .ok_or_else(|| format!("c0_32 eid {eid}: ceo {} not in ceo_keys",
                    br.ceo_entity_id))?
                .clone();
        }
        if take_b_field(resolutions, 0x32, eid, "point_threshold_to_activate") {
            row[2] = br.point_threshold_to_activate.to_string();
        }
        if take_b_field(resolutions, 0x32, eid, "point_threshold_to_destroy") {
            row[3] = br.point_threshold_to_destroy.to_string();
        }
        if take_b_field(resolutions, 0x32, eid, "starting_points") {
            row[4] = br.starting_points.to_string();
        }
        if take_b_field(resolutions, 0x32, eid, "max_points") {
            row[5] = br.max_points.to_string();
        }
        if take_b_field(resolutions, 0x32, eid, "resets_to_starting_points_when_deactivated") {
            row[6] = bool_str(br.resets_to_starting_points_when_deactivated);
        }
    }
    save_staged_tsv(staging, "ceo_thresholds_tables", &tsv)
}

fn apply_node_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x36);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x36).ok_or("B has no c0_36")?;
    let b_rows = decode_ceo_node_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_36: {e}"))?;
    let effect_list_keys = fk_index_from_staging(staging, a_parsed, 0x11, "ceo_effect_lists_tables")?;
    let mut tsv = load_staged_tsv(staging, "ceo_nodes_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x0c, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_0c CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_36"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x36, eid, "ceo_effect_list") {
            // ceo_effect_list: StringSlot u16 IS the c0_11 entity_id,
            // with CEO_NODE_EMPTY (0x2a37) meaning empty.
            row[1] = if br.effect_list == ccd_reverse::StringSlot::CEO_NODE_EMPTY {
                String::new()
            } else {
                effect_list_keys.get(&(br.effect_list.0 as u32))
                    .ok_or_else(|| format!("c0_36 eid {eid}: effect_list slot {} not in effect_list_keys",
                        br.effect_list.0))?
                    .clone()
            };
        }
        if take_b_field(resolutions, 0x36, eid, "point_change_per_turn_if_active") {
            row[2] = br.point_change_per_turn_if_active.to_string();
        }
    }
    save_staged_tsv(staging, "ceo_nodes_tables", &tsv)
}

fn apply_scripted_permissions_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x38);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x38).ok_or("B has no c0_38")?;
    let b_rows = decode_ceo_scripted_permissions_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_38: {e}"))?;
    let mut tsv = load_staged_tsv(staging, "ceo_scripted_permissions_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x0d, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_0d CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_38"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x38, eid, "exists_in_location") {
            row[1] = loc_str(br.exists_in_location);
        }
    }
    save_staged_tsv(staging, "ceo_scripted_permissions_tables", &tsv)
}

fn apply_initial_data_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x3a);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x3a).ok_or("B has no c0_3a")?;
    let b_rows = decode_ceo_initial_data_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_3a: {e}"))?;
    let mut tsv = load_staged_tsv(staging, "ceo_initial_datas_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x0e, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_0e CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_3a"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x3a, eid, "template_manager") {
            row[1] = tm_name(br.template_manager).into();
        }
    }
    save_staged_tsv(staging, "ceo_initial_datas_tables", &tsv)
}

fn apply_trigger_target_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x41);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x41).ok_or("B has no c0_41")?;
    let b_rows = decode_ceo_trigger_target_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_41: {e}"))?;
    let ceo_keys   = fk_index_from_staging(staging, a_parsed, 0x09, "ceos_tables")?;
    let group_keys = fk_index_from_staging(staging, a_parsed, 0x08, "ceo_groups_tables")?;
    let mut tsv = load_staged_tsv(staging, "ceo_trigger_targets_tables")?;
    const EMPTY_FK: u32 = ccd_reverse::CeoTriggerTargetRow::EMPTY_FK;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x0f, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_0f CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_41"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x41, eid, "trigger_behaviour") {
            row[1] = ccd_reverse::CeoTriggerTargetRow::trigger_behaviour_str(br.trigger_behaviour)
                .ok_or_else(|| format!("c0_41 eid {eid}: unknown behaviour byte {}",
                    br.trigger_behaviour))?
                .into();
        }
        if take_b_field(resolutions, 0x41, eid, "target_individual_ceo") {
            row[2] = if br.target_individual_ceo_entity_id == EMPTY_FK {
                String::new()
            } else {
                ceo_keys.get(&br.target_individual_ceo_entity_id)
                    .ok_or_else(|| format!("c0_41 eid {eid}: ceo {} not in ceo_keys",
                        br.target_individual_ceo_entity_id))?
                    .clone()
            };
        }
        if take_b_field(resolutions, 0x41, eid, "target_group") {
            row[3] = if br.target_group_entity_id == EMPTY_FK {
                String::new()
            } else {
                group_keys.get(&br.target_group_entity_id)
                    .ok_or_else(|| format!("c0_41 eid {eid}: group {} not in group_keys",
                        br.target_group_entity_id))?
                    .clone()
            };
        }
        if take_b_field(resolutions, 0x41, eid, "num_to_target") {
            row[4] = br.num_to_target.to_string();
        }
        if take_b_field(resolutions, 0x41, eid, "min_points_applied") {
            row[5] = br.min_points_applied.to_string();
        }
        if take_b_field(resolutions, 0x41, eid, "max_points_applied") {
            row[6] = br.max_points_applied.to_string();
        }
    }
    save_staged_tsv(staging, "ceo_trigger_targets_tables", &tsv)
}

fn apply_trigger_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b = take_b_eids(resolutions, 0x43);
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x43).ok_or("B has no c0_43")?;
    let b_rows = decode_ceo_trigger_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_43: {e}"))?;
    let mut tsv = load_staged_tsv(staging, "ceo_triggers_tables")?;
    for eid in take_b {
        let val = a_parsed.tsv_row_for(0x10, eid)
            .ok_or_else(|| format!("eid {eid} not in c0_10 CREATE"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_43"))?;
        let row = &mut tsv.rows[(val - 1) as usize];
        if take_b_field(resolutions, 0x43, eid, "target_location") {
            row[1] = loc_str(br.target_location);
        }
        // refs list is propagated by apply_trigger_junction_merge.
    }
    save_staged_tsv(staging, "ceo_triggers_tables", &tsv)
}

// ---- junction-aware applies ------------------------------------------------
//
// These mutate the junction TSV directly (rather than the parent
// section's TSV). For each take-B parent, the apply removes A's
// existing junction rows for that parent and inserts new rows derived
// from B's decoded view. Within-parent order matches what the
// section's synthesizer expects:
//   * c0_43: priority-sorted ASC; we write priority=0 for all new
//     rows so the encoder's stable sort preserves our insertion order
//     (which equals B's binary order).
//   * c0_45: positional bootstrap; we only update existing rows'
//     value column (no row add/remove — bails if A and B disagree
//     on count, because slot mapping is unknown).
//   * c0_24: synthesizer reads directly from the junction TSVs; new
//     rows can be inserted in B's binary order without further care.

fn apply_trigger_junction_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b: Vec<u32> = take_b_eids(resolutions, 0x43).into_iter()
        .filter(|eid| take_b_field(resolutions, 0x43, *eid, "refs"))
        .collect();
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x43).ok_or("B has no c0_43")?;
    let b_rows = decode_ceo_trigger_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_43: {e}"))?;
    let trigger_keys = fk_index_from_staging(staging, a_parsed, 0x10, "ceo_triggers_tables")?;
    let target_keys  = fk_index_from_staging(staging, a_parsed, 0x0f, "ceo_trigger_targets_tables")?;
    let mut junction = load_staged_tsv(staging, "ceo_trigger_to_trigger_targets_tables")?;

    // Compute the set of parent trigger keys we're replacing.
    let take_b_keys: std::collections::HashSet<String> = take_b.iter()
        .filter_map(|e| trigger_keys.get(e).cloned()).collect();
    junction.rows.retain(|r| !take_b_keys.contains(&r[1]));
    let mut next_auto_id: i64 = junction.rows.iter()
        .filter_map(|r| r[0].parse::<i64>().ok())
        .max().unwrap_or(0) + 1;
    for eid in &take_b {
        let trigger_key = trigger_keys.get(eid)
            .ok_or_else(|| format!("c0_43 eid {eid}: trigger key missing"))?;
        let br = b_rows.iter().find(|r| r.entity_id == *eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_43"))?;
        for ref_eid in &br.refs {
            let target_key = target_keys.get(ref_eid)
                .ok_or_else(|| format!("c0_43 eid {eid}: trigger_target {ref_eid} missing"))?;
            junction.rows.push(vec![
                next_auto_id.to_string(),
                trigger_key.clone(),
                target_key.clone(),
                "0".into(),  // process_order_priority — stable sort keeps insertion order
            ]);
            next_auto_id += 1;
        }
    }
    save_staged_tsv(staging, "ceo_trigger_to_trigger_targets_tables", &junction)
}

fn apply_effect_list_junction_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b: Vec<u32> = take_b_eids(resolutions, 0x45).into_iter()
        .filter(|eid| take_b_field(resolutions, 0x45, *eid, "effects"))
        .collect();
    if take_b.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x45).ok_or("B has no c0_45")?;
    let b_rows = decode_ceo_effect_list_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_45: {e}"))?;
    let parent_keys = fk_index_from_staging(staging, a_parsed, 0x11, "ceo_effect_lists_tables")?;
    let mut junction = load_staged_tsv(staging, "ceo_effect_list_to_effects_tables")?;

    for eid in take_b {
        let parent_key = parent_keys.get(&eid)
            .ok_or_else(|| format!("c0_45 eid {eid}: parent key missing"))?;
        let br = b_rows.iter().find(|r| r.entity_id == eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_45"))?;
        let indices: Vec<usize> = junction.rows.iter().enumerate()
            .filter(|(_, r)| &r[1] == parent_key)
            .map(|(i, _)| i).collect();
        if indices.len() != br.effects.len() {
            return Err(format!(
                "c0_45 eid {eid} (parent `{parent_key}`): A's TSV has {} junction rows, \
                 B has {} effects — can't apply (slot mapping unknown, need same count)",
                indices.len(), br.effects.len(),
            ));
        }
        for (junction_idx, b_eff) in indices.iter().zip(&br.effects) {
            // value is TSV column 3.
            junction.rows[*junction_idx][3] = format_f32_for_tsv(b_eff.value);
        }
    }
    save_staged_tsv(staging, "ceo_effect_list_to_effects_tables", &junction)
}

/// Match the asskit TSV's f32 formatting (4-decimal-place fixed width)
/// for round-trip-friendly values. Synthesizer accepts any parsable
/// f32 string, but matching the canonical format avoids visual TSV diffs.
fn format_f32_for_tsv(v: f32) -> String {
    format!("{v:.4}")
}

fn apply_set_bonus_junction_merge(
    staging: &Path, b_bytes: &[u8], a_parsed: &Ccd, b_parsed: &Ccd,
    resolutions: &HashMap<(u8, u32, &'static str), Side>,
) -> Result<(), String> {
    let take_b_ceos: Vec<u32> = take_b_eids(resolutions, 0x24).into_iter()
        .filter(|eid| take_b_field(resolutions, 0x24, *eid, "ceos_in_set"))
        .collect();
    let take_b_bundles: Vec<u32> = take_b_eids(resolutions, 0x24).into_iter()
        .filter(|eid| take_b_field(resolutions, 0x24, *eid, "effect_bundles"))
        .collect();
    if take_b_ceos.is_empty() && take_b_bundles.is_empty() { return Ok(()); }
    let _b_sec = b_parsed.populate_by_table_idx(0x24).ok_or("B has no c0_24")?;
    let b_rows = decode_ceo_equipped_set_bonus_populate_tree(b_parsed, b_bytes)
        .map_err(|e| format!("decode B c0_24: {e}"))?;
    let bonus_keys = fk_index_from_staging(staging, a_parsed, 0x07, "ceo_equipped_set_bonuses_tables")?;
    let ceo_keys = fk_index_from_staging(staging, a_parsed, 0x09, "ceos_tables")?;
    let effect_list_keys = fk_index_from_staging(staging, a_parsed, 0x11, "ceo_effect_lists_tables")?;

    let take_b_ceos_keys: std::collections::HashSet<String> = take_b_ceos.iter()
        .filter_map(|e| bonus_keys.get(e).cloned()).collect();
    let take_b_bundles_keys: std::collections::HashSet<String> = take_b_bundles.iter()
        .filter_map(|e| bonus_keys.get(e).cloned()).collect();

    // Junction 1: ceo_equipped_set_bonus_ceos_tables (auto_id, equipped_set_bonus, ceo_in_set).
    let mut ceos_junction = load_staged_tsv(staging, "ceo_equipped_set_bonus_ceos_tables")?;
    ceos_junction.rows.retain(|r| !take_b_ceos_keys.contains(&r[1]));
    let mut next_auto_id: i64 = ceos_junction.rows.iter()
        .filter_map(|r| r[0].parse::<i64>().ok())
        .max().unwrap_or(0) + 1;
    for eid in &take_b_ceos {
        let bonus_key = bonus_keys.get(eid)
            .ok_or_else(|| format!("c0_24 eid {eid}: bonus key missing"))?;
        let br = b_rows.iter().find(|r| r.entity_id == *eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_24"))?;
        for ceo_eid in &br.ceos_in_set {
            let ceo_key = ceo_keys.get(ceo_eid)
                .ok_or_else(|| format!("c0_24 eid {eid}: ceo_in_set {ceo_eid} missing"))?;
            ceos_junction.rows.push(vec![
                next_auto_id.to_string(),
                bonus_key.clone(),
                ceo_key.clone(),
            ]);
            next_auto_id += 1;
        }
    }
    save_staged_tsv(staging, "ceo_equipped_set_bonus_ceos_tables", &ceos_junction)?;

    // Junction 2: ceo_equipped_set_bonus_effect_bundles_tables
    // (equipped_set_bonus, num_ceos_equipped, ceo_effect_list). No auto_id.
    let mut bundles_junction = load_staged_tsv(staging, "ceo_equipped_set_bonus_effect_bundles_tables")?;
    bundles_junction.rows.retain(|r| !take_b_bundles_keys.contains(&r[0]));
    for eid in &take_b_bundles {
        let bonus_key = bonus_keys.get(eid)
            .ok_or_else(|| format!("c0_24 eid {eid}: bonus key missing"))?;
        let br = b_rows.iter().find(|r| r.entity_id == *eid)
            .ok_or_else(|| format!("eid {eid} missing from B's c0_24"))?;
        for bundle in &br.effect_bundles {
            let effect_key = effect_list_keys.get(&bundle.effect_list_entity_id)
                .ok_or_else(|| format!("c0_24 eid {eid}: effect_list {} missing",
                    bundle.effect_list_entity_id))?;
            bundles_junction.rows.push(vec![
                bonus_key.clone(),
                bundle.num_ceos_equipped.to_string(),
                effect_key.clone(),
            ]);
        }
    }
    save_staged_tsv(staging, "ceo_equipped_set_bonus_effect_bundles_tables", &bundles_junction)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.main_view_mode, MainViewMode::EditMerge, "Edit / Merge");
                ui.selectable_value(&mut self.main_view_mode, MainViewMode::Extract, "Extract → TSV");
                ui.separator();
                if ui.button("Open .ccd…").clicked() { self.open_ccd_dialog(); }
                let can_open_b = self.loaded.is_some();
                if ui.add_enabled(can_open_b, egui::Button::new("Open second .ccd…")).clicked() {
                    self.open_second_ccd_dialog();
                }
                let can_open_base = self.loaded.is_some() && self.loaded_b.is_some();
                if ui.add_enabled(can_open_base, egui::Button::new("Open base .ccd (3-way)…")).clicked() {
                    self.open_base_ccd_dialog();
                }
                if ui.button("Open ceo_db…").clicked() { self.open_ceo_db_dialog(); }
                let can_save = self.loaded.is_some() && self.ceo_db.is_some();
                if ui.add_enabled(can_save, egui::Button::new("Save .ccd As…")).clicked() {
                    self.save_ccd_dialog();
                }
                let can_save_merged = can_save && self.loaded_b.is_some();
                if ui.add_enabled(can_save_merged, egui::Button::new("Save Merged…")).clicked() {
                    self.save_merged_dialog();
                }
                ui.separator();
                ui.checkbox(&mut self.show_full_tree, "Tree explorer")
                    .on_hover_text("Show the full ESF tree from CEO_DATA root, RPFM-style");
                ui.separator();
                let mut close_a = false;
                let mut close_b = false;
                let mut close_base = false;
                let mut close_db = false;
                if let Some(loaded) = &self.loaded {
                    ui.monospace(format!("A: {}", loaded.path.display()));
                    if ui.small_button("✕").on_hover_text("Close A (also closes B / base / merge state)").clicked() {
                        close_a = true;
                    }
                }
                if let Some(b) = &self.loaded_b {
                    ui.separator();
                    ui.monospace(format!("B: {}", b.path.display()));
                    if ui.small_button("✕").on_hover_text("Close B (also closes base / merge state)").clicked() {
                        close_b = true;
                    }
                }
                if let Some(base) = &self.loaded_base {
                    ui.separator();
                    ui.monospace(format!("base: {}", base.path.display()));
                    if ui.small_button("✕").on_hover_text("Close base (exits 3-way auto-resolve)").clicked() {
                        close_base = true;
                    }
                    let auto_n = self.auto_resolved_keys.len();
                    ui.colored_label(egui::Color32::LIGHT_GREEN,
                        format!("⚡ {auto_n} auto-resolved"));
                }
                if let Some(db) = &self.ceo_db {
                    ui.separator();
                    ui.monospace(format!("ceo_db: {}", db.dir.display()));
                    if ui.small_button("✕").on_hover_text("Close ceo_db (in-memory edits discarded)").clicked() {
                        close_db = true;
                    }
                    if db.dirty {
                        ui.colored_label(egui::Color32::YELLOW, "● edits pending");
                    }
                }
                // Defer closes until after the borrow on `self.*` ends.
                if close_a    { self.close_a(); }
                if close_b    { self.close_b(); }
                if close_base { self.close_base(); }
                if close_db   { self.close_ceo_db(); }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(self.status.as_deref().unwrap_or("Ready."));
        });

        egui::SidePanel::left("sections")
            .min_width(280.0)
            .show(ctx, |ui| {
                ui.heading("Sections");
                ui.horizontal(|ui| {
                    ui.label("🔍");
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("filter sections + find rows…")
                            .desired_width(190.0),
                    );
                    if !self.search.is_empty()
                        && ui.small_button("✕").on_hover_text("Clear search").clicked()
                    {
                        self.search.clear();
                        self.search_cache = None;
                        // Force redraw with cleared filter.
                        let _ = r;
                    }
                });
                ui.separator();
                if let Some(loaded) = &self.loaded {
                    let search_lower = self.search.to_lowercase();
                    let has_search = !self.search.is_empty();
                    // Rebuild the global-find cache on demand. Cheap
                    // walk over POPULATE.children, capped at 200 hits.
                    if has_search {
                        let needs_rebuild = match &self.search_cache {
                            Some(c) => c.query != self.search
                                || c.file_path.as_deref() != Some(loaded.path.as_path()),
                            None => true,
                        };
                        if needs_rebuild {
                            self.search_cache = Some(SearchCache {
                                query: self.search.clone(),
                                file_path: Some(loaded.path.clone()),
                                hits: collect_search_hits(&loaded.parsed, &search_lower, 200),
                            });
                        }
                    }
                    // List every top-level ESF record (matches
                    // properorder.txt exactly): CEO_DATA_TIMESTAMP, 17
                    // *_TABLE_CREATE, 17 *_TABLE_POPULATE, 2
                    // MANAGER_LOOKUP_SECTION. The 17 POPULATEs route to
                    // their typed view; everything else routes to the
                    // ESF tree view of that record.
                    let top = match &loaded.parsed.esf_tree.root_node {
                        NodeType::Record(r) => r.children.first(),
                        _ => None,
                    };
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let Some(top) = top else {
                            ui.label("(empty ESF root)");
                            return;
                        };
                        for (tree_idx, child) in top.iter().enumerate() {
                            let rec = match child {
                                NodeType::Record(r) => r,
                                _ => continue,
                            };
                            // Apply sidebar section-name filter.
                            if has_search && !rec.name.to_lowercase().contains(&search_lower) {
                                continue;
                            }
                            // Derive a POPULATE table_idx (if any) for
                            // editable-badge + conflict-count display.
                            let pop_idx = table_idx_for_record_name(&rec.name)
                                .and_then(|(idx, is_create)| if is_create { None } else { Some(idx) });
                            let editable = pop_idx
                                .map(|idx| EDITABLE_SECTIONS.contains(&idx))
                                .unwrap_or(false);
                            let conflicts = pop_idx.and_then(|idx| self.loaded_b.as_ref()
                                .map(|b| count_section_conflicts(
                                    idx,
                                    &loaded.bytes, &loaded.parsed,
                                    &b.bytes, &b.parsed,
                                )));
                            let conflict_label = match conflicts {
                                None => "".to_string(),
                                Some(0) => "   (=)".to_string(),
                                Some(n) => format!("   ⚠ {n} differ"),
                            };
                            let total_children: usize = rec.children.iter().map(|g| g.len()).sum();
                            // Show MLS entries with a v3 suffix so the
                            // two are distinguishable; everything else
                            // gets a row count derived from group count.
                            let row_count = if rec.record_flags.contains(
                                ccd_reverse::esf::types::RecordNodeFlags::HAS_NESTED_BLOCKS
                            ) {
                                rec.children.len()
                            } else {
                                total_children
                            };
                            let label = format!(
                                "{}{}   {} rows{}",
                                if editable { "✎ " } else { "   " },
                                rec.name, row_count, conflict_label,
                            );
                            let selected = self.selected_tree_idx == Some(tree_idx);
                            if ui.selectable_label(selected, label).clicked() {
                                self.selected_tree_idx = Some(tree_idx);
                                self.selected_table_idx = pop_idx;
                            }
                        }

                        // Global find — list every (section, key) hit
                        // across all POPULATE sections. Clicking jumps
                        // to that section; the row filter at the
                        // central panel then narrows down further.
                        if has_search {
                            ui.separator();
                            let cache = self.search_cache.as_ref();
                            let hit_count = cache.map(|c| c.hits.len()).unwrap_or(0);
                            let label = if hit_count >= 200 {
                                format!("Find in rows  (200+ hits — refine)")
                            } else {
                                format!("Find in rows  ({hit_count} hits)")
                            };
                            ui.collapsing(label, |ui| {
                                let Some(cache) = cache else { return; };
                                if cache.hits.is_empty() {
                                    ui.label("(no matches)");
                                    return;
                                }
                                let mut jump_to: Option<(u8, usize)> = None;
                                for hit in &cache.hits {
                                    let section_name = marker_name_for(hit.table_idx);
                                    let short_section = section_name
                                        .strip_suffix("_TABLE_POPULATE")
                                        .unwrap_or(&section_name);
                                    let line = format!("{}: {}", short_section, hit.key);
                                    if ui.link(line)
                                        .on_hover_text("Jump to this section + select this row")
                                        .clicked()
                                    {
                                        jump_to = Some((hit.table_idx, hit.child_index));
                                    }
                                }
                                if let Some((tidx, _ch)) = jump_to {
                                    self.selected_table_idx = Some(tidx);
                                    // Pick the matching tree_idx for this POPULATE.
                                    if let NodeType::Record(root) = &loaded.parsed.esf_tree.root_node {
                                        if let Some(top) = root.children.first() {
                                            for (i, c) in top.iter().enumerate() {
                                                if let NodeType::Record(r) = c {
                                                    let pi = table_idx_for_record_name(&r.name)
                                                        .and_then(|(idx, is_create)| if is_create { None } else { Some(idx) });
                                                    if pi == Some(tidx) {
                                                        self.selected_tree_idx = Some(i);
                                                        break;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    });
                } else {
                    ui.label("(no file loaded)");
                }
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.main_view_mode == MainViewMode::Extract {
                render_extract_panel(ui, self);
                return;
            }
            let Some(loaded) = &self.loaded else {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() / 3.0);
                    ui.heading("Open a .ccd to begin.");
                    ui.label("(use Open ceo_db… for editing; Open second .ccd… for merge)");
                });
                return;
            };
            if self.show_full_tree {
                let filter_lower = if self.search.is_empty() { None } else { Some(self.search.to_lowercase()) };
                render_full_esf_tree(ui, &loaded.parsed, filter_lower.as_deref());
                return;
            }
            // If user clicked a non-POPULATE entry in the sidebar
            // (CREATE / MANAGER_LOOKUP / CEO_DATA_TIMESTAMP), there's
            // no typed renderer for those — show the ESF subtree of
            // that record instead.
            let pop_idx = self.selected_table_idx;
            if pop_idx.is_none() {
                if let Some(tree_idx) = self.selected_tree_idx {
                    if let NodeType::Record(root) = &loaded.parsed.esf_tree.root_node {
                        if let Some(top) = root.children.first() {
                            if let Some(NodeType::Record(rec)) = top.get(tree_idx) {
                                ui.horizontal(|ui| {
                                    ui.heading(&rec.name);
                                    ui.colored_label(egui::Color32::LIGHT_GRAY,
                                        format!("v{} {:?}  groups={} body_size={}",
                                            rec.version, rec.record_flags,
                                            rec.children.len(), rec.body_size));
                                });
                                ui.separator();
                                let filter_lower = if self.search.is_empty() { None } else { Some(self.search.to_lowercase()) };
                                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                                    render_esf_record(ui, "", rec, filter_lower.as_deref());
                                });
                                return;
                            }
                        }
                    }
                }
                ui.label("Pick a section from the left panel.");
                return;
            }
            let idx = pop_idx.unwrap();
            let Some(section) = loaded.parsed.populate_by_table_idx(idx) else {
                ui.label(format!("Section {} not in this file.", marker_name_for(idx)));
                return;
            };
            if let Some(b) = &self.loaded_b {
                render_section_merge(
                    ui, &loaded.bytes, &loaded.parsed, &b.bytes, &b.parsed,
                    section, &mut self.merge_resolutions,
                    &mut self.auto_resolved_keys,
                );
            } else {
                render_section(ui, &loaded.bytes, &loaded.parsed, section,
                    self.ceo_db.as_mut(), &mut self.section_view_mode,
                    &self.search);
            }
        });
    }
}

// ---- 3-way auto-resolve ----------------------------------------------------

/// Per-section, per-row auto-resolve. For each entity_id present in
/// both A and B (and in base), if `a == b` skip; otherwise check
/// whether `base` matches one side — if so, auto-take the *other*
/// (diverged) side. If both A and B diverged from base differently,
/// it's a real conflict and we leave the user to resolve manually.
fn auto_resolve_section_rows<R: PartialEq, F: Fn(&R) -> u32>(
    table_idx: u8,
    a_rows: &[R], b_rows: &[R], base_rows: &[R],
    eid_fn: F,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    for ar in a_rows {
        let eid = eid_fn(ar);
        let Some(br) = b_rows.iter().find(|r| eid_fn(r) == eid) else { continue };
        if br == ar { continue; }  // no conflict
        let Some(base_row) = base_rows.iter().find(|r| eid_fn(r) == eid) else { continue };
        let key = (table_idx, eid, ROW_FIELD);
        // Skip if the user already explicitly set this row.
        if user.contains_key(&key) && !auto.contains(&key) { continue; }
        if base_row == ar {
            // A matches base → B diverged → auto-take B.
            user.insert(key, Side::B);
            auto.insert(key);
        } else if base_row == br {
            // B matches base → A diverged → auto-take A.
            user.insert(key, Side::A);
            auto.insert(key);
        }
        // else: both A and B diverged from base differently → real conflict.
    }
}

/// Eagerly run row-level + per-field auto-resolve for every section.
/// Called when the third (base) file is loaded or when any of A/B
/// is reloaded after base.
fn run_auto_resolve(
    a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd,
    base_bytes: &[u8], base_parsed: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    // M5b: decoders take `(parsed, bytes)` directly — no per-call
    // ESF re-parse. The `populate_by_table_idx` check is preserved
    // as an "is this section present?" gate before decoding.
    macro_rules! resolve_rows {
        ($idx:expr, $decode:ident) => {{
            if a_parsed.populate_by_table_idx($idx).is_some()
                && b_parsed.populate_by_table_idx($idx).is_some()
                && base_parsed.populate_by_table_idx($idx).is_some()
            {
                if let (Ok(a_rows), Ok(b_rows), Ok(base_rows)) = (
                    $decode(a_parsed, a_bytes),
                    $decode(b_parsed, b_bytes),
                    $decode(base_parsed, base_bytes),
                ) {
                    auto_resolve_section_rows($idx, &a_rows, &b_rows, &base_rows,
                        |r| r.entity_id, user, auto);
                }
            }
        }};
    }
    resolve_rows!(0x13, decode_ceo_category_populate_tree);
    resolve_rows!(0x15, decode_ceo_template_manager_populate_tree);
    resolve_rows!(0x1c, decode_ceo_permissions_populate_tree);
    resolve_rows!(0x20, decode_ceo_equipment_manager_populate_tree);
    resolve_rows!(0x22, decode_ceo_equipment_category_manager_populate_tree);
    resolve_rows!(0x24, decode_ceo_equipped_set_bonus_populate_tree);
    resolve_rows!(0x27, decode_ceo_group_populate_tree);
    resolve_rows!(0x2a, decode_ceo_populate_tree);
    resolve_rows!(0x2e, decode_ceo_spawner_populate_tree);
    resolve_rows!(0x32, decode_ceo_threshold_populate_tree);
    resolve_rows!(0x36, decode_ceo_node_populate_tree);
    resolve_rows!(0x38, decode_ceo_scripted_permissions_populate_tree);
    resolve_rows!(0x3a, decode_ceo_initial_data_populate_tree);
    resolve_rows!(0x41, decode_ceo_trigger_target_populate_tree);
    resolve_rows!(0x43, decode_ceo_trigger_populate_tree);
    resolve_rows!(0x45, decode_ceo_effect_list_populate_tree);
    resolve_rows!(0x48, decode_ceo_rarity_populate_tree);

    // Per-field auto-resolve. Each section's *_fields fn walks per
    // (eid, field) and applies the same "base matches one side →
    // take the other" rule at the field level. Per-field entries
    // win over row defaults in `take_b_field`, so this gives a
    // strictly finer-grained merge than row-level alone.
    auto_resolve_category_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_template_manager_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_equipment_manager_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_equipment_category_manager_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_equipped_set_bonus_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_ceo_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_spawner_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_threshold_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_node_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_scripted_permissions_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_initial_data_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_trigger_target_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_trigger_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    auto_resolve_rarity_fields(a_bytes, a_parsed, b_bytes, b_parsed, base_bytes, base_parsed, user, auto);
    // Sections c0_1c/c0_27/c0_45/c0_24's junctions don't get per-field
    // auto-resolve here either: c0_1c has no TSV-editable fields,
    // and the others' editable fields are junction-based (not
    // per-row scalar columns). Row-level auto-resolve already
    // handles those.
}

/// Per-field auto-resolve helper: skip if `a == b` for this field;
/// otherwise, if base agrees with one side, write the diverged side
/// into resolutions with this field's name and mark in auto_keys.
fn auto_field<T: PartialEq>(
    table_idx: u8, eid: u32, field: &'static str,
    a: T, b: T, base: T,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    if a == b { return; }
    let key = (table_idx, eid, field);
    // Don't overwrite explicit user choices.
    if user.contains_key(&key) && !auto.contains(&key) { return; }
    if base == a {
        user.insert(key, Side::B);
        auto.insert(key);
    } else if base == b {
        user.insert(key, Side::A);
        auto.insert(key);
    }
}

/// Decode A/B/base for a section idx; emit early if any fails.
/// Pairs each decoded row up by entity_id and invokes `compare_fn`
/// for each (eid, &a_row, &b_row, &base_row) where all three exist.
fn walk_three_way<R, F>(
    idx: u8,
    a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd,
    base_bytes: &[u8], base_parsed: &Ccd,
    decode: impl Fn(&Ccd, &[u8]) -> anyhow::Result<Vec<R>>,
    eid_fn: impl Fn(&R) -> u32,
    mut compare_fn: F,
)
where F: FnMut(u32, &R, &R, &R) {
    if a_parsed.populate_by_table_idx(idx).is_none()
        || b_parsed.populate_by_table_idx(idx).is_none()
        || base_parsed.populate_by_table_idx(idx).is_none()
    { return; }
    let (Ok(a_rows), Ok(b_rows), Ok(base_rows)) = (
        decode(a_parsed, a_bytes),
        decode(b_parsed, b_bytes),
        decode(base_parsed, base_bytes),
    ) else { return };
    for ar in &a_rows {
        let id = eid_fn(ar);
        let Some(br) = b_rows.iter().find(|r| eid_fn(r) == id) else { continue };
        let Some(base_r) = base_rows.iter().find(|r| eid_fn(r) == id) else { continue };
        compare_fn(id, ar, br, base_r);
    }
}

// ---- per-section per-field auto-resolve ------------------------------------

fn auto_resolve_category_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x13, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_category_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x13, eid, "is_hidden", a.is_hidden, b.is_hidden, base.is_hidden, user, auto);
            auto_field(0x13, eid, "event_feed_category",
                a.event_feed_category, b.event_feed_category, base.event_feed_category, user, auto);
        });
}

fn auto_resolve_template_manager_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x15, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_template_manager_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x15, eid, "behviour", a.behviour, b.behviour, base.behviour, user, auto);
        });
}

fn auto_resolve_equipment_manager_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x20, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_equipment_manager_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x20, eid, "exists_in_location",
                a.exists_in_location, b.exists_in_location, base.exists_in_location, user, auto);
        });
}

fn auto_resolve_equipment_category_manager_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x22, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_equipment_category_manager_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x22, eid, "category",
                a.category_entity_id, b.category_entity_id, base.category_entity_id, user, auto);
            auto_field(0x22, eid, "min_slots", a.min_slots, b.min_slots, base.min_slots, user, auto);
            auto_field(0x22, eid, "max_slots", a.max_slots, b.max_slots, base.max_slots, user, auto);
            auto_field(0x22, eid, "slots_can_be_empty",
                a.slots_can_be_empty, b.slots_can_be_empty, base.slots_can_be_empty, user, auto);
            auto_field(0x22, eid, "slots_allow_equipped_inactive_ceos",
                a.slots_allow_equipped_inactive_ceos, b.slots_allow_equipped_inactive_ceos,
                base.slots_allow_equipped_inactive_ceos, user, auto);
            auto_field(0x22, eid, "slot_ceos_are_permanent_once_equipped",
                a.slot_ceos_are_permanent_once_equipped, b.slot_ceos_are_permanent_once_equipped,
                base.slot_ceos_are_permanent_once_equipped, user, auto);
            auto_field(0x22, eid, "slot_ceos_are_selectable",
                a.slot_ceos_are_selectable, b.slot_ceos_are_selectable,
                base.slot_ceos_are_selectable, user, auto);
            auto_field(0x22, eid, "location_mask",
                a.location_mask, b.location_mask, base.location_mask, user, auto);
        });
}

fn auto_resolve_equipped_set_bonus_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x24, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_equipped_set_bonus_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x24, eid, "location", a.location, b.location, base.location, user, auto);
            auto_field(0x24, eid, "sort_order", a.sort_order, b.sort_order, base.sort_order, user, auto);
            auto_field(0x24, eid, "ceos_in_set",
                a.ceos_in_set.clone(), b.ceos_in_set.clone(), base.ceos_in_set.clone(), user, auto);
            auto_field(0x24, eid, "effect_bundles",
                a.effect_bundles.clone(), b.effect_bundles.clone(), base.effect_bundles.clone(), user, auto);
        });
}

fn auto_resolve_ceo_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x2a, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x2a, eid, "exists_in_location",
                a.exists_in_location, b.exists_in_location, base.exists_in_location, user, auto);
            auto_field(0x2a, eid, "category",
                a.category_entity_id, b.category_entity_id, base.category_entity_id, user, auto);
            auto_field(0x2a, eid, "rarity",
                a.rarity_entity_id, b.rarity_entity_id, base.rarity_entity_id, user, auto);
            auto_field(0x2a, eid, "point_change_per_turn_if_inactive",
                a.point_change_per_turn_if_inactive, b.point_change_per_turn_if_inactive,
                base.point_change_per_turn_if_inactive, user, auto);
            auto_field(0x2a, eid, "point_change_per_turn_while_active",
                a.point_change_per_turn_while_active, b.point_change_per_turn_while_active,
                base.point_change_per_turn_while_active, user, auto);
            auto_field(0x2a, eid, "point_change_per_turn_while_equipped",
                a.point_change_per_turn_while_equipped, b.point_change_per_turn_while_equipped,
                base.point_change_per_turn_while_equipped, user, auto);
            auto_field(0x2a, eid, "can_be_looted_post_battle",
                a.can_be_looted_post_battle, b.can_be_looted_post_battle,
                base.can_be_looted_post_battle, user, auto);
            auto_field(0x2a, eid, "can_be_traded_in_diplomacy",
                a.can_be_traded_in_diplomacy, b.can_be_traded_in_diplomacy,
                base.can_be_traded_in_diplomacy, user, auto);
            auto_field(0x2a, eid, "can_be_stolen",
                a.can_be_stolen, b.can_be_stolen, base.can_be_stolen, user, auto);
            auto_field(0x2a, eid, "can_be_unequipped",
                a.can_be_unequipped, b.can_be_unequipped, base.can_be_unequipped, user, auto);
            auto_field(0x2a, eid, "can_be_transferred_if_equipped",
                a.can_be_transferred_if_equipped, b.can_be_transferred_if_equipped,
                base.can_be_transferred_if_equipped, user, auto);
            auto_field(0x2a, eid, "cannot_reequip_until_next_round_if_unequipped",
                a.cannot_reequip_until_next_round_if_unequipped,
                b.cannot_reequip_until_next_round_if_unequipped,
                base.cannot_reequip_until_next_round_if_unequipped, user, auto);
            auto_field(0x2a, eid, "equipped_in_location",
                a.equipped_in_location, b.equipped_in_location, base.equipped_in_location, user, auto);
        });
}

fn auto_resolve_spawner_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x2e, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_spawner_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x2e, eid, "exists_in_location",
                a.exists_in_location, b.exists_in_location, base.exists_in_location, user, auto);
            auto_field(0x2e, eid, "spawn_threshold",
                a.spawn_threshold, b.spawn_threshold, base.spawn_threshold, user, auto);
            auto_field(0x2e, eid, "max_points",
                a.max_points, b.max_points, base.max_points, user, auto);
        });
}

fn auto_resolve_threshold_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x32, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_threshold_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x32, eid, "ceo",
                a.ceo_entity_id, b.ceo_entity_id, base.ceo_entity_id, user, auto);
            auto_field(0x32, eid, "point_threshold_to_activate",
                a.point_threshold_to_activate, b.point_threshold_to_activate,
                base.point_threshold_to_activate, user, auto);
            auto_field(0x32, eid, "point_threshold_to_destroy",
                a.point_threshold_to_destroy, b.point_threshold_to_destroy,
                base.point_threshold_to_destroy, user, auto);
            auto_field(0x32, eid, "starting_points",
                a.starting_points, b.starting_points, base.starting_points, user, auto);
            auto_field(0x32, eid, "max_points",
                a.max_points, b.max_points, base.max_points, user, auto);
            auto_field(0x32, eid, "resets_to_starting_points_when_deactivated",
                a.resets_to_starting_points_when_deactivated,
                b.resets_to_starting_points_when_deactivated,
                base.resets_to_starting_points_when_deactivated, user, auto);
        });
}

fn auto_resolve_node_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x36, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_node_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x36, eid, "ceo_effect_list",
                a.effect_list, b.effect_list, base.effect_list, user, auto);
            auto_field(0x36, eid, "point_change_per_turn_if_active",
                a.point_change_per_turn_if_active, b.point_change_per_turn_if_active,
                base.point_change_per_turn_if_active, user, auto);
        });
}

fn auto_resolve_scripted_permissions_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x38, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_scripted_permissions_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x38, eid, "exists_in_location",
                a.exists_in_location, b.exists_in_location, base.exists_in_location, user, auto);
        });
}

fn auto_resolve_initial_data_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x3a, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_initial_data_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x3a, eid, "template_manager",
                a.template_manager, b.template_manager, base.template_manager, user, auto);
        });
}

fn auto_resolve_trigger_target_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x41, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_trigger_target_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x41, eid, "trigger_behaviour",
                a.trigger_behaviour, b.trigger_behaviour, base.trigger_behaviour, user, auto);
            auto_field(0x41, eid, "target_individual_ceo",
                a.target_individual_ceo_entity_id, b.target_individual_ceo_entity_id,
                base.target_individual_ceo_entity_id, user, auto);
            auto_field(0x41, eid, "target_group",
                a.target_group_entity_id, b.target_group_entity_id,
                base.target_group_entity_id, user, auto);
            auto_field(0x41, eid, "num_to_target",
                a.num_to_target, b.num_to_target, base.num_to_target, user, auto);
            auto_field(0x41, eid, "min_points_applied",
                a.min_points_applied, b.min_points_applied, base.min_points_applied, user, auto);
            auto_field(0x41, eid, "max_points_applied",
                a.max_points_applied, b.max_points_applied, base.max_points_applied, user, auto);
        });
}

fn auto_resolve_trigger_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x43, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_trigger_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x43, eid, "target_location",
                a.target_location, b.target_location, base.target_location, user, auto);
            auto_field(0x43, eid, "refs",
                a.refs.clone(), b.refs.clone(), base.refs.clone(), user, auto);
        });
}

fn auto_resolve_rarity_fields(
    ab: &[u8], ap: &Ccd, bb: &[u8], bp: &Ccd, base_b: &[u8], base_p: &Ccd,
    user: &mut HashMap<(u8, u32, &'static str), Side>,
    auto: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    walk_three_way(0x48, ab, ap, bb, bp, base_b, base_p,
        decode_ceo_rarity_populate_tree, |r| r.entity_id,
        |eid, a, b, base| {
            auto_field(0x48, eid, "rarity_value",
                a.rarity_value, b.rarity_value, base.rarity_value, user, auto);
            auto_field(0x48, eid, "rarity_name",
                a.rarity_name, b.rarity_name, base.rarity_name, user, auto);
        });
}

// ---- merge-mode helpers ----------------------------------------------------

/// Count rows in section `idx` that differ between A and B by typed
/// equality on the decoded `Row` struct. Used in the sidebar to
/// surface conflict counts. Fast: one decode per side then a linear
/// walk by entity_id.
fn count_section_conflicts(
    idx: u8,
    a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd,
) -> usize {
    // M5b: tree-based decoders take `(parsed, bytes)` directly,
    // reusing the already-parsed `Ccd` instead of re-parsing.
    macro_rules! count {
        ($decode:ident) => {{
            if a_parsed.populate_by_table_idx(idx).is_none()
                || b_parsed.populate_by_table_idx(idx).is_none() { return 0; }
            let (Ok(a_rows), Ok(b_rows)) = ($decode(a_parsed, a_bytes), $decode(b_parsed, b_bytes))
            else { return 0 };
            count_diff(&a_rows, &b_rows, |r| r.entity_id)
        }};
    }
    match idx {
        0x13 => count!(decode_ceo_category_populate_tree),
        0x15 => count!(decode_ceo_template_manager_populate_tree),
        0x1c => count!(decode_ceo_permissions_populate_tree),
        0x20 => count!(decode_ceo_equipment_manager_populate_tree),
        0x22 => count!(decode_ceo_equipment_category_manager_populate_tree),
        0x24 => count!(decode_ceo_equipped_set_bonus_populate_tree),
        0x27 => count!(decode_ceo_group_populate_tree),
        0x2a => count!(decode_ceo_populate_tree),
        0x2e => count!(decode_ceo_spawner_populate_tree),
        0x32 => count!(decode_ceo_threshold_populate_tree),
        0x36 => count!(decode_ceo_node_populate_tree),
        0x38 => count!(decode_ceo_scripted_permissions_populate_tree),
        0x3a => count!(decode_ceo_initial_data_populate_tree),
        0x41 => count!(decode_ceo_trigger_target_populate_tree),
        0x43 => count!(decode_ceo_trigger_populate_tree),
        0x45 => count!(decode_ceo_effect_list_populate_tree),
        0x48 => count!(decode_ceo_rarity_populate_tree),
        _ => 0,
    }
}

fn count_diff<R: PartialEq, F: Fn(&R) -> u32>(a: &[R], b: &[R], eid: F) -> usize {
    let mut n = 0;
    for ar in a {
        match b.iter().find(|br| eid(br) == eid(ar)) {
            Some(br) if br == ar => {}
            Some(_) => n += 1,
            None => n += 1,
        }
    }
    for br in b {
        if !a.iter().any(|ar| eid(ar) == eid(br)) { n += 1; }
    }
    n
}

fn render_section_merge(
    ui: &mut egui::Ui,
    a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd,
    section: &PopulateSection,
    resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let idx = section.table_idx;
    let apply_wired = MERGE_APPLY_SECTIONS.contains(&idx);
    ui.horizontal(|ui| {
        ui.heading(format!("{}   merge view", marker_name_for(idx)));
        ui.colored_label(egui::Color32::LIGHT_BLUE, "merge mode");
        if !apply_wired {
            ui.colored_label(egui::Color32::YELLOW,
                "⚠ take-B accepted in UI but Save Merged won't propagate yet");
        }
    });
    ui.separator();

    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        match idx {
            0x13 => render_category_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x15 => render_template_manager_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x1c => render_permissions_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x20 => render_equipment_manager_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x22 => render_equipment_category_manager_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x24 => render_equipped_set_bonus_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x27 => render_group_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x2a => render_ceo_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x2e => render_spawner_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x32 => render_threshold_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x36 => render_node_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x38 => render_scripted_permissions_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x3a => render_initial_data_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x41 => render_trigger_target_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x43 => render_trigger_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x45 => render_effect_list_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            0x48 => render_rarity_merge(ui, a_bytes, a_parsed, b_bytes, b_parsed, resolutions, auto_keys),
            other => { ui.label(format!("{}: unknown section.", marker_name_for(other))); }
        }
    });
}

/// Generic helper: decode both sides, walk by entity_id, and for each
/// differing row run `cells_fn` to emit per-side cells (everything
/// except the final row-default resolve column). `cells_fn` should use
/// [`field_pair`] / [`field_pair_cmp`] for cells where per-field
/// override applies; plain text cells (entity_id) just call
/// `ui.monospace(...)`. The row-default resolve column (radios over
/// [`ROW_FIELD`]) is added automatically at the end.
fn merge_walk<R: PartialEq + std::fmt::Debug, F: Fn(&R) -> u32, C: FnMut(&mut egui::Ui, Option<&R>, Option<&R>, u32, &mut HashMap<(u8, u32, &'static str), Side>, &mut std::collections::HashSet<(u8, u32, &'static str)>)>(
    ui: &mut egui::Ui,
    grid_id: &str,
    table_idx: u8,
    headers: &[&str],
    a_rows: &[R],
    b_rows: &[R],
    eid: F,
    resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
    mut cells_fn: C,
) {
    let mut differ: Vec<u32> = Vec::new();
    for ar in a_rows {
        let id = eid(ar);
        match b_rows.iter().find(|br| eid(br) == id) {
            Some(br) if br == ar => {}
            _ => differ.push(id),
        }
    }
    for br in b_rows {
        let id = eid(br);
        if !a_rows.iter().any(|ar| eid(ar) == id) { differ.push(id); }
    }
    if differ.is_empty() {
        ui.label(format!("{}: identical in A and B (no conflicts to resolve).", marker_name_for(table_idx)));
        return;
    }
    grid(ui, grid_id, headers.len() + 1, |ui| {
        for h in headers { ui.strong(*h); }
        ui.strong("row default");
        ui.end_row();
        for id in &differ {
            let a = a_rows.iter().find(|r| eid(r) == *id);
            let b = b_rows.iter().find(|r| eid(r) == *id);
            cells_fn(ui, a, b, *id, resolutions, auto_keys);
            // Row-default resolve column.
            let key = (table_idx, *id, ROW_FIELD);
            let auto = auto_keys.contains(&key);
            let mut current = *resolutions.get(&key).unwrap_or(&Side::A);
            let prev = current;
            ui.horizontal(|ui| {
                if auto {
                    ui.colored_label(egui::Color32::LIGHT_GREEN, "⚡");
                }
                ui.radio_value(&mut current, Side::A, "A");
                ui.radio_value(&mut current, Side::B, "B");
            });
            resolutions.insert(key, current);
            // If the user explicitly clicked (changed the value),
            // demote the entry from auto to user.
            if current != prev && auto {
                auto_keys.remove(&key);
            }
        }
    });
}

/// Render a per-field A | B cell. Each side is a clickable button;
/// clicking sets an explicit per-field override (which wins over the
/// row default in `take_b_field`). Clicking the currently-chosen side
/// clears the override. Auto-resolved cells are prefixed with `⚡`;
/// any explicit click on an auto-resolved cell demotes it from auto
/// to user. Identical pairs render as a single plain cell.
fn field_pair(
    ui: &mut egui::Ui,
    table_idx: u8, eid: u32, field: &'static str,
    a_str: &str, b_str: &str,
    resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    if a_str == b_str {
        ui.monospace(a_str);
        return;
    }
    let key = (table_idx, eid, field);
    let current = resolutions.get(&key).copied();
    let row_default = resolutions.get(&(table_idx, eid, ROW_FIELD)).copied().unwrap_or(Side::A);
    let effective = current.unwrap_or(row_default);
    let is_auto = auto_keys.contains(&key);
    let mk_button = |s: &str, mine: Side| -> egui::Button {
        let chosen = effective == mine;
        let explicit_user = current == Some(mine) && !is_auto;
        let auto_choice = current == Some(mine) && is_auto;
        let prefix = if explicit_user { "✱ " } else if auto_choice { "⚡ " } else { "" };
        let mut btn = egui::Button::new(format!("{prefix}{s}"));
        if chosen {
            btn = btn.fill(if mine == Side::A { egui::Color32::from_rgb(40, 80, 40) }
                                          else { egui::Color32::from_rgb(80, 60, 30) });
        }
        btn
    };
    let mut user_clicked: Option<Side> = None;
    ui.horizontal(|ui| {
        if ui.add(mk_button(a_str, Side::A)).clicked() { user_clicked = Some(Side::A); }
        if ui.add(mk_button(b_str, Side::B)).clicked() { user_clicked = Some(Side::B); }
    });
    if let Some(side) = user_clicked {
        // Promote to explicit user choice (clear auto flag); clicking
        // the already-chosen side clears the override entirely.
        if current == Some(side) && !is_auto {
            resolutions.remove(&key);
        } else {
            resolutions.insert(key, side);
        }
        auto_keys.remove(&key);
    }
}

/// Convenience: `field_pair` but takes `Option`s (e.g. when a row
/// exists in only one side).
fn field_pair_opt<T: std::fmt::Display>(
    ui: &mut egui::Ui,
    table_idx: u8, eid: u32, field: &'static str,
    a: Option<T>, b: Option<T>,
    resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let a_str = a.map(|v| v.to_string()).unwrap_or_else(|| "(absent)".into());
    let b_str = b.map(|v| v.to_string()).unwrap_or_else(|| "(absent)".into());
    field_pair(ui, table_idx, eid, field, &a_str, &b_str, resolutions, auto_keys);
}

// ---- per-section merge renderers ------------------------------------------
//
// Each renderer decodes both sides and dispatches to `merge_walk` with
// per-section column choices. Apply-side wiring lives in
// `save_merged_via_tsv_to_ccd` below; sections not in
// MERGE_APPLY_SECTIONS show a warning chip at the top of the view.

/// Helper to decode A+B for a section idx + decode fn, returning early
/// if either side is missing or decode fails (after rendering an error).
/// M5b: decoders are tree-based — `(parsed, bytes)` — reusing the
/// already-parsed `Ccd` instead of re-parsing.
macro_rules! decode_both {
    ($ui:expr, $idx:expr, $a_bytes:expr, $a_parsed:expr, $b_bytes:expr, $b_parsed:expr, $decode:ident) => {{
        if $a_parsed.populate_by_table_idx($idx).is_none()
            || $b_parsed.populate_by_table_idx($idx).is_none()
        {
            $ui.label(format!("{} missing from one side.", marker_name_for($idx))); return;
        }
        let a_rows = match $decode($a_parsed, $a_bytes) {
            Ok(r) => r, Err(e) => return decode_err($ui, e),
        };
        let b_rows = match $decode($b_parsed, $b_bytes) {
            Ok(r) => r, Err(e) => return decode_err($ui, e),
        };
        (a_rows, b_rows)
    }};
}

fn render_rarity_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x48, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_rarity_populate_tree);
    merge_walk(ui, "rarity_merge", 0x48,
        &["entity_id", "rarity_value", "rarity_name"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x48, eid, "rarity_value",
                a.map(|r| r.rarity_value), b.map(|r| r.rarity_value), res, auto);
            field_pair_opt(ui, 0x48, eid, "rarity_name",
                a.map(|r| slot(r.rarity_name)), b.map(|r| slot(r.rarity_name)), res, auto);
        });
}

fn render_category_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x13, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_category_populate_tree);
    merge_walk(ui, "cat_merge", 0x13,
        &["entity_id", "is_hidden", "event_feed_category"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x13, eid, "is_hidden",
                a.map(|r| b_str(r.is_hidden)), b.map(|r| b_str(r.is_hidden)), res, auto);
            field_pair_opt(ui, 0x13, eid, "event_feed_category",
                a.map(|r| r.event_feed_category.as_tsv_str()),
                b.map(|r| r.event_feed_category.as_tsv_str()), res, auto);
        });
}

fn b_str(v: bool) -> &'static str { if v { "true" } else { "false" } }

fn render_template_manager_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x15, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_template_manager_populate_tree);
    merge_walk(ui, "tmgr_merge", 0x15,
        &["entity_id", "behviour", "list sizes (s/o/all)"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x15, eid, "behviour",
                a.map(|r| tm_name(r.behviour)), b.map(|r| tm_name(r.behviour)), res, auto);
            field_pair_opt(ui, 0x15, eid, "list_sizes",
                a.map(|r| format!("{}/{}/{}", r.supported_spawn_categories.len(),
                                              r.supported_own_categories.len(), r.all_ceos.len())),
                b.map(|r| format!("{}/{}/{}", r.supported_spawn_categories.len(),
                                              r.supported_own_categories.len(), r.all_ceos.len())),
                res, auto);
        });
}

fn tm_name(b: u8) -> &'static str {
    match b {
        0 => "character_ceo_manager", 1 => "faction_ceo_manager",
        2 => "world_ceo_manager",     3 => "only_display", _ => "?",
    }
}

fn render_permissions_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x1c, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_permissions_populate_tree);
    merge_walk(ui, "perm_merge", 0x1c,
        &["entity_id", "LPB size"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x1c, eid, "lpb_size",
                a.map(|r| r.location_permissions_block_size),
                b.map(|r| r.location_permissions_block_size), res, auto);
        });
}

fn render_equipment_manager_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x20, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_equipment_manager_populate_tree);
    merge_walk(ui, "eqmgr_merge", 0x20,
        &["entity_id", "exists_in_location", "|all_ceos|"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x20, eid, "exists_in_location",
                a.map(|r| loc(r.exists_in_location)), b.map(|r| loc(r.exists_in_location)), res, auto);
            field_pair_opt(ui, 0x20, eid, "all_ceos_len",
                a.map(|r| r.all_ceos.len()), b.map(|r| r.all_ceos.len()), res, auto);
        });
}

fn render_equipment_category_manager_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x22, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_equipment_category_manager_populate_tree);
    merge_walk(ui, "eqcm_merge", 0x22,
        &["entity_id", "category", "min_slots", "max_slots",
          "can_be_empty", "allow_inactive", "permanent", "selectable", "location_mask"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x22, eid, "category",
                a.map(|r| r.category_entity_id), b.map(|r| r.category_entity_id), res, auto);
            field_pair_opt(ui, 0x22, eid, "min_slots",
                a.map(|r| r.min_slots), b.map(|r| r.min_slots), res, auto);
            field_pair_opt(ui, 0x22, eid, "max_slots",
                a.map(|r| r.max_slots), b.map(|r| r.max_slots), res, auto);
            field_pair_opt(ui, 0x22, eid, "slots_can_be_empty",
                a.map(|r| b_str(r.slots_can_be_empty)), b.map(|r| b_str(r.slots_can_be_empty)), res, auto);
            field_pair_opt(ui, 0x22, eid, "slots_allow_equipped_inactive_ceos",
                a.map(|r| b_str(r.slots_allow_equipped_inactive_ceos)),
                b.map(|r| b_str(r.slots_allow_equipped_inactive_ceos)), res, auto);
            field_pair_opt(ui, 0x22, eid, "slot_ceos_are_permanent_once_equipped",
                a.map(|r| b_str(r.slot_ceos_are_permanent_once_equipped)),
                b.map(|r| b_str(r.slot_ceos_are_permanent_once_equipped)), res, auto);
            field_pair_opt(ui, 0x22, eid, "slot_ceos_are_selectable",
                a.map(|r| b_str(r.slot_ceos_are_selectable)),
                b.map(|r| b_str(r.slot_ceos_are_selectable)), res, auto);
            field_pair_opt(ui, 0x22, eid, "location_mask",
                a.map(|r| format!("0b{:02b}", r.location_mask)),
                b.map(|r| format!("0b{:02b}", r.location_mask)), res, auto);
        });
}

fn render_equipped_set_bonus_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x24, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_equipped_set_bonus_populate_tree);
    merge_walk(ui, "esb_merge", 0x24,
        &["entity_id", "location", "sort_order", "ceos_in_set", "effect_bundles"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x24, eid, "location",
                a.map(|r| r.location.as_tsv_str()), b.map(|r| r.location.as_tsv_str()), res, auto);
            field_pair_opt(ui, 0x24, eid, "sort_order",
                a.map(|r| r.sort_order), b.map(|r| r.sort_order), res, auto);
            field_pair_opt(ui, 0x24, eid, "ceos_in_set",
                a.map(|r| r.ceos_in_set.len()), b.map(|r| r.ceos_in_set.len()), res, auto);
            field_pair_opt(ui, 0x24, eid, "effect_bundles",
                a.map(|r| r.effect_bundles.len()), b.map(|r| r.effect_bundles.len()), res, auto);
        });
}

fn render_group_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x27, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_group_populate_tree);
    merge_walk(ui, "group_merge", 0x27,
        &["entity_id", "|ceos|", "|spawners|"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x27, eid, "ceos",
                a.map(|r| r.ceos.len()), b.map(|r| r.ceos.len()), res, auto);
            field_pair_opt(ui, 0x27, eid, "spawners",
                a.map(|r| r.spawners.len()), b.map(|r| r.spawners.len()), res, auto);
        });
}

fn render_ceo_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x2a, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_populate_tree);
    merge_walk(ui, "ceo_merge", 0x2a,
        &["entity_id", "exists_in", "category", "rarity",
          "Δinactive", "Δactive", "Δequipped",
          "looted", "traded", "stolen",
          "unequip", "transfer", "reequip_lock", "equipped_in",
          "|anti_ceos|", "|set_bonuses|"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x2a, eid, "exists_in_location",
                a.map(|r| loc(r.exists_in_location)), b.map(|r| loc(r.exists_in_location)), res, auto);
            field_pair_opt(ui, 0x2a, eid, "category",
                a.map(|r| r.category_entity_id), b.map(|r| r.category_entity_id), res, auto);
            field_pair_opt(ui, 0x2a, eid, "rarity",
                a.map(|r| r.rarity_entity_id), b.map(|r| r.rarity_entity_id), res, auto);
            field_pair_opt(ui, 0x2a, eid, "point_change_per_turn_if_inactive",
                a.map(|r| r.point_change_per_turn_if_inactive),
                b.map(|r| r.point_change_per_turn_if_inactive), res, auto);
            field_pair_opt(ui, 0x2a, eid, "point_change_per_turn_while_active",
                a.map(|r| r.point_change_per_turn_while_active),
                b.map(|r| r.point_change_per_turn_while_active), res, auto);
            field_pair_opt(ui, 0x2a, eid, "point_change_per_turn_while_equipped",
                a.map(|r| r.point_change_per_turn_while_equipped),
                b.map(|r| r.point_change_per_turn_while_equipped), res, auto);
            field_pair_opt(ui, 0x2a, eid, "can_be_looted_post_battle",
                a.map(|r| b_str(r.can_be_looted_post_battle)),
                b.map(|r| b_str(r.can_be_looted_post_battle)), res, auto);
            field_pair_opt(ui, 0x2a, eid, "can_be_traded_in_diplomacy",
                a.map(|r| b_str(r.can_be_traded_in_diplomacy)),
                b.map(|r| b_str(r.can_be_traded_in_diplomacy)), res, auto);
            field_pair_opt(ui, 0x2a, eid, "can_be_stolen",
                a.map(|r| b_str(r.can_be_stolen)), b.map(|r| b_str(r.can_be_stolen)), res, auto);
            field_pair_opt(ui, 0x2a, eid, "can_be_unequipped",
                a.map(|r| b_str(r.can_be_unequipped)), b.map(|r| b_str(r.can_be_unequipped)), res, auto);
            field_pair_opt(ui, 0x2a, eid, "can_be_transferred_if_equipped",
                a.map(|r| b_str(r.can_be_transferred_if_equipped)),
                b.map(|r| b_str(r.can_be_transferred_if_equipped)), res, auto);
            field_pair_opt(ui, 0x2a, eid, "cannot_reequip_until_next_round_if_unequipped",
                a.map(|r| b_str(r.cannot_reequip_until_next_round_if_unequipped)),
                b.map(|r| b_str(r.cannot_reequip_until_next_round_if_unequipped)), res, auto);
            field_pair_opt(ui, 0x2a, eid, "equipped_in_location",
                a.map(|r| loc(r.equipped_in_location)), b.map(|r| loc(r.equipped_in_location)), res, auto);
            field_pair_opt(ui, 0x2a, eid, "anti_ceos",
                a.map(|r| r.anti_ceos.len()), b.map(|r| r.anti_ceos.len()), res, auto);
            field_pair_opt(ui, 0x2a, eid, "set_bonuses",
                a.map(|r| r.set_bonuses.len()), b.map(|r| r.set_bonuses.len()), res, auto);
        });
}

fn render_spawner_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x2e, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_spawner_populate_tree);
    merge_walk(ui, "spawner_merge", 0x2e,
        &["entity_id", "exists_in_location", "spawn_threshold", "max_points"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x2e, eid, "exists_in_location",
                a.map(|r| loc(r.exists_in_location)), b.map(|r| loc(r.exists_in_location)), res, auto);
            field_pair_opt(ui, 0x2e, eid, "spawn_threshold",
                a.map(|r| r.spawn_threshold), b.map(|r| r.spawn_threshold), res, auto);
            field_pair_opt(ui, 0x2e, eid, "max_points",
                a.map(|r| r.max_points), b.map(|r| r.max_points), res, auto);
        });
}

fn render_threshold_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x32, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_threshold_populate_tree);
    merge_walk(ui, "thr_merge", 0x32,
        &["entity_id", "ceo", "thr_act", "thr_destroy", "start", "max", "resets"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x32, eid, "ceo",
                a.map(|r| r.ceo_entity_id), b.map(|r| r.ceo_entity_id), res, auto);
            field_pair_opt(ui, 0x32, eid, "point_threshold_to_activate",
                a.map(|r| r.point_threshold_to_activate),
                b.map(|r| r.point_threshold_to_activate), res, auto);
            field_pair_opt(ui, 0x32, eid, "point_threshold_to_destroy",
                a.map(|r| r.point_threshold_to_destroy),
                b.map(|r| r.point_threshold_to_destroy), res, auto);
            field_pair_opt(ui, 0x32, eid, "starting_points",
                a.map(|r| r.starting_points), b.map(|r| r.starting_points), res, auto);
            field_pair_opt(ui, 0x32, eid, "max_points",
                a.map(|r| r.max_points), b.map(|r| r.max_points), res, auto);
            field_pair_opt(ui, 0x32, eid, "resets_to_starting_points_when_deactivated",
                a.map(|r| b_str(r.resets_to_starting_points_when_deactivated)),
                b.map(|r| b_str(r.resets_to_starting_points_when_deactivated)), res, auto);
        });
}

fn render_node_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x36, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_node_populate_tree);
    merge_walk(ui, "node_merge", 0x36,
        &["entity_id", "ceo_effect_list", "point_change_per_turn_if_active"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x36, eid, "ceo_effect_list",
                a.map(|r| slot(r.effect_list)), b.map(|r| slot(r.effect_list)), res, auto);
            field_pair_opt(ui, 0x36, eid, "point_change_per_turn_if_active",
                a.map(|r| r.point_change_per_turn_if_active),
                b.map(|r| r.point_change_per_turn_if_active), res, auto);
        });
}

fn render_scripted_permissions_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x38, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_scripted_permissions_populate_tree);
    merge_walk(ui, "sperm_merge", 0x38,
        &["entity_id", "exists_in_location", "|permissions|"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x38, eid, "exists_in_location",
                a.map(|r| loc(r.exists_in_location)), b.map(|r| loc(r.exists_in_location)), res, auto);
            field_pair_opt(ui, 0x38, eid, "permissions_len",
                a.map(|r| r.permissions.len()), b.map(|r| r.permissions.len()), res, auto);
        });
}

fn render_initial_data_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x3a, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_initial_data_populate_tree);
    merge_walk(ui, "init_merge", 0x3a,
        &["entity_id", "template_manager", "|stages|"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x3a, eid, "template_manager",
                a.map(|r| tm_name(r.template_manager)), b.map(|r| tm_name(r.template_manager)), res, auto);
            field_pair_opt(ui, 0x3a, eid, "stages_len",
                a.map(|r| r.stages.len()), b.map(|r| r.stages.len()), res, auto);
        });
}

fn render_trigger_target_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x41, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_trigger_target_populate_tree);
    merge_walk(ui, "ttgt_merge", 0x41,
        &["entity_id", "trigger_behaviour", "target_ceo", "target_group",
          "num_to_target", "min_pts", "max_pts"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x41, eid, "trigger_behaviour",
                a.map(|r| ccd_reverse::CeoTriggerTargetRow::trigger_behaviour_str(r.trigger_behaviour).unwrap_or("?")),
                b.map(|r| ccd_reverse::CeoTriggerTargetRow::trigger_behaviour_str(r.trigger_behaviour).unwrap_or("?")), res, auto);
            field_pair_opt(ui, 0x41, eid, "target_individual_ceo",
                a.map(|r| r.target_individual_ceo_entity_id),
                b.map(|r| r.target_individual_ceo_entity_id), res, auto);
            field_pair_opt(ui, 0x41, eid, "target_group",
                a.map(|r| r.target_group_entity_id),
                b.map(|r| r.target_group_entity_id), res, auto);
            field_pair_opt(ui, 0x41, eid, "num_to_target",
                a.map(|r| r.num_to_target), b.map(|r| r.num_to_target), res, auto);
            field_pair_opt(ui, 0x41, eid, "min_points_applied",
                a.map(|r| r.min_points_applied), b.map(|r| r.min_points_applied), res, auto);
            field_pair_opt(ui, 0x41, eid, "max_points_applied",
                a.map(|r| r.max_points_applied), b.map(|r| r.max_points_applied), res, auto);
        });
}

fn render_trigger_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x43, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_trigger_populate_tree);
    merge_walk(ui, "trig_merge", 0x43,
        &["entity_id", "target_location", "|refs|"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x43, eid, "target_location",
                a.map(|r| loc(r.target_location)), b.map(|r| loc(r.target_location)), res, auto);
            field_pair_opt(ui, 0x43, eid, "refs",
                a.map(|r| r.refs.len()), b.map(|r| r.refs.len()), res, auto);
        });
}

fn render_effect_list_merge(
    ui: &mut egui::Ui, a_bytes: &[u8], a_parsed: &Ccd,
    b_bytes: &[u8], b_parsed: &Ccd, resolutions: &mut HashMap<(u8, u32, &'static str), Side>,
    auto_keys: &mut std::collections::HashSet<(u8, u32, &'static str)>,
) {
    let (a_rows, b_rows) = decode_both!(ui, 0x45, a_bytes, a_parsed, b_bytes, b_parsed, decode_ceo_effect_list_populate_tree);
    merge_walk(ui, "efl_merge", 0x45,
        &["entity_id", "|effects|", "first value"],
        &a_rows, &b_rows, |r| r.entity_id, resolutions, auto_keys,
        |ui, a, b, eid, res, auto| {
            ui.monospace(eid.to_string());
            field_pair_opt(ui, 0x45, eid, "effects",
                a.map(|r| r.effects.len()), b.map(|r| r.effects.len()), res, auto);
            field_pair_opt(ui, 0x45, eid, "first_value",
                a.map(|r| r.effects.first().map(|e| e.value.to_string()).unwrap_or_else(|| "·".into())),
                b.map(|r| r.effects.first().map(|e| e.value.to_string()).unwrap_or_else(|| "·".into())), res, auto);
        });
}

fn render_section(
    ui: &mut egui::Ui,
    bytes: &[u8],
    parsed: &Ccd,
    section: &PopulateSection,
    mut ceo_db: Option<&mut CeoDb>,
    view_mode: &mut SectionViewMode,
    search: &str,
) {
    let editable = EDITABLE_SECTIONS.contains(&section.table_idx);
    ui.horizontal(|ui| {
        ui.heading(format!(
            "{}   {} rows   ({} bytes @ 0x{:08x})",
            marker_name_for(section.table_idx), section.row_count,
            section.block_size, section.records_offset,
        ));
        if editable {
            if ceo_db.is_some() {
                ui.colored_label(egui::Color32::LIGHT_GREEN, "editable");
            } else {
                ui.colored_label(egui::Color32::GRAY, "open ceo_db to edit");
            }
        }
    });

    // M6: ESF structural details from the tree (record name, version,
    // flags, child-group count). The original byte-offset diagnostic
    // is kept above for low-level debugging; this line shows the
    // semantic shape RPFM's decoder gives us.
    let esf_rec = parsed.populate_record(marker_name_for(section.table_idx).as_str());
    if let Some(rec) = esf_rec {
        let total_children: usize = rec.children.iter().map(|g| g.len()).sum();
        ui.horizontal(|ui| {
            ui.colored_label(egui::Color32::LIGHT_GRAY,
                format!("ESF: Record v{} {:?}  groups={} children={} body_start=0x{:08x} body_size={}",
                    rec.version, rec.record_flags,
                    rec.children.len(), total_children,
                    rec.body_start, rec.body_size));
        });
    }

    // M6: view-mode toggle. Typed = structured per-section table.
    // EsfTree = generic NodeType walker (works for every section
    // without needing a section-specific renderer).
    ui.horizontal(|ui| {
        ui.label("View:");
        ui.radio_value(view_mode, SectionViewMode::Typed, "Typed");
        ui.radio_value(view_mode, SectionViewMode::EsfTree, "ESF tree");
    });
    ui.separator();

    if *view_mode == SectionViewMode::EsfTree {
        if let Some(rec) = esf_rec {
            let filter_lower = if search.is_empty() { None } else { Some(search.to_lowercase()) };
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                render_esf_record(ui, "", rec, filter_lower.as_deref());
            });
        } else {
            ui.label("(no ESF record found for this section)");
        }
        return;
    }

    // Per-section row filter. When search is active, compute the set
    // of matching row indices once and pass to each renderer. Each
    // renderer's row loop skips rows not in the set. The banner shows
    // the match count so users know whether the filter found anything.
    let matching = if !search.is_empty() {
        matching_rows_for_section(parsed, section.table_idx, search)
    } else {
        None
    };
    if !search.is_empty() {
        let n = matching.as_ref().map(|s| s.len()).unwrap_or(0);
        let q = search;
        ui.colored_label(egui::Color32::LIGHT_BLUE,
            format!("🔍 filtering by \"{q}\" — {n} matching row{}",
                if n == 1 { "" } else { "s" }));
        ui.separator();
    }
    let row_filter: RowFilter = matching.as_ref();

    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        match section.table_idx {
            0x13 => render_category(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x15 => render_template_manager(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x1c => render_permissions(ui, bytes, parsed, section, row_filter),
            0x20 => render_equipment_manager(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x22 => render_equipment_category_manager(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x24 => render_equipped_set_bonus(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x27 => render_group(ui, bytes, parsed, section, row_filter),
            0x2a => render_ceo(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x2e => render_spawner(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x32 => render_threshold(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x36 => render_node(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x38 => render_scripted_permissions(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x3a => render_initial_data(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x41 => render_trigger_target(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x43 => render_trigger(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            0x45 => render_effect_list(ui, bytes, parsed, section, row_filter),
            0x48 => render_rarity(ui, bytes, parsed, section, ceo_db.as_deref_mut(), row_filter),
            other => {
                ui.label(format!(
                    "Typed table view for {} not implemented.",
                    marker_name_for(other),
                ));
            }
        }
    });
}

// ---- helpers ---------------------------------------------------------------

/// Row-index filter for typed-view renderers. `None` = show all rows.
type RowFilter<'a> = Option<&'a std::collections::HashSet<usize>>;

/// True iff `idx` should be hidden by the active row filter.
fn skip_row(filter: RowFilter, idx: usize) -> bool {
    matches!(filter, Some(set) if !set.contains(&idx))
}

fn slot(s: ccd_reverse::StringSlot) -> String { format!("0x{:04x}", s.0) }
fn b(v: bool) -> &'static str { if v { "✓" } else { "·" } }
fn loc(t: ccd_reverse::TargetLocation) -> &'static str { t.as_tsv_str() }

fn u32_list(xs: &[u32]) -> String {
    let n = xs.len();
    if n == 0 { return "[0]".to_string(); }
    let shown = xs.iter().take(8).map(|x| x.to_string()).collect::<Vec<_>>().join(", ");
    if n > 8 { format!("[{n}: {shown}, …]") } else { format!("[{n}: {shown}]") }
}

fn grid<F: FnOnce(&mut egui::Ui)>(ui: &mut egui::Ui, id: &str, cols: usize, body: F) {
    egui::Grid::new(id)
        .num_columns(cols)
        .striped(true)
        .spacing([18.0, 4.0])
        .show(ui, body);
}

fn decode_err(ui: &mut egui::Ui, e: impl std::fmt::Display) {
    ui.colored_label(egui::Color32::LIGHT_RED, format!("decode error: {e}"));
}

/// Resolve a row's `entity_id` → 1-based TSV row index via the
/// matching CREATE section. Returns `None` if the entity isn't in
/// that CREATE.
fn tsv_row_for(parsed: &Ccd, create_idx: u8, entity_id: u32) -> Option<u32> {
    parsed.create_by_table_idx(create_idx).and_then(|c: &CreateSection| {
        c.records.iter().find(|r| r.entity_id == entity_id).map(|r| r.val)
    })
}

// ---- per-section renderers -------------------------------------------------
//
// Sections in `EDITABLE_SECTIONS` take `parsed` + `ceo_db` and render
// editable widgets when ceo_db is loaded. Others stay read-only.

fn render_rarity(
    ui: &mut egui::Ui,
    bytes: &[u8],
    parsed: &Ccd,
    _section: &PopulateSection,
    ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_rarity_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };

    // Resolve each decoded row → (1-based TSV row index) up-front so
    // the edit loop below can index into the TSV without re-querying.
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x12, r.entity_id))
        .collect();

    if let Some(db) = ceo_db {
        // Editable path. Load the TSV; if that fails, fall through to
        // read-only.
        let load_result = db.load_tsv("ceo_rarities_tables").map(|_| ());
        if let Err(e) = load_result {
            ui.colored_label(egui::Color32::LIGHT_RED,
                format!("Falling back to read-only — {e}"));
            return render_rarity_readonly(ui, &rows, &tsv_indices, filter);
        }
        let mut any_changed = false;
        // Borrow TSV separately from `dirty` to keep both mut-borrows
        // non-overlapping.
        let tsv = db.tsvs.get_mut("ceo_rarities_tables").unwrap();
        grid(ui, "rarity", 4, |ui| {
            for h in ["TSV row", "key", "rarity_value", "rarity_name"] { ui.strong(h); }
            ui.end_row();
            for (i, r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    ui.monospace("?"); ui.monospace("(unresolved)");
                    ui.monospace(r.rarity_value.to_string()); ui.monospace(slot(r.rarity_name));
                    ui.end_row();
                    continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);  // key (TSV-bootstrap; not edited in this section)
                // rarity_value is the TSV-driven column. Edit it as u8.
                let mut value: u8 = row[1].parse().unwrap_or(0);
                if ui.add(egui::DragValue::new(&mut value).clamp_range(0u8..=255u8)).changed() {
                    row[1] = value.to_string();
                    any_changed = true;
                }
                // rarity_name is bootstrap-only — the display string
                // doesn't round-trip through .ccd today.
                ui.label(&row[2]);
                ui.end_row();
            }
        });
        if any_changed { db.dirty = true; }
        return;
    }

    render_rarity_readonly(ui, &rows, &tsv_indices, filter);
}

fn render_rarity_readonly(
    ui: &mut egui::Ui,
    rows: &[ccd_reverse::CeoRarityRow],
    tsv_indices: &[Option<u32>],
    filter: RowFilter,
) {
    grid(ui, "rarity_ro", 4, |ui| {
        for h in ["TSV row", "entity_id", "rarity_value", "rarity_name slot"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(tsv_indices[i].map_or("?".to_string(), |n| n.to_string()));
            ui.monospace(r.entity_id.to_string());
            ui.monospace(r.rarity_value.to_string());
            ui.monospace(slot(r.rarity_name));
            ui.end_row();
        }
    });
}

fn render_category(
    ui: &mut egui::Ui,
    bytes: &[u8],
    parsed: &Ccd,
    _section: &PopulateSection,
    ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_category_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x02, r.entity_id))
        .collect();

    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_categories_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED,
                format!("Falling back to read-only — {e}"));
            return render_category_readonly(ui, &rows, filter);
        }
        let mut any_changed = false;
        let tsv = db.tsvs.get_mut("ceo_categories_tables").unwrap();
        grid(ui, "category", 5, |ui| {
            for h in ["TSV row", "key", "title", "is_hidden_from_display", "event_feed_category"] {
                ui.strong(h);
            }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    ui.monospace("?"); ui.label("(unresolved)");
                    ui.label("·"); ui.label("·"); ui.label("·");
                    ui.end_row();
                    continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);  // key (bootstrap)
                ui.label(&row[1]);  // title display string (bootstrap loc-key)
                // is_hidden_from_display: TSV-driven bool.
                let mut is_hidden = row[3] == "true";
                if ui.checkbox(&mut is_hidden, "").changed() {
                    row[3] = if is_hidden { "true" } else { "false" }.into();
                    any_changed = true;
                }
                // event_feed_category: TSV-driven 2-value enum.
                let mut current = row[4].clone();
                egui::ComboBox::from_id_source(("efc", tsv_n))
                    .selected_text(&current)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(current == "default", "default").clicked()
                            { current = "default".into(); }
                        if ui.selectable_label(current == "ancillary", "ancillary").clicked()
                            { current = "ancillary".into(); }
                    });
                if current != row[4] {
                    row[4] = current;
                    any_changed = true;
                }
                ui.end_row();
            }
        });
        if any_changed { db.dirty = true; }
        return;
    }
    render_category_readonly(ui, &rows, filter);
}

fn render_category_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoCategoryRow], filter: RowFilter) {
    grid(ui, "category_ro", 5, |ui| {
        for h in ["entity_id", "title slot", "icon_path slot", "is_hidden", "event_feed_category"] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.monospace(slot(r.title));
            ui.monospace(slot(r.icon_path));
            ui.label(b(r.is_hidden));
            ui.label(r.event_feed_category.as_tsv_str());
            ui.end_row();
        }
    });
}

fn render_spawner(
    ui: &mut egui::Ui,
    bytes: &[u8],
    parsed: &Ccd,
    _section: &PopulateSection,
    ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_spawner_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x0a, r.entity_id))
        .collect();

    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_spawners_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED,
                format!("Falling back to read-only — {e}"));
            return render_spawner_readonly(ui, &rows, filter);
        }
        let mut any_changed = false;
        let tsv = db.tsvs.get_mut("ceo_spawners_tables").unwrap();
        grid(ui, "spawner", 5, |ui| {
            // Show only the editable column (spawn_threshold) plus key
            // context, to keep the grid focused. The full read-only
            // view is still available before ceo_db is loaded.
            for h in ["TSV row", "key", "exists_in", "spawn_threshold", "spawns_ceo"] {
                ui.strong(h);
            }
            ui.end_row();
            for (i, r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    ui.monospace("?"); ui.label("(unresolved)");
                    ui.label(loc(r.exists_in_location));
                    ui.label("·"); ui.monospace(r.spawns_ceo_entity_id.to_string());
                    ui.end_row();
                    continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);                       // key
                ui.label(&row[1]);                       // exists_in_location
                let mut thr: u8 = row[3].parse().unwrap_or(1);
                if ui.add(egui::DragValue::new(&mut thr).clamp_range(0u8..=255u8)).changed() {
                    row[3] = thr.to_string();
                    any_changed = true;
                }
                ui.label(&row[2]);                       // spawns_ceo (key, not editable here)
                ui.end_row();
            }
        });
        if any_changed { db.dirty = true; }
        return;
    }
    render_spawner_readonly(ui, &rows, filter);
}

fn render_spawner_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoSpawnerRow], filter: RowFilter) {
    grid(ui, "spawner_ro", 13, |ui| {
        for h in ["entity_id", "exists_in", "spawns_ceo", "thr", "min", "max",
                  "Δact", "Δdis", "rst_pt", "rst_sp", "dst_pt", "dst_sp", "provides_perms"] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.label(loc(r.exists_in_location));
            ui.monospace(r.spawns_ceo_entity_id.to_string());
            ui.monospace(r.spawn_threshold.to_string());
            ui.monospace(r.min_points.to_string());
            ui.monospace(r.max_points.to_string());
            ui.monospace(r.points_change_per_turn_if_spawing_enabled.to_string());
            ui.monospace(r.points_change_per_turn_if_spawing_disabled.to_string());
            ui.label(b(r.reset_if_point_gain_disabled));
            ui.label(b(r.reset_if_spawning_disabled));
            ui.label(b(r.destroy_if_point_gain_disabled));
            ui.label(b(r.destroy_if_spawning_disabled));
            ui.monospace(slot(r.provides_scripted_permissions_on_spawn));
            ui.end_row();
        }
    });
}

// ---- read-only renderers (no edit wiring yet) ------------------------------

fn render_equipment_category_manager(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_equipment_category_manager_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x06, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_equipment_category_managers_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_equipment_category_manager_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_equipment_category_managers_tables").unwrap();
        grid(ui, "eqcm", 11, |ui| {
            for h in ["TSV row", "key", "category", "min", "max",
                      "can_be_empty", "allow_inactive", "permanent", "selectable",
                      "loc_1", "loc_2"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..11 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut cat = row[1].clone();
                if ui.add(egui::TextEdit::singleline(&mut cat).desired_width(180.0))
                    .changed() && cat != row[1] { row[1] = cat.clone(); changed = true; }
                let _ = cat;
                let mut min: u8 = row[2].parse().unwrap_or(1);
                if ui.add(egui::DragValue::new(&mut min).clamp_range(0u8..=255)).changed() {
                    row[2] = min.to_string(); changed = true;
                }
                let mut max: u8 = row[3].parse().unwrap_or(1);
                if ui.add(egui::DragValue::new(&mut max).clamp_range(0u8..=255)).changed() {
                    row[3] = max.to_string(); changed = true;
                }
                for col in [4, 5, 6, 7] {
                    let mut v = row[col] == "true";
                    if ui.checkbox(&mut v, "").changed() {
                        row[col] = if v { "true" } else { "false" }.into();
                        changed = true;
                    }
                }
                for col in [8, 9] {
                    let mut cur = row[col].clone();
                    egui::ComboBox::from_id_source(("eqcm_loc", tsv_n, col))
                        .selected_text(if cur.is_empty() { "(none)" } else { cur.as_str() })
                        .show_ui(ui, |ui| {
                            for opt in ["", "character_ceo_manager", "faction_ceo_manager"] {
                                let label = if opt.is_empty() { "(none)" } else { opt };
                                if ui.selectable_label(cur == opt, label).clicked()
                                    { cur = opt.into(); }
                            }
                        });
                    if cur != row[col] { row[col] = cur; changed = true; }
                }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_equipment_category_manager_readonly(ui, &rows, filter);
}

fn render_equipment_category_manager_readonly(
    ui: &mut egui::Ui, rows: &[ccd_reverse::CeoEquipmentCategoryManagerRow],
    filter: RowFilter,
) {
    grid(ui, "eqcm_ro", 9, |ui| {
        for h in ["entity_id", "category", "min", "max", "can_be_empty",
                  "allow_inactive", "permanent", "selectable", "location_mask"] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.monospace(r.category_entity_id.to_string());
            ui.monospace(r.min_slots.to_string());
            ui.monospace(r.max_slots.to_string());
            ui.label(b(r.slots_can_be_empty));
            ui.label(b(r.slots_allow_equipped_inactive_ceos));
            ui.label(b(r.slot_ceos_are_permanent_once_equipped));
            ui.label(b(r.slot_ceos_are_selectable));
            ui.monospace(format!("0b{:02b}", r.location_mask));
            ui.end_row();
        }
    });
}

fn render_equipped_set_bonus(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_equipped_set_bonus_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x07, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_equipped_set_bonuses_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_equipped_set_bonus_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_equipped_set_bonuses_tables").unwrap();
        grid(ui, "esb", 4, |ui| {
            for h in ["TSV row", "key", "location", "sort_order"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..4 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut cur = row[1].clone();
                egui::ComboBox::from_id_source(("esb_loc", tsv_n))
                    .selected_text(&cur).show_ui(ui, |ui| {
                        for opt in ["character_equipment", "faction_equipment"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[1] { row[1] = cur; changed = true; }
                let mut so: i8 = row[5].parse().unwrap_or(0);
                if ui.add(egui::DragValue::new(&mut so).clamp_range(-128i8..=127)).changed() {
                    row[5] = so.to_string(); changed = true;
                }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_equipped_set_bonus_readonly(ui, &rows, filter);
}

fn render_equipped_set_bonus_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoEquippedSetBonusRow], filter: RowFilter) {
    grid(ui, "esb_ro", 8, |ui| {
        for h in ["entity_id", "location", "title", "description", "icon_path",
                  "sort_order", "ceos_in_set", "effect_bundles"] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.label(r.location.as_tsv_str());
            ui.monospace(slot(r.title));
            ui.monospace(slot(r.description));
            ui.monospace(slot(r.icon_path));
            ui.monospace(r.sort_order.to_string());
            ui.monospace(u32_list(&r.ceos_in_set));
            let bundles: Vec<u32> = r.effect_bundles.iter().map(|b| b.effect_list_entity_id).collect();
            ui.monospace(u32_list(&bundles));
            ui.end_row();
        }
    });
}

fn render_group(ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd, _section: &PopulateSection, filter: RowFilter) {
    let rows = match decode_ceo_group_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    grid(ui, "group", 3, |ui| {
        for h in ["entity_id", "ceos", "spawners"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            let ceos: Vec<u32> = r.ceos.iter().map(|e| e.ceo_entity_id).collect();
            ui.monospace(u32_list(&ceos));
            ui.monospace(u32_list(&r.spawners));
            ui.end_row();
        }
    });
}

fn render_threshold(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_threshold_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x0b, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_thresholds_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_threshold_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_thresholds_tables").unwrap();
        grid(ui, "thr", 8, |ui| {
            for h in ["TSV row", "key", "ceo", "thr_act", "thr_destroy",
                      "start", "max", "resets"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..8 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut ceo = row[1].clone();
                if ui.add(egui::TextEdit::singleline(&mut ceo).desired_width(220.0))
                    .changed() && ceo != row[1] { row[1] = ceo; changed = true; }
                for col in [2usize, 3, 4, 5] {
                    let mut v: u32 = row[col].parse().unwrap_or(0);
                    if ui.add(egui::DragValue::new(&mut v)).changed() {
                        row[col] = v.to_string(); changed = true;
                    }
                }
                let mut resets = row[6] == "true";
                if ui.checkbox(&mut resets, "").changed() {
                    row[6] = if resets { "true" } else { "false" }.into(); changed = true;
                }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_threshold_readonly(ui, &rows, filter);
}

fn render_threshold_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoThresholdRow], filter: RowFilter) {
    grid(ui, "thr_ro", 8, |ui| {
        for h in ["entity_id", "ceo", "thr_act", "thr_destroy", "start", "max",
                  "resets", "nodes"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.monospace(r.ceo_entity_id.to_string());
            ui.monospace(r.point_threshold_to_activate.to_string());
            ui.monospace(r.point_threshold_to_destroy.to_string());
            ui.monospace(r.starting_points.to_string());
            ui.monospace(r.max_points.to_string());
            ui.label(b(r.resets_to_starting_points_when_deactivated));
            ui.monospace(r.threshold_nodes_count.to_string());
            ui.end_row();
        }
    });
}

fn render_node(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_node_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x0c, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_nodes_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_node_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_nodes_tables").unwrap();
        grid(ui, "node", 4, |ui| {
            for h in ["TSV row", "key", "ceo_effect_list", "Δactive"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..4 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut fk = row[1].clone();
                if ui.add(egui::TextEdit::singleline(&mut fk).desired_width(220.0))
                    .changed() && fk != row[1] { row[1] = fk; changed = true; }
                let mut v: i8 = row[2].parse().unwrap_or(0);
                if ui.add(egui::DragValue::new(&mut v).clamp_range(-128i8..=127)).changed() {
                    row[2] = v.to_string(); changed = true;
                }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_node_readonly(ui, &rows, filter);
}

fn render_node_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoNodeRow], filter: RowFilter) {
    grid(ui, "node_ro", 7, |ui| {
        for h in ["entity_id", "effect_list", "Δactive", "title", "description",
                  "icon_path", "mode"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.monospace(slot(r.effect_list));
            ui.monospace(r.point_change_per_turn_if_active.to_string());
            ui.monospace(slot(r.title));
            ui.monospace(slot(r.description));
            ui.monospace(slot(r.icon_path));
            ui.monospace(slot(r.opinion_topic_modifier));
            ui.end_row();
        }
    });
}

fn render_trigger(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_trigger_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x10, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_triggers_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_trigger_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_triggers_tables").unwrap();
        grid(ui, "trig", 3, |ui| {
            for h in ["TSV row", "key", "target_location"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..3 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut cur = row[1].clone();
                egui::ComboBox::from_id_source(("trig_loc", tsv_n)).selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for opt in ["character_ceo_manager", "faction_ceo_manager"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[1] { row[1] = cur; changed = true; }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_trigger_readonly(ui, &rows, filter);
}

fn render_trigger_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoTriggerRow], filter: RowFilter) {
    grid(ui, "trig_ro", 4, |ui| {
        for h in ["entity_id", "target_location", "refs", "payload_description"] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.label(loc(r.target_location));
            ui.monospace(u32_list(&r.refs));
            ui.monospace(slot(r.payload_description));
            ui.end_row();
        }
    });
}

fn render_trigger_target(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_trigger_target_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x0f, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_trigger_targets_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_trigger_target_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_trigger_targets_tables").unwrap();
        grid(ui, "ttgt", 8, |ui| {
            for h in ["TSV row", "key", "trigger_behaviour",
                      "target_individual_ceo", "target_group",
                      "num_to_target", "min_pts", "max_pts"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..8 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut cur = row[1].clone();
                egui::ComboBox::from_id_source(("ttgt_bhv", tsv_n)).selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for opt in ["all_ceos_and_spawners",
                                     "ceos_and_spawners_with_ceos_that_exist",
                                     "spawners_with_ceos_that_dont_exist",
                                     "spawners_with_ceos_that_dont_exist_avoiding_anti_ceo",
                                     "spawners_that_can_get_points_and_spawn"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[1] { row[1] = cur; changed = true; }
                for col in [2usize, 3] {
                    let mut fk = row[col].clone();
                    if ui.add(egui::TextEdit::singleline(&mut fk).desired_width(220.0))
                        .changed() && fk != row[col] { row[col] = fk; changed = true; }
                }
                let mut n: u8 = row[4].parse().unwrap_or(1);
                if ui.add(egui::DragValue::new(&mut n).clamp_range(0u8..=255)).changed() {
                    row[4] = n.to_string(); changed = true;
                }
                for col in [5usize, 6] {
                    let mut v: i8 = row[col].parse().unwrap_or(0);
                    if ui.add(egui::DragValue::new(&mut v).clamp_range(-128i8..=127)).changed() {
                        row[col] = v.to_string(); changed = true;
                    }
                }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_trigger_target_readonly(ui, &rows, filter);
}

fn render_trigger_target_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoTriggerTargetRow], filter: RowFilter) {
    grid(ui, "ttgt_ro", 7, |ui| {
        for h in ["entity_id", "trigger_behaviour", "target_ceo", "target_group",
                  "num_to_target", "min_pts", "max_pts"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.label(ccd_reverse::CeoTriggerTargetRow::trigger_behaviour_str(r.trigger_behaviour)
                .unwrap_or("?"));
            ui.monospace(r.target_individual_ceo_entity_id.to_string());
            ui.monospace(r.target_group_entity_id.to_string());
            ui.monospace(r.num_to_target.to_string());
            ui.monospace(r.min_points_applied.to_string());
            ui.monospace(r.max_points_applied.to_string());
            ui.end_row();
        }
    });
}

fn render_effect_list(ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd, _section: &PopulateSection, filter: RowFilter) {
    let rows = match decode_ceo_effect_list_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    grid(ui, "effect_list", 3, |ui| {
        for h in ["entity_id", "effects (count)", "first effect"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.monospace(r.effects.len().to_string());
            if let Some(e) = r.effects.first() {
                ui.monospace(format!(
                    "{} = {} (scope {}, mode {})",
                    slot(e.effect), e.value, slot(e.effect_scope), slot(e.mode),
                ));
            } else {
                ui.label("·");
            }
            ui.end_row();
        }
    });
}

fn render_scripted_permissions(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_scripted_permissions_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x0d, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_scripted_permissions_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_scripted_permissions_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_scripted_permissions_tables").unwrap();
        grid(ui, "sperm", 3, |ui| {
            for h in ["TSV row", "key", "exists_in_location"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..3 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut cur = row[1].clone();
                egui::ComboBox::from_id_source(("sperm_loc", tsv_n)).selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for opt in ["character_ceo_manager", "faction_ceo_manager"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[1] { row[1] = cur; changed = true; }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_scripted_permissions_readonly(ui, &rows, filter);
}

fn render_scripted_permissions_readonly(
    ui: &mut egui::Ui, rows: &[ccd_reverse::CeoScriptedPermissionRow], filter: RowFilter,
) {
    grid(ui, "sperm_ro", 4, |ui| {
        for h in ["entity_id", "exists_in", "permissions", "LPB size"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.label(loc(r.exists_in_location));
            ui.monospace(u32_list(&r.permissions));
            ui.monospace(format!("{} B", r.raw_location_permissions_block.len()));
            ui.end_row();
        }
    });
}

fn render_permissions(ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd, _section: &PopulateSection, filter: RowFilter) {
    let rows = match decode_ceo_permissions_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    grid(ui, "perms", 3, |ui| {
        for h in ["entity_id", "LPB inner rows", "LPB size"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.monospace(r.inner_row_count.to_string());
            ui.monospace(format!("{} B", r.location_permissions_block_size));
            ui.end_row();
        }
    });
}

fn render_ceo(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x09, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceos_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_ceo_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceos_tables").unwrap();
        // 16 cols: TSV row, key, exists_in, category, Δinactive, Δactive,
        // looted, traded, stolen, rarity, unequip, transfer, reequip_lock,
        // equipped_in, Δequipped.
        grid(ui, "ceo", 15, |ui| {
            for h in ["TSV row", "key", "exists_in", "category",
                      "Δinactive", "Δactive", "looted", "traded",
                      "stolen", "rarity", "unequip", "transfer",
                      "reequip_lock", "equipped_in", "Δequipped"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..15 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                // 1 exists_in_location enum (character/faction _ceo_manager)
                let mut cur = row[1].clone();
                egui::ComboBox::from_id_source(("ceo_xin", tsv_n)).selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for opt in ["character_ceo_manager", "faction_ceo_manager"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[1] { row[1] = cur; changed = true; }
                // 2 category FK (text)
                let mut cat = row[2].clone();
                if ui.add(egui::TextEdit::singleline(&mut cat).desired_width(220.0))
                    .changed() && cat != row[2] { row[2] = cat; changed = true; }
                // 5/6 i8 deltas
                for col in [5usize, 6] {
                    let mut v: i8 = row[col].parse().unwrap_or(0);
                    if ui.add(egui::DragValue::new(&mut v).clamp_range(-128i8..=127)).changed() {
                        row[col] = v.to_string(); changed = true;
                    }
                }
                // 8 looted, 10 traded, 11 stolen
                for col in [8usize, 10, 11] {
                    let mut v = row[col] == "true";
                    if ui.checkbox(&mut v, "").changed() {
                        row[col] = if v { "true" } else { "false" }.into(); changed = true;
                    }
                }
                // 12 rarity FK
                let mut rar = row[12].clone();
                if ui.add(egui::TextEdit::singleline(&mut rar).desired_width(100.0))
                    .changed() && rar != row[12] { row[12] = rar; changed = true; }
                // 13 unequip, 14 transfer, 15 reequip_lock
                for col in [13usize, 14, 15] {
                    let mut v = row[col] == "true";
                    if ui.checkbox(&mut v, "").changed() {
                        row[col] = if v { "true" } else { "false" }.into(); changed = true;
                    }
                }
                // 16 equipped_in_location (character/faction _equipment)
                let mut cur = row[16].clone();
                egui::ComboBox::from_id_source(("ceo_eqin", tsv_n)).selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for opt in ["character_equipment", "faction_equipment"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[16] { row[16] = cur; changed = true; }
                // 17 Δequipped
                let mut v: i8 = row[17].parse().unwrap_or(0);
                if ui.add(egui::DragValue::new(&mut v).clamp_range(-128i8..=127)).changed() {
                    row[17] = v.to_string(); changed = true;
                }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_ceo_readonly(ui, &rows, filter);
}

fn render_ceo_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoRow], filter: RowFilter) {
    grid(ui, "ceo_ro", 14, |ui| {
        for h in ["entity_id", "category", "exists_in", "equipped_in",
                  "Δinactive", "Δactive", "Δequipped", "rarity",
                  "looted", "traded", "stolen", "unequip", "transfer", "anti_ceos"] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.monospace(r.category_entity_id.to_string());
            ui.label(loc(r.exists_in_location));
            ui.label(loc(r.equipped_in_location));
            ui.monospace(r.point_change_per_turn_if_inactive.to_string());
            ui.monospace(r.point_change_per_turn_while_active.to_string());
            ui.monospace(r.point_change_per_turn_while_equipped.to_string());
            ui.monospace(r.rarity_entity_id.to_string());
            ui.label(b(r.can_be_looted_post_battle));
            ui.label(b(r.can_be_traded_in_diplomacy));
            ui.label(b(r.can_be_stolen));
            ui.label(b(r.can_be_unequipped));
            ui.label(b(r.can_be_transferred_if_equipped));
            ui.monospace(u32_list(&r.anti_ceos));
            ui.end_row();
        }
    });
}

fn render_initial_data(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_initial_data_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x0e, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_initial_datas_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_initial_data_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_initial_datas_tables").unwrap();
        grid(ui, "init", 3, |ui| {
            for h in ["TSV row", "key", "template_manager"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    for _ in 0..3 { ui.label("·"); } ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut cur = row[1].clone();
                egui::ComboBox::from_id_source(("init_tm", tsv_n)).selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for opt in ["character_ceo_manager", "faction_ceo_manager",
                                    "world_ceo_manager", "only_display"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[1] { row[1] = cur; changed = true; }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_initial_data_readonly(ui, &rows, filter);
}

fn render_initial_data_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoInitialDataRow], filter: RowFilter) {
    fn tm_name(b: u8) -> &'static str {
        match b {
            0 => "character_ceo_manager", 1 => "faction_ceo_manager",
            2 => "world_ceo_manager",     3 => "only_display", _ => "?",
        }
    }
    grid(ui, "init_ro", 3, |ui| {
        for h in ["entity_id", "template_manager", "stages"] { ui.strong(h); }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.label(tm_name(r.template_manager));
            ui.monospace(r.stages.len().to_string());
            ui.end_row();
        }
    });
}

fn render_template_manager(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_template_manager_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x03, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_template_managers_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_template_manager_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_template_managers_tables").unwrap();
        grid(ui, "tmgr", 3, |ui| {
            for h in ["TSV row", "key", "behviour"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    ui.monospace("?"); ui.label("(?)"); ui.label("·"); ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut cur = row[1].clone();
                egui::ComboBox::from_id_source(("tmgr_bhv", tsv_n))
                    .selected_text(&cur).show_ui(ui, |ui| {
                        for opt in ["character_ceo_manager", "faction_ceo_manager",
                                     "world_ceo_manager", "only_display"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[1] { row[1] = cur; changed = true; }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_template_manager_readonly(ui, &rows, filter);
}

fn render_template_manager_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoTemplateManagerRow], filter: RowFilter) {
    fn behviour_name(b: u8) -> &'static str {
        match b {
            0 => "character_ceo_manager", 1 => "faction_ceo_manager",
            2 => "world_ceo_manager",     3 => "only_display", _ => "?",
        }
    }
    grid(ui, "tmgr_ro", 8, |ui| {
        for h in ["entity_id", "behviour", "local limits (cat/ceo/node)",
                  "global limits", "spawn_limits", "spawn_cats", "own_cats", "all_ceos"] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.label(behviour_name(r.behviour));
            let (a, b1, c) = r.local_limit_counts;
            ui.monospace(format!("{a}/{b1}/{c}"));
            let (a, b1, c) = r.global_limit_counts;
            ui.monospace(format!("{a}/{b1}/{c}"));
            ui.monospace(r.spawn_limit_count.to_string());
            ui.monospace(r.supported_spawn_categories.len().to_string());
            ui.monospace(r.supported_own_categories.len().to_string());
            ui.monospace(r.all_ceos.len().to_string());
            ui.end_row();
        }
    });
}

fn render_equipment_manager(
    ui: &mut egui::Ui, bytes: &[u8], parsed: &Ccd,
    _section: &PopulateSection, ceo_db: Option<&mut CeoDb>,
    filter: RowFilter,
) {
    let rows = match decode_ceo_equipment_manager_populate_tree(parsed, bytes) {
        Ok(r) => r, Err(e) => return decode_err(ui, e),
    };
    let tsv_indices: Vec<Option<u32>> = rows.iter()
        .map(|r| tsv_row_for(parsed, 0x05, r.entity_id)).collect();
    if let Some(db) = ceo_db {
        if let Err(e) = db.load_tsv("ceo_equipment_managers_tables") {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("read-only — {e}"));
            return render_equipment_manager_readonly(ui, &rows, filter);
        }
        let mut changed = false;
        let tsv = db.tsvs.get_mut("ceo_equipment_managers_tables").unwrap();
        grid(ui, "eqmgr", 3, |ui| {
            for h in ["TSV row", "key", "exists_in_location"] { ui.strong(h); }
            ui.end_row();
            for (i, _r) in rows.iter().enumerate() {
                if skip_row(filter, i) { continue; }
                let Some(tsv_n) = tsv_indices[i] else {
                    ui.monospace("?"); ui.label("(?)"); ui.label("·"); ui.end_row(); continue;
                };
                let row = &mut tsv.rows[(tsv_n - 1) as usize];
                ui.monospace(tsv_n.to_string());
                ui.label(&row[0]);
                let mut cur = row[1].clone();
                egui::ComboBox::from_id_source(("eqmgr_loc", tsv_n))
                    .selected_text(&cur).show_ui(ui, |ui| {
                        for opt in ["character_equipment", "faction_equipment"] {
                            if ui.selectable_label(cur == opt, opt).clicked() { cur = opt.into(); }
                        }
                    });
                if cur != row[1] { row[1] = cur; changed = true; }
                ui.end_row();
            }
        });
        if changed { db.dirty = true; }
        return;
    }
    render_equipment_manager_readonly(ui, &rows, filter);
}

fn render_equipment_manager_readonly(ui: &mut egui::Ui, rows: &[ccd_reverse::CeoEquipmentManagerRow], filter: RowFilter) {
    grid(ui, "eqmgr_ro", 4, |ui| {
        for h in ["entity_id", "exists_in_location", "to_category_managers", "all_ceos"] {
            ui.strong(h);
        }
        ui.end_row();
        for (i, r) in rows.iter().enumerate() {
            if skip_row(filter, i) { continue; }
            ui.monospace(r.entity_id.to_string());
            ui.label(loc(r.exists_in_location));
            ui.monospace(r.to_category_managers.len().to_string());
            ui.monospace(r.all_ceos.len().to_string());
            ui.end_row();
        }
    });
}

// ---- M6: generic ESF tree renderer -----------------------------------------
//
// Walks any `RecordNode` from the decoded ESF tree, surfacing the
// raw structure RPFM's decoder gives us. Works without per-section
// knowledge — handy for navigation discovery and for any future
// section that doesn't yet have a typed renderer.

fn render_esf_record(ui: &mut egui::Ui, label_prefix: &str, rec: &RecordNode, filter: Option<&str>) {
    // If a filter is active and nothing under this record matches,
    // collapse the whole branch out of view.
    if let Some(q) = filter {
        if !record_matches_filter(rec, q) { return; }
    }
    let total_children: usize = rec.children.iter().map(|g| g.len()).sum();
    let header = format!(
        "{}{} v{} {:?}  groups={} children={}",
        label_prefix, rec.name, rec.version, rec.record_flags,
        rec.children.len(), total_children,
    );
    egui::CollapsingHeader::new(header)
        .id_source(format!("esf:{:08x}", rec.header_start))
        .default_open(filter.is_some())  // when filtering, open matched branches by default
        .show(ui, |ui| {
            for (gi, group) in rec.children.iter().enumerate() {
                if filter.is_some_and(|q| !group_matches_filter(group, q)) { continue; }
                let group_label = if rec.children.len() > 1 {
                    format!("group {} ({} children)", gi, group.len())
                } else {
                    format!("{} children", group.len())
                };
                egui::CollapsingHeader::new(group_label)
                    .id_source(format!("esf:{:08x}:g{}", rec.header_start, gi))
                    .default_open(rec.children.len() <= 4 || filter.is_some())
                    .show(ui, |ui| {
                        // Cap per-group children rendered to avoid
                        // dropping thousands of rows into the UI. User
                        // can drill into individual records as deep
                        // as the tree goes — egui collapsibles are
                        // lazy so closed branches don't compute.
                        const CHILD_RENDER_CAP: usize = 200;
                        let mut shown = 0usize;
                        for (ci, child) in group.iter().enumerate() {
                            if filter.is_some_and(|q| !node_matches_filter(child, q)) { continue; }
                            render_esf_node(ui, &format!("[{ci}] "), child, filter);
                            shown += 1;
                            if shown >= CHILD_RENDER_CAP { break; }
                        }
                        if group.len() > CHILD_RENDER_CAP {
                            ui.colored_label(egui::Color32::LIGHT_GRAY,
                                format!("... ({} more)", group.len() - CHILD_RENDER_CAP));
                        }
                    });
            }
        });
}

fn render_esf_node(ui: &mut egui::Ui, label_prefix: &str, node: &NodeType, filter: Option<&str>) {
    match node {
        NodeType::Record(r) => render_esf_record(ui, label_prefix, r, filter),
        other => {
            ui.monospace(format!("{}{}", label_prefix, esf_value_label(other)));
        }
    }
}

// ---- ESF filter predicates -------------------------------------------------

/// True iff anything in the record (name, descendant Ascii, descendant
/// record names) contains the query substring (case-insensitive).
fn record_matches_filter(rec: &RecordNode, q: &str) -> bool {
    if rec.name.to_lowercase().contains(q) { return true; }
    rec.children.iter().any(|g| group_matches_filter(g, q))
}

fn group_matches_filter(group: &[NodeType], q: &str) -> bool {
    group.iter().any(|n| node_matches_filter(n, q))
}

fn node_matches_filter(node: &NodeType, q: &str) -> bool {
    match node {
        NodeType::Ascii(s) => s.to_lowercase().contains(q),
        NodeType::Utf16(s) => s.to_lowercase().contains(q),
        NodeType::AsciiArray(arr) => arr.iter().any(|s| s.to_lowercase().contains(q)),
        NodeType::Utf16Array(arr) => arr.iter().any(|s| s.to_lowercase().contains(q)),
        NodeType::Record(r) => record_matches_filter(r, q),
        _ => false,
    }
}

fn esf_value_label(n: &NodeType) -> String {
    match n {
        NodeType::Invalid          => "Invalid".into(),
        NodeType::Bool(b)          => format!("Bool({})", b.value),
        NodeType::I8(v)            => format!("I8({})", v),
        NodeType::I16(v)           => format!("I16({})", v),
        NodeType::I32(v)           => format!("I32({})", v.value),
        NodeType::I64(v)           => format!("I64({})", v),
        NodeType::U8(v)            => format!("U8({})", v),
        NodeType::U16(v)           => format!("U16({})", v),
        NodeType::U32(v)           => format!("U32({})", v.value),
        NodeType::U64(v)           => format!("U64({})", v),
        NodeType::F32(v)           => format!("F32({})", v.value),
        NodeType::F64(v)           => format!("F64({})", v),
        NodeType::Coord2d(c)       => format!("Coord2d({}, {})", c.x, c.y),
        NodeType::Coord3d(c)       => format!("Coord3d({}, {}, {})", c.x, c.y, c.z),
        NodeType::Utf16(s)         => format!("Utf16({:?})", s),
        NodeType::Ascii(s)         => format!("Ascii({:?})", s),
        NodeType::Angle(v)         => format!("Angle({})", v),
        NodeType::Unknown21(v)     => format!("Unknown21({})", v),
        NodeType::Unknown23(v)     => format!("Unknown23({})", v),
        NodeType::Unknown24(v)     => format!("Unknown24({})", v),
        NodeType::Unknown25(v)     => format!("Unknown25({})", v),
        NodeType::Unknown26(v)     => format!("Unknown26({} bytes)", v.len()),
        NodeType::BoolArray(v)     => format!("BoolArray(len={})", v.len()),
        NodeType::I8Array(v)       => format!("I8Array(len={})", v.len()),
        NodeType::I16Array(v)      => format!("I16Array(len={})", v.len()),
        NodeType::I32Array(v)      => format!("I32Array(len={})", v.value.len()),
        NodeType::I64Array(v)      => format!("I64Array(len={})", v.len()),
        NodeType::U8Array(v)       => format!("U8Array(len={})", v.len()),
        NodeType::U16Array(v)      => format!("U16Array(len={})", v.len()),
        NodeType::U32Array(v)      => format!("U32Array(len={})", v.value.len()),
        NodeType::U64Array(v)      => format!("U64Array(len={})", v.len()),
        NodeType::F32Array(v)      => format!("F32Array(len={})", v.len()),
        NodeType::F64Array(v)      => format!("F64Array(len={})", v.len()),
        NodeType::Coord2dArray(v)  => format!("Coord2dArray(len={})", v.len()),
        NodeType::Coord3dArray(v)  => format!("Coord3dArray(len={})", v.len()),
        NodeType::Utf16Array(v)    => format!("Utf16Array(len={})", v.len()),
        NodeType::AsciiArray(v)    => format!("AsciiArray(len={})", v.len()),
        NodeType::AngleArray(v)    => format!("AngleArray(len={})", v.len()),
        NodeType::Record(r)        => format!("Record `{}`", r.name),
    }
}

// ---- Full ESF tree explorer (RPFM-style) -----------------------------------
//
// Single unified collapsible tree of the entire .ccd. Each top-level
// record (CEO_DATA_TIMESTAMP, the 17 CREATE / 17 POPULATE sections,
// 2 MANAGER_LOOKUP_SECTIONs) is expandable, and each group within a
// record is labelled by its leading-Ascii key (matching how RPFM
// displays Total War ESF files) — so users see `3k_main_ceo_category_*`
// directly instead of `Ascii("...")` wrapper noise.

fn render_full_esf_tree(ui: &mut egui::Ui, parsed: &Ccd, filter: Option<&str>) {
    let root = match &parsed.esf_tree.root_node {
        NodeType::Record(r) => r,
        _ => { ui.label("ESF root is not a Record."); return; }
    };
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::CollapsingHeader::new(&root.name)
            .id_source("full_tree:root")
            .default_open(true)
            .show(ui, |ui| {
                for group in &root.children {
                    for child in group {
                        if filter.is_some_and(|q| !node_matches_filter(child, q)) { continue; }
                        render_tree_entry(ui, child, filter);
                    }
                }
            });
    });
}

/// One entry in the full tree. Records become collapsibles labelled
/// by their key (if first child is Ascii) or by their record name
/// (otherwise). Primitive nodes show inline as `value`.
fn render_tree_entry(ui: &mut egui::Ui, node: &NodeType, filter: Option<&str>) {
    if filter.is_some_and(|q| !node_matches_filter(node, q)) { return; }
    match node {
        NodeType::Record(r) => {
            // Pick a display label:
            // - If the record has exactly one group, AND that group's
            //   first child is an Ascii string, use the string (this
            //   is the "row identifier" pattern used throughout the
            //   .ccd for keyed rows in CEO_*_TABLE_* sections).
            // - Otherwise use the record's name.
            let label = pick_record_label(r);
            // Skip the collapsing wrapper for leaf-shaped records
            // (those with 0 children) — render as plain monospace.
            let total_children: usize = r.children.iter().map(|g| g.len()).sum();
            if total_children == 0 {
                ui.monospace(label);
                return;
            }
            egui::CollapsingHeader::new(label)
                .id_source(format!("full_tree:rec:{:08x}", r.header_start))
                .default_open(filter.is_some())  // open matching branches when filtering
                .show(ui, |ui| {
                    for (gi, group) in r.children.iter().enumerate() {
                        if filter.is_some_and(|q| !group_matches_filter(group, q)) { continue; }
                        if r.children.len() > 1 {
                            // Multi-group records (NESTED_BLOCKS rows):
                            // each group is one keyed entry. Render
                            // each group as its own entry by recursing
                            // into the group's children.
                            render_tree_group(ui, gi, group, r.header_start, filter);
                        } else {
                            // Single-group record: just render the
                            // children directly under the header.
                            for child in group {
                                if filter.is_some_and(|q| !node_matches_filter(child, q)) { continue; }
                                render_tree_entry(ui, child, filter);
                            }
                        }
                    }
                });
        }
        other => {
            ui.monospace(esf_value_bare(other));
        }
    }
}

/// One group inside a multi-group record. The group's first Ascii
/// child (if any) is the entry's key; the rest of the children sit
/// inside a collapsing region.
///
/// Special cases for discoverability:
/// - `[Ascii(key), primitive]` → render as `key   value` inline,
///   no nesting (CREATE entity↔val mappings, simple lookups).
/// - `[Ascii(key), Record(inner)]` → the "key" collapsible expands
///   directly to the inner record's children (skip the redundant
///   inner-record wrapper layer).
fn render_tree_group(ui: &mut egui::Ui, gi: usize, group: &[NodeType], record_addr: usize, filter: Option<&str>) {
    if filter.is_some_and(|q| !group_matches_filter(group, q)) { return; }
    let key = group.first().and_then(|n| match n {
        NodeType::Ascii(s) => Some(s.clone()),
        _ => None,
    });
    let label = key.clone().unwrap_or_else(|| format!("group {}", gi));

    // Leaf-only group → plain label.
    if group.len() <= 1 {
        ui.monospace(label);
        return;
    }

    // Special: `[Ascii(key), primitive]` — render inline on one
    // line so the user doesn't have to expand to see the value.
    // The arrow target shows just the value (no `U32(...)` wrapper),
    // since the key already establishes what we're looking at.
    if key.is_some() && group.len() == 2 && !matches!(group[1], NodeType::Record(_)) {
        ui.monospace(format!("{}   →   {}", label, esf_value_bare(&group[1])));
        return;
    }

    egui::CollapsingHeader::new(label)
        .id_source(format!("full_tree:grp:{:08x}:{}", record_addr, gi))
        .default_open(filter.is_some())
        .show(ui, |ui| {
            // Skip child[0] if it was the key we already used as label.
            let skip_first = key.is_some();

            // Special: if the remaining child is a single inner Record
            // (the common `[Ascii(key), Record(data_section)]` pattern),
            // inline its children directly under our header — saves
            // the user an extra click into a wrapper they don't care
            // about.
            let remaining: Vec<&NodeType> = group.iter().enumerate()
                .filter(|(ci, _)| !(skip_first && *ci == 0))
                .map(|(_, n)| n).collect();
            if let [NodeType::Record(inner)] = remaining.as_slice() {
                // Skip the wrapper, render the inner record's children
                // straight here. If the inner record has nested blocks
                // (multi-group), keep them grouped so each entry stays
                // identifiable.
                if inner.children.len() == 1 {
                    for child in &inner.children[0] {
                        if filter.is_some_and(|q| !node_matches_filter(child, q)) { continue; }
                        render_tree_entry(ui, child, filter);
                    }
                } else {
                    for (igi, igroup) in inner.children.iter().enumerate() {
                        render_tree_group(ui, igi, igroup, inner.header_start, filter);
                    }
                }
                return;
            }

            for child in remaining {
                if filter.is_some_and(|q| !node_matches_filter(child, q)) { continue; }
                render_tree_entry(ui, child, filter);
            }
        });
}

fn pick_record_label(r: &RecordNode) -> String {
    // Try to find a useful key inside this record's children.
    if r.children.len() == 1 {
        if let Some(NodeType::Ascii(s)) = r.children[0].first() {
            return s.clone();
        }
    }
    r.name.clone()
}

/// Bare-value formatter: just the value as a string, with no
/// `Type(...)` wrapper. Used on the right side of `key → value`
/// pairs where the key already implies the field's context. For
/// composite/array values where the size matters, retains a short
/// type prefix (e.g. `[5 u32s]`).
fn esf_value_bare(n: &NodeType) -> String {
    match n {
        NodeType::Bool(b)          => b.value.to_string(),
        NodeType::I8(v)            => v.to_string(),
        NodeType::I16(v)           => v.to_string(),
        NodeType::I32(v)           => v.value.to_string(),
        NodeType::I64(v)           => v.to_string(),
        NodeType::U8(v)            => v.to_string(),
        NodeType::U16(v)           => v.to_string(),
        NodeType::U32(v)           => v.value.to_string(),
        NodeType::U64(v)           => v.to_string(),
        NodeType::F32(v)           => v.value.to_string(),
        NodeType::F64(v)           => v.to_string(),
        NodeType::Coord2d(c)       => format!("({}, {})", c.x, c.y),
        NodeType::Coord3d(c)       => format!("({}, {}, {})", c.x, c.y, c.z),
        NodeType::Utf16(s)         => s.clone(),
        NodeType::Ascii(s)         => s.clone(),
        NodeType::Angle(v)         => v.to_string(),
        NodeType::Unknown21(v)     => v.to_string(),
        NodeType::Unknown23(v)     => v.to_string(),
        NodeType::Unknown24(v)     => v.to_string(),
        NodeType::Unknown25(v)     => v.to_string(),
        NodeType::Unknown26(v)     => format!("[{} bytes]", v.len()),
        NodeType::BoolArray(v)     => format!("[{} bools]", v.len()),
        NodeType::I8Array(v)       => format!("[{} i8s]", v.len()),
        NodeType::I16Array(v)      => format!("[{} i16s]", v.len()),
        NodeType::I32Array(v)      => format!("[{} i32s]", v.value.len()),
        NodeType::I64Array(v)      => format!("[{} i64s]", v.len()),
        NodeType::U8Array(v)       => format!("[{} u8s]", v.len()),
        NodeType::U16Array(v)      => format!("[{} u16s]", v.len()),
        NodeType::U32Array(v)      => format!("[{} u32s]", v.value.len()),
        NodeType::U64Array(v)      => format!("[{} u64s]", v.len()),
        NodeType::F32Array(v)      => format!("[{} f32s]", v.len()),
        NodeType::F64Array(v)      => format!("[{} f64s]", v.len()),
        NodeType::Coord2dArray(v)  => format!("[{} 2d coords]", v.len()),
        NodeType::Coord3dArray(v)  => format!("[{} 3d coords]", v.len()),
        NodeType::Utf16Array(v)    => format!("[{} utf16 strings]", v.len()),
        NodeType::AsciiArray(v)    => format!("[{} ascii strings]", v.len()),
        NodeType::AngleArray(v)    => format!("[{} angles]", v.len()),
        NodeType::Record(r)        => format!("Record `{}`", r.name),
        NodeType::Invalid          => "(invalid)".into(),
    }
}

// ---- Search ---------------------------------------------------------------

/// Walk every POPULATE section's tree and collect (table_idx, key,
/// child_index) for keys whose case-insensitive substring matches
/// `query_lower`. Capped at `limit` hits across all sections.
fn collect_search_hits(parsed: &Ccd, query_lower: &str, limit: usize) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    // The 17 POPULATE record names in pool order.
    const POPULATES: &[(u8, &str)] = &[
        (0x13, "CEO_CATEGORY_TABLE_POPULATE"),
        (0x15, "CEO_TEMPLATE_MANAGER_TABLE_POPULATE"),
        (0x1c, "PERMISSIONS_TABLE_POPULATE"),
        (0x20, "CEO_EQUIPMENT_MANAGER_TABLE_POPULATE"),
        (0x22, "CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_POPULATE"),
        (0x24, "EQUIPPED_SET_BONUS_TABLE_POPULATE"),
        (0x27, "CEO_GROUP_TABLE_POPULATE"),
        (0x2a, "CEO_TABLE_POPULATE"),
        (0x2e, "SPAWNER_TABLE_POPULATE"),
        (0x32, "CEO_THRESHOLD_TABLE_POPULATE"),
        (0x36, "CEO_NODE_TABLE_POPULATE"),
        (0x38, "SCRIPTED_PERMISSIONS_TABLE_POPULATE"),
        (0x3a, "INITAL_CEO_TABLE_POPULATE"),
        (0x41, "TRIGGER_TARGET_TABLE_POPULATE"),
        (0x43, "TRIGGER_TABLE_POPULATE"),
        (0x45, "EFFECTS_LIST_TABLE_POPULATE"),
        (0x48, "RARITY_TABLE_POPULATE"),
    ];
    for (table_idx, name) in POPULATES {
        let Some(rec) = parsed.populate_record(name) else { continue; };
        for (i, group) in rec.children.iter().enumerate() {
            let Some(NodeType::Ascii(k)) = group.first() else { continue; };
            if k.to_lowercase().contains(query_lower) {
                hits.push(SearchHit {
                    table_idx: *table_idx,
                    key: k.clone(),
                    child_index: i,
                });
                if hits.len() >= limit { return hits; }
            }
        }
    }
    hits
}

/// Compute the set of child indices (= row indices) whose Ascii key
/// matches the search query for a specific POPULATE section. Returns
/// `None` when search is empty (i.e. show all rows).
fn matching_rows_for_section(
    parsed: &Ccd, table_idx: u8, query: &str,
) -> Option<std::collections::HashSet<usize>> {
    if query.is_empty() { return None; }
    let name = marker_name_for(table_idx);
    let rec = parsed.populate_record(&name)?;
    let q = query.to_lowercase();
    let mut set = std::collections::HashSet::new();
    for (i, group) in rec.children.iter().enumerate() {
        if let Some(NodeType::Ascii(k)) = group.first() {
            if k.to_lowercase().contains(&q) {
                set.insert(i);
            }
        }
    }
    Some(set)
}

// ---- Extract tab ----------------------------------------------------------

/// Static per-table category. Used to assign an `ExtractStatus` without
/// reading the reference dir, and to short-circuit the row-comparison
/// for tables where we already know the gap origin.
fn extract_category(table_name: &str) -> ExtractStatus {
    match table_name {
        // Near-perfect (documented gaps).
        "ceos_tables"
            => ExtractStatus::NearPerfect("2 rows' turns_to_expire stored in trailer super-section, not c0_2a"),
        "ceo_anti_ceo_pairs_tables"
            => ExtractStatus::NearPerfect("4 pairs reversed (asskit picks non-alpha direction for 4 of 247)"),
        "ceo_group_ceos_tables"
            => ExtractStatus::NearPerfect("asskit collapses (group, ceo) duplicates in the binary"),
        "ceo_group_spawners_tables"
            => ExtractStatus::NearPerfect("asskit dedup"),
        "ceo_scripted_permissions_to_permissions_tables"
            => ExtractStatus::NearPerfect("asskit dedup"),
        "ceo_template_manager_ceo_limits_tables"
            => ExtractStatus::NearPerfect("asskit dedup"),
        "ceo_trigger_to_trigger_targets_tables"
            => ExtractStatus::NearPerfect("process_order_priority not in c0_43; emitted as 0"),
        // Display-string-only diffs (loc-key vs resolved name).
        "ceo_categories_tables"
            => ExtractStatus::DisplayDiff("title is a loc-key in binary; reference resolves it"),
        "ceo_equipped_set_bonuses_tables"
            => ExtractStatus::DisplayDiff("title/description are loc-keys; reference resolves them"),
        "ceo_nodes_tables"
            => ExtractStatus::DisplayDiff("title/description blank per spec; icon loc-keys differ"),
        "ceo_rarities_tables"
            => ExtractStatus::DisplayDiff("rarity_name is loc-key; reference has display name"),
        "ceo_triggers_tables"
            => ExtractStatus::DisplayDiff("payload_description blank per spec; reference has HIDDEN:… strings"),
        // Header-only (decode deferred or source-data lost).
        "ceo_permissions_groups_tables"
            => ExtractStatus::HeaderOnly("c0_1c LOCATION_PERMISSIONS_BLOCK bitfield decode deferred"),
        "ceo_template_manager_all_possible_ceos_tables"
            => ExtractStatus::HeaderOnly("binary stores expanded ceo list; group keys lost"),
        "ceo_equipment_manager_all_possible_ceos_tables"
            => ExtractStatus::HeaderOnly("binary stores expanded ceo list; group keys lost"),
        // Empty by design (0 rows in reference).
        "ceo_can_equip_requirements_tables"
        | "ceo_spawner_can_spawn_requirements_tables"
        | "ceo_trigger_target_requirements_tables"
            => ExtractStatus::Empty,
        // c0_3a synth-key junctions: data captured but stage_keys synthesized
        // because ceo_initial_data_stages_tables is Category A (not in .ccd).
        // Over-emit by 2-660× expected — content matches at the unique-tuple level.
        "ceo_initial_data_active_ceos_tables"
            => ExtractStatus::NearPerfect("synth stage_keys + per-stage inline duplication (content matches)"),
        "ceo_initial_data_active_spawners_tables"
            => ExtractStatus::NearPerfect("synth stage_keys; 668× over-emit (content matches)"),
        "ceo_initial_data_equipments_tables"
            => ExtractStatus::NearPerfect("synth stage_keys + per-stage inline duplication (content matches)"),
        "ceo_initial_data_triggers_tables"
            => ExtractStatus::NearPerfect("synth stage_keys; 29× over-emit (content matches); priority=0"),
        // Everything else is expected to match perfectly.
        _ => ExtractStatus::Perfect,
    }
}

/// Auto_id (first column) is generated client-side from a counter, so
/// reference and ours will never match on that column. For diff
/// purposes we strip it from these tables before comparing.
fn has_auto_id_column(table_name: &str) -> bool {
    matches!(table_name,
        "ceo_group_ceos_tables" | "ceo_effect_list_to_effects_tables"
        | "ceo_anti_ceo_pairs_tables" | "ceo_group_spawners_tables"
        | "ceo_equipped_set_bonus_ceos_tables"
        | "ceo_scripted_permissions_to_permissions_tables"
        | "ceo_threshold_nodes_tables" | "ceo_trigger_to_trigger_targets_tables"
        | "ceo_template_manager_supported_categories_tables"
        | "ceo_template_manager_ceo_limits_tables"
        | "ceo_template_manager_ceo_spawn_limits_tables"
        | "ceo_equipment_manager_to_category_managers_tables"
        | "ceo_template_manager_campaign_lookups_tables"
        | "ceo_equipment_manager_campaign_lookups_tables"
        | "ceo_can_equip_requirements_tables"
        | "ceo_spawner_can_spawn_requirements_tables"
        | "ceo_trigger_target_requirements_tables"
        | "ceo_template_manager_all_possible_ceos_tables"
        | "ceo_permissions_groups_tables"
    )
}

/// One row in the 39-table extract spec: (table_name, run-emitter closure).
/// The closure is invoked with the parsed `Ccd` and original bytes;
/// returns the TSV text on success.
type EmitFn = fn(&Ccd, &[u8]) -> anyhow::Result<String>;

fn all_emitters() -> Vec<(&'static str, EmitFn)> {
    macro_rules! by_parsed {
        ($f:ident) => { |p: &Ccd, _b: &[u8]| $f(p) };
    }
    macro_rules! by_both {
        ($f:ident) => { |p: &Ccd, b: &[u8]| $f(p, b) };
    }
    vec![
        ("ceo_categories_tables",                              by_parsed!(emit_ceo_categories_tsv)),
        ("ceo_equipped_set_bonuses_tables",                    by_parsed!(emit_ceo_equipped_set_bonuses_tsv)),
        ("ceo_equipment_category_managers_tables",             by_parsed!(emit_ceo_equipment_category_managers_tsv)),
        ("ceo_group_ceos_tables",                              by_parsed!(emit_ceo_group_ceos_tsv)),
        ("ceos_tables",                                        by_parsed!(emit_ceos_tsv)),
        ("ceo_thresholds_tables",                              by_parsed!(emit_ceo_thresholds_tsv)),
        ("ceo_nodes_tables",                                   by_parsed!(emit_ceo_nodes_tsv)),
        ("ceo_scripted_permissions_tables",                    by_parsed!(emit_ceo_scripted_permissions_tsv)),
        ("ceo_effect_list_to_effects_tables",                  by_parsed!(emit_ceo_effect_list_to_effects_tsv)),
        ("ceo_triggers_tables",                                by_parsed!(emit_ceo_triggers_tsv)),
        ("ceo_trigger_targets_tables",                         by_parsed!(emit_ceo_trigger_targets_tsv)),
        ("ceo_spawners_tables",                                by_parsed!(emit_ceo_spawners_tsv)),
        ("ceo_rarities_tables",                                by_parsed!(emit_ceo_rarities_tsv_from_tree)),
        ("ceo_groups_tables",                                  by_parsed!(emit_ceo_groups_tsv)),
        ("ceo_permissions_tables",                             by_parsed!(emit_ceo_permissions_tsv)),
        ("ceo_effect_lists_tables",                            by_parsed!(emit_ceo_effect_lists_tsv)),
        ("ceo_can_equip_requirements_tables",                  by_parsed!(emit_ceo_can_equip_requirements_tsv)),
        ("ceo_spawner_can_spawn_requirements_tables",          by_parsed!(emit_ceo_spawner_can_spawn_requirements_tsv)),
        ("ceo_trigger_target_requirements_tables",             by_parsed!(emit_ceo_trigger_target_requirements_tsv)),
        ("ceo_anti_ceo_pairs_tables",                          by_parsed!(emit_ceo_anti_ceo_pairs_tsv)),
        ("ceo_group_spawners_tables",                          by_parsed!(emit_ceo_group_spawners_tsv)),
        ("ceo_equipped_set_bonus_ceos_tables",                 by_parsed!(emit_ceo_equipped_set_bonus_ceos_tsv)),
        ("ceo_scripted_permissions_to_permissions_tables",     by_parsed!(emit_ceo_scripted_permissions_to_permissions_tsv)),
        ("ceo_equipped_set_bonus_effect_bundles_tables",       by_parsed!(emit_ceo_equipped_set_bonus_effect_bundles_tsv)),
        ("ceo_threshold_nodes_tables",                         by_parsed!(emit_ceo_threshold_nodes_tsv)),
        ("ceo_trigger_to_trigger_targets_tables",              by_parsed!(emit_ceo_trigger_to_trigger_targets_tsv)),
        ("ceo_template_managers_tables",                       by_parsed!(emit_ceo_template_managers_tsv)),
        ("ceo_template_manager_types_tables",                  by_parsed!(emit_ceo_template_manager_types_tsv)),
        ("ceo_equipment_managers_tables",                      by_parsed!(emit_ceo_equipment_managers_tsv)),
        ("ceo_equipment_manager_types_tables",                 by_parsed!(emit_ceo_equipment_manager_types_tsv)),
        ("ceo_template_manager_supported_categories_tables",   by_parsed!(emit_ceo_template_manager_supported_categories_tsv)),
        ("ceo_template_manager_all_possible_ceos_tables",      by_parsed!(emit_ceo_template_manager_all_possible_ceos_tsv)),
        ("ceo_equipment_manager_to_category_managers_tables",  by_parsed!(emit_ceo_equipment_manager_to_category_managers_tsv)),
        ("ceo_equipment_manager_all_possible_ceos_tables",     by_parsed!(emit_ceo_equipment_manager_all_possible_ceos_tsv)),
        ("ceo_template_manager_ceo_limits_tables",             by_parsed!(emit_ceo_template_manager_ceo_limits_tsv)),
        ("ceo_template_manager_ceo_spawn_limits_tables",       by_parsed!(emit_ceo_template_manager_ceo_spawn_limits_tsv)),
        ("ceo_template_manager_campaign_lookups_tables",       by_both!(emit_ceo_template_manager_campaign_lookups_tsv)),
        ("ceo_equipment_manager_campaign_lookups_tables",      by_both!(emit_ceo_equipment_manager_campaign_lookups_tsv)),
        ("ceo_permissions_groups_tables",                      by_parsed!(emit_ceo_permissions_groups_tsv)),
        // c0_3a INITAL_CEO: parent + stages list + to_stages junction
        // + 5 stage-template junctions (synth stage keys round-trip
        // byte-perfect through tsv_to_ccd).
        ("ceo_initial_datas_tables",                           by_both!(emit_ceo_initial_datas_tsv)),
        ("ceo_initial_data_stages_tables",                     by_both!(emit_ceo_initial_data_stages_tsv)),
        ("ceo_initial_data_to_stages_tables",                  by_both!(emit_ceo_initial_data_to_stages_tsv)),
        ("ceo_initial_data_active_ceos_tables",                by_both!(emit_ceo_initial_data_active_ceos_tsv)),
        ("ceo_initial_data_active_spawners_tables",            by_both!(emit_ceo_initial_data_active_spawners_tsv)),
        ("ceo_initial_data_equipments_tables",                 by_both!(emit_ceo_initial_data_equipments_tsv)),
        ("ceo_initial_data_triggers_tables",                   by_both!(emit_ceo_initial_data_triggers_tsv)),
        ("ceo_initial_data_scripted_permissions_tables",       by_both!(emit_ceo_initial_data_scripted_permissions_tsv)),
    ]
}

/// Count data rows in a TSV (`data__.tsv` has a 2-line header).
fn count_data_rows(tsv_text: &str) -> usize {
    tsv_text.lines().skip(2).filter(|l| !l.trim().is_empty()).count()
}

/// Read a TSV body, strip optional auto_id column, return sorted unique rows.
fn read_body_sorted(path: &Path, strip_first_col: bool) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new(); };
    let mut rows: Vec<String> = text.lines()
        .skip(2)
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            if strip_first_col {
                match l.find('\t') {
                    Some(i) => l[i + 1..].to_string(),
                    None => l.to_string(),
                }
            } else {
                l.to_string()
            }
        })
        .collect();
    rows.sort();
    rows
}

/// Count matching rows between two sorted vectors (set-intersection).
fn count_matches(a: &[String], b: &[String]) -> usize {
    let mut i = 0;
    let mut j = 0;
    let mut m = 0;
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Equal => { m += 1; i += 1; j += 1; }
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
        }
    }
    m
}

/// Run all 39 emitters, write the TSVs, and compute per-table comparison
/// stats against the reference dir (if provided). Returns one
/// `ExtractResult` per table in spec order.
fn run_extract(
    parsed: &Ccd, bytes: &[u8],
    out_dir: &Path, reference_dir: Option<&Path>,
) -> Vec<ExtractResult> {
    let mut results = Vec::with_capacity(40);
    for (table_name, emit_fn) in all_emitters() {
        let dir = out_dir.join(table_name);
        let path = dir.join("data__.tsv");
        let category = extract_category(table_name);
        match emit_fn(parsed, bytes) {
            Ok(tsv_text) => {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(&path, &tsv_text);
                let rows_emitted = count_data_rows(&tsv_text);
                let (rows_in_ref, matched, status) = if let Some(ref_dir) = reference_dir {
                    let ref_path = ref_dir.join(table_name).join("data__.tsv");
                    if ref_path.exists() {
                        let strip = has_auto_id_column(table_name);
                        let ours = read_body_sorted(&path, strip);
                        let refr = read_body_sorted(&ref_path, strip);
                        let n_ref = refr.len();
                        let matched = count_matches(&ours, &refr);
                        // Status: prefer the static category, unless reference
                        // shows perfect match where category said otherwise.
                        let status = if matches!(category, ExtractStatus::Empty) {
                            ExtractStatus::Empty
                        } else if ours.len() == n_ref && matched == n_ref {
                            ExtractStatus::Perfect
                        } else {
                            category
                        };
                        (Some(n_ref), Some(matched), status)
                    } else {
                        (None, None, ExtractStatus::NoReference("table not in reference dir"))
                    }
                } else {
                    (None, None, match category {
                        ExtractStatus::Perfect => ExtractStatus::NoReference("expected PERFECT"),
                        other => other,
                    })
                };
                results.push(ExtractResult {
                    table_name: table_name.to_string(),
                    output_path: path, rows_emitted, rows_in_ref,
                    matched_rows: matched, status, error: None,
                });
            }
            Err(e) => {
                results.push(ExtractResult {
                    table_name: table_name.to_string(),
                    output_path: path, rows_emitted: 0, rows_in_ref: None,
                    matched_rows: None, status: ExtractStatus::Error,
                    error: Some(format!("{e:#}")),
                });
            }
        }
    }
    results
}

fn render_extract_panel(ui: &mut egui::Ui, app: &mut App) {
    ui.heading("Extract .ccd → source TSVs");
    ui.label("Decodes the loaded .ccd back into the 39 in-scope ceo_db TSV tables.");
    ui.add_space(6.0);

    let loaded_path = app.loaded.as_ref().map(|l| l.path.clone());
    egui::Grid::new("extract_pickers").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Input .ccd:");
        match &loaded_path {
            Some(p) => { ui.monospace(p.display().to_string()); }
            None    => { ui.colored_label(egui::Color32::YELLOW, "(none — open via toolbar)"); }
        }
        ui.label("");
        ui.end_row();

        ui.label("Output dir:");
        match &app.extract.out_dir {
            Some(p) => { ui.monospace(p.display().to_string()); }
            None    => { ui.label("(not chosen)"); }
        }
        if ui.button("Choose…").clicked() {
            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                app.extract.out_dir = Some(d);
            }
        }
        ui.end_row();

        ui.label("Reference ceo_db (optional):");
        match &app.extract.reference_dir {
            Some(p) => { ui.monospace(p.display().to_string()); }
            None    => { ui.label("(no comparison)"); }
        }
        ui.horizontal(|ui| {
            if ui.button("Choose…").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    app.extract.reference_dir = Some(d);
                }
            }
            if app.extract.reference_dir.is_some()
                && ui.small_button("✕").on_hover_text("Forget reference dir").clicked()
            {
                app.extract.reference_dir = None;
            }
        });
        ui.end_row();
    });

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let can_extract = app.loaded.is_some() && app.extract.out_dir.is_some();
        if ui.add_enabled(can_extract, egui::Button::new("Extract all 39 TSVs"))
            .on_hover_text("Runs every emitter, writes <out>/<table>/data__.tsv, then audits vs reference if set")
            .clicked()
        {
            let loaded = app.loaded.as_ref().unwrap();
            let out_dir = app.extract.out_dir.clone().unwrap();
            let ref_dir = app.extract.reference_dir.clone();
            app.extract.results = run_extract(
                &loaded.parsed, &loaded.bytes,
                &out_dir, ref_dir.as_deref(),
            );
            let perfect = app.extract.results.iter()
                .filter(|r| matches!(r.status, ExtractStatus::Perfect)).count();
            app.status = Some(format!(
                "Extracted {} tables ({} PERFECT) to {}",
                app.extract.results.len(), perfect, out_dir.display(),
            ));
        }
        if !app.extract.results.is_empty() && ui.button("Open output dir").clicked() {
            if let Some(d) = &app.extract.out_dir {
                let _ = open::that_detached(d);
            }
        }
    });

    if app.extract.results.is_empty() {
        ui.add_space(12.0);
        ui.label("(extract has not run yet)");
        return;
    }

    ui.add_space(8.0);
    ui.separator();
    render_extract_summary(ui, &app.extract.results);
    ui.separator();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("extract_results")
            .num_columns(5)
            .striped(true)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                ui.strong("Table");
                ui.strong("Rows out");
                ui.strong("Ref");
                ui.strong("Status");
                ui.strong("Detail");
                ui.end_row();
                for r in &app.extract.results {
                    if ui.link(&r.table_name)
                        .on_hover_text("Open the emitted TSV in the system viewer")
                        .clicked()
                    {
                        let _ = open::that_detached(&r.output_path);
                    }
                    ui.monospace(r.rows_emitted.to_string());
                    let ref_label = match (r.matched_rows, r.rows_in_ref) {
                        (Some(m), Some(n)) if m == n && r.rows_emitted == n => format!("{n}"),
                        (Some(m), Some(n)) => format!("{m}/{n}"),
                        (_, Some(n)) => format!("{n}"),
                        _ => "—".into(),
                    };
                    ui.monospace(ref_label);
                    ui.colored_label(r.status.color(), r.status.label());
                    let detail = match &r.error {
                        Some(e) => e.as_str(),
                        None => r.status.detail(),
                    };
                    ui.label(detail);
                    ui.end_row();
                }
            });
    });
}

fn render_extract_summary(ui: &mut egui::Ui, results: &[ExtractResult]) {
    let mut perfect = 0;
    let mut near = 0;
    let mut display = 0;
    let mut header = 0;
    let mut empty = 0;
    let mut errors = 0;
    let mut total_rows = 0usize;
    let mut total_ref  = 0usize;
    for r in results {
        match r.status {
            ExtractStatus::Perfect        => perfect += 1,
            ExtractStatus::NearPerfect(_) => near    += 1,
            ExtractStatus::DisplayDiff(_) => display += 1,
            ExtractStatus::HeaderOnly(_)  => header  += 1,
            ExtractStatus::Empty          => empty   += 1,
            ExtractStatus::Error          => errors  += 1,
            ExtractStatus::NoReference(_) => {}
        }
        total_rows += r.rows_emitted;
        if let Some(n) = r.rows_in_ref { total_ref += n; }
    }
    ui.horizontal(|ui| {
        ui.strong(format!("{} tables", results.len()));
        ui.separator();
        ui.monospace(format!("{total_rows} rows emitted"));
        if total_ref > 0 {
            ui.monospace(format!("/ {total_ref} in reference"));
            let pct = (total_rows as f64) * 100.0 / (total_ref as f64);
            ui.monospace(format!("({pct:.1}%)"));
        }
        ui.separator();
        if perfect > 0 { ui.colored_label(ExtractStatus::Perfect.color(), format!("{perfect} PERFECT")); }
        if near    > 0 { ui.colored_label(ExtractStatus::NearPerfect("").color(), format!("{near} NEAR")); }
        if display > 0 { ui.colored_label(ExtractStatus::DisplayDiff("").color(), format!("{display} DISPLAY-DIFF")); }
        if header  > 0 { ui.colored_label(ExtractStatus::HeaderOnly("").color(), format!("{header} HEADER-ONLY")); }
        if empty   > 0 { ui.colored_label(ExtractStatus::Empty.color(), format!("{empty} empty")); }
        if errors  > 0 { ui.colored_label(ExtractStatus::Error.color(), format!("{errors} ERROR")); }
    });
}
