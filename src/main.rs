use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// Reverse-engineer ceo_data.ccd back into the source TSV files.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Parse a .ccd and dump TSVs into <out_dir>.
    Extract {
        ccd: PathBuf,
        out_dir: PathBuf,
    },
    /// Print a structural inventory of the .ccd: all 17 CREATE sections
    /// (decoded fully) and all POPULATE sections (boundaries only — per-table
    /// decoding lives elsewhere). Useful while reverse-engineering.
    Inspect {
        ccd: PathBuf,
        /// Show the first N CREATE records of each section, decoded.
        #[arg(long, default_value_t = 0)]
        head: usize,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Extract { ccd, out_dir } => {
            let bytes = std::fs::read(&ccd)?;
            let parsed = ccd_reverse::parse_bytes(&bytes)?;
            // Emit one TSV per supported section. Starting with c0_13;
            // more added per `CCDTOTSV.md` as the spec grows.
            let emit = |table_name: &str, contents: String| -> Result<()> {
                let dir = out_dir.join(table_name);
                std::fs::create_dir_all(&dir)?;
                let path = dir.join("data__.tsv");
                std::fs::write(&path, contents)?;
                println!("wrote {}", path.display());
                Ok(())
            };
            emit("ceo_categories_tables", ccd_reverse::emit_ceo_categories_tsv(&parsed)?)?;
            emit("ceo_equipped_set_bonuses_tables", ccd_reverse::emit_ceo_equipped_set_bonuses_tsv(&parsed)?)?;
            emit("ceo_equipment_category_managers_tables", ccd_reverse::emit_ceo_equipment_category_managers_tsv(&parsed)?)?;
            emit("ceo_group_ceos_tables", ccd_reverse::emit_ceo_group_ceos_tsv(&parsed)?)?;
            emit("ceos_tables", ccd_reverse::emit_ceos_tsv(&parsed)?)?;
            emit("ceo_thresholds_tables", ccd_reverse::emit_ceo_thresholds_tsv(&parsed)?)?;
            emit("ceo_nodes_tables", ccd_reverse::emit_ceo_nodes_tsv(&parsed)?)?;
            emit("ceo_scripted_permissions_tables", ccd_reverse::emit_ceo_scripted_permissions_tsv(&parsed)?)?;
            emit("ceo_effect_list_to_effects_tables", ccd_reverse::emit_ceo_effect_list_to_effects_tsv(&parsed)?)?;
            emit("ceo_triggers_tables", ccd_reverse::emit_ceo_triggers_tsv(&parsed)?)?;
            emit("ceo_trigger_targets_tables", ccd_reverse::emit_ceo_trigger_targets_tsv(&parsed)?)?;
            emit("ceo_spawners_tables", ccd_reverse::emit_ceo_spawners_tsv(&parsed)?)?;
            emit("ceo_rarities_tables", ccd_reverse::emit_ceo_rarities_tsv_from_tree(&parsed)?)?;
            // Phase 1: B-table key lists.
            emit("ceo_groups_tables", ccd_reverse::emit_ceo_groups_tsv(&parsed)?)?;
            emit("ceo_permissions_tables", ccd_reverse::emit_ceo_permissions_tsv(&parsed)?)?;
            emit("ceo_effect_lists_tables", ccd_reverse::emit_ceo_effect_lists_tsv(&parsed)?)?;
            emit("ceo_can_equip_requirements_tables", ccd_reverse::emit_ceo_can_equip_requirements_tsv(&parsed)?)?;
            emit("ceo_spawner_can_spawn_requirements_tables", ccd_reverse::emit_ceo_spawner_can_spawn_requirements_tsv(&parsed)?)?;
            emit("ceo_trigger_target_requirements_tables", ccd_reverse::emit_ceo_trigger_target_requirements_tsv(&parsed)?)?;
            // Phase 2: AsciiArray junctions.
            emit("ceo_anti_ceo_pairs_tables", ccd_reverse::emit_ceo_anti_ceo_pairs_tsv(&parsed)?)?;
            emit("ceo_group_spawners_tables", ccd_reverse::emit_ceo_group_spawners_tsv(&parsed)?)?;
            emit("ceo_equipped_set_bonus_ceos_tables", ccd_reverse::emit_ceo_equipped_set_bonus_ceos_tsv(&parsed)?)?;
            emit("ceo_scripted_permissions_to_permissions_tables", ccd_reverse::emit_ceo_scripted_permissions_to_permissions_tsv(&parsed)?)?;
            // Phase 3: Inner-record junctions.
            emit("ceo_equipped_set_bonus_effect_bundles_tables", ccd_reverse::emit_ceo_equipped_set_bonus_effect_bundles_tsv(&parsed)?)?;
            emit("ceo_threshold_nodes_tables", ccd_reverse::emit_ceo_threshold_nodes_tsv(&parsed)?)?;
            emit("ceo_trigger_to_trigger_targets_tables", ccd_reverse::emit_ceo_trigger_to_trigger_targets_tsv(&parsed)?)?;
            // Phase 4: C-top parents + enum types.
            emit("ceo_template_managers_tables", ccd_reverse::emit_ceo_template_managers_tsv(&parsed)?)?;
            emit("ceo_template_manager_types_tables", ccd_reverse::emit_ceo_template_manager_types_tsv(&parsed)?)?;
            emit("ceo_equipment_managers_tables", ccd_reverse::emit_ceo_equipment_managers_tsv(&parsed)?)?;
            emit("ceo_equipment_manager_types_tables", ccd_reverse::emit_ceo_equipment_manager_types_tsv(&parsed)?)?;
            // Phase 5: c0_15 / c0_20 sub-junctions.
            emit("ceo_template_manager_supported_categories_tables", ccd_reverse::emit_ceo_template_manager_supported_categories_tsv(&parsed)?)?;
            emit("ceo_template_manager_all_possible_ceos_tables", ccd_reverse::emit_ceo_template_manager_all_possible_ceos_tsv(&parsed)?)?;
            emit("ceo_equipment_manager_to_category_managers_tables", ccd_reverse::emit_ceo_equipment_manager_to_category_managers_tsv(&parsed)?)?;
            emit("ceo_equipment_manager_all_possible_ceos_tables", ccd_reverse::emit_ceo_equipment_manager_all_possible_ceos_tsv(&parsed)?)?;
            // Phase 6: c0_15 LIMITS_GROUP decode.
            emit("ceo_template_manager_ceo_limits_tables", ccd_reverse::emit_ceo_template_manager_ceo_limits_tsv(&parsed)?)?;
            emit("ceo_template_manager_ceo_spawn_limits_tables", ccd_reverse::emit_ceo_template_manager_ceo_spawn_limits_tsv(&parsed)?)?;
            // Phase 7: trailer super-section campaign_lookups.
            emit("ceo_template_manager_campaign_lookups_tables", ccd_reverse::emit_ceo_template_manager_campaign_lookups_tsv(&parsed, &bytes)?)?;
            emit("ceo_equipment_manager_campaign_lookups_tables", ccd_reverse::emit_ceo_equipment_manager_campaign_lookups_tsv(&parsed, &bytes)?)?;
            // Header-only: bitfield decoding deferred.
            emit("ceo_permissions_groups_tables", ccd_reverse::emit_ceo_permissions_groups_tsv(&parsed)?)?;
            // c0_3a INITAL_CEO: parent + stages list + to_stages junction
            // + 5 stage-template junctions. Stage keys are synthesized
            // (`<parent_key>_stage_<i>`) since asskit names aren't recoverable
            // from binary; extract→tsv_to_ccd round-trips byte-perfect via
            // these synth keys.
            emit("ceo_initial_datas_tables", ccd_reverse::emit_ceo_initial_datas_tsv(&parsed, &bytes)?)?;
            emit("ceo_initial_data_stages_tables", ccd_reverse::emit_ceo_initial_data_stages_tsv(&parsed, &bytes)?)?;
            emit("ceo_initial_data_to_stages_tables", ccd_reverse::emit_ceo_initial_data_to_stages_tsv(&parsed, &bytes)?)?;
            emit("ceo_initial_data_active_ceos_tables", ccd_reverse::emit_ceo_initial_data_active_ceos_tsv(&parsed, &bytes)?)?;
            emit("ceo_initial_data_active_spawners_tables", ccd_reverse::emit_ceo_initial_data_active_spawners_tsv(&parsed, &bytes)?)?;
            emit("ceo_initial_data_equipments_tables", ccd_reverse::emit_ceo_initial_data_equipments_tsv(&parsed, &bytes)?)?;
            emit("ceo_initial_data_triggers_tables", ccd_reverse::emit_ceo_initial_data_triggers_tsv(&parsed, &bytes)?)?;
            emit("ceo_initial_data_scripted_permissions_tables", ccd_reverse::emit_ceo_initial_data_scripted_permissions_tsv(&parsed, &bytes)?)?;
        }
        Cmd::Inspect { ccd, head } => {
            let parsed = ccd_reverse::parse_file(&ccd)?;
            println!("File: {}", ccd.display());
            println!();
            println!("CREATE sections: {}", parsed.create_sections.len());
            println!(
                "  c0_NN  offset       block_size  row_count  TSV directory                                  marker name"
            );
            for s in &parsed.create_sections {
                println!(
                    "  c0_{:02x}  0x{:08x}  {:>10}   {:>8}   {:<46}   {}",
                    s.table_idx,
                    s.offset,
                    s.block_size,
                    s.row_count,
                    ccd_reverse::create_tsv_dir(s.table_idx).unwrap_or("?"),
                    ccd_reverse::create_marker_name(s.table_idx).unwrap_or("?"),
                );
                if head > 0 {
                    for (i, r) in s.records.iter().take(head).enumerate() {
                        println!(
                            "          [{:>3}]  entity_id={:>6}  val={}",
                            i + 1,
                            r.entity_id,
                            r.val
                        );
                    }
                }
            }
            println!();
            println!("POPULATE sections: {}", parsed.populate_sections.len());
            println!("  c0_NN  offset       block_size  row_count");
            for s in &parsed.populate_sections {
                println!(
                    "  c0_{:02x}  0x{:08x}  {:>10}   {:>8}",
                    s.table_idx, s.offset, s.block_size, s.row_count,
                );
            }
            println!();
            println!("Super-sections (trailer): {}", parsed.super_sections.len());
            println!("  marker      offset       block_size");
            for s in &parsed.super_sections {
                println!(
                    "  86_{:02x}     0x{:08x}  {:>10}",
                    s.type_byte, s.offset, s.block_size,
                );
            }
            println!();
            println!("Total CREATE rows: {}", parsed.total_create_rows());
        }
    }
    Ok(())
}
