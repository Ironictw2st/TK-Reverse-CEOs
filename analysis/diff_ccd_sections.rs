// Compare two .ccd files section-by-section.

use anyhow::Result;
use ccd_reverse::parse_bytes;
use std::fs;

fn main() -> Result<()> {
    let a_path = std::env::args().nth(1).expect("usage: diff_ccd_sections <a.ccd> <b.ccd>");
    let b_path = std::env::args().nth(2).expect("usage: diff_ccd_sections <a.ccd> <b.ccd>");
    let a = fs::read(&a_path)?;
    let b = fs::read(&b_path)?;
    println!("A: {} bytes ({})", a.len(), a_path);
    println!("B: {} bytes ({})", b.len(), b_path);
    println!("Diff: {} bytes", b.len() as i64 - a.len() as i64);
    println!();

    let pa = parse_bytes(&a)?;
    let pb = parse_bytes(&b)?;

    // Compare CREATE sections.
    println!("=== CREATE sections ===");
    for sa in &pa.create_sections {
        let sb = pb.create_sections.iter().find(|s| s.table_idx == sa.table_idx);
        let (sb_off, sb_sz) = sb.map(|s| (s.offset, s.block_size)).unwrap_or((0, 0));
        let a_slice = &a[sa.offset..sa.offset + sa.block_size];
        let b_slice = if sb.is_some() { &b[sb_off..sb_off + sb_sz] } else { &[][..] };
        let eq = a_slice == b_slice;
        let size_diff = sb_sz as i64 - sa.block_size as i64;
        println!("  c0_{:02x} A@{:08x} sz={:>8} B@{:08x} sz={:>8} (Δ={:+}) {}",
            sa.table_idx, sa.offset, sa.block_size, sb_off, sb_sz, size_diff,
            if eq { "OK" } else { "DIFF" });
    }

    println!("\n=== POPULATE sections ===");
    for sa in &pa.populate_sections {
        let sb = pb.populate_sections.iter().find(|s| s.table_idx == sa.table_idx);
        let (sb_off, sb_sz) = sb.map(|s| (s.records_offset, s.block_size)).unwrap_or((0, 0));
        let a_slice = &a[sa.records_offset..sa.records_offset + sa.block_size];
        let b_slice = if sb.is_some() { &b[sb_off..sb_off + sb_sz] } else { &[][..] };
        let eq = a_slice == b_slice;
        let size_diff = sb_sz as i64 - sa.block_size as i64;
        let label = match sa.table_idx {
            0x13 => "CATEGORY",
            0x14 => "GROUPS",
            0x15 => "TEMPLATE_MGR",
            0x16 => "EQ_CAT_MGR",
            0x17 => "EFFECT_LISTS",
            0x18 => "SPAWNERS",
            0x19 => "TRIGGERS",
            0x1a => "TRIG_TARGETS",
            0x1b => "TEMPLATE_MGR_LIMITS",
            0x1c => "NODES",
            0x1e => "PERMISSIONS",
            0x1f => "SCRIPTED_PERMS",
            0x20 => "EQUIP_MGR",
            0x22 => "EQ_CAT_MGR_POP",
            0x27 => "GROUPS_POP",
            0x2a => "CEOS",
            0x2e => "RARITIES",
            0x32 => "THRESHOLDS",
            0x36 => "NODES_POP",
            0x38 => "ANTI",
            0x3a => "INITIAL_CEO",
            0x43 => "EFFECT_LIST_POP",
            0x45 => "B_EFFECT_LISTS",
            0x48 => "B_RARITIES",
            _ => "?",
        };
        println!("  c0_{:02x} {:>20} A@{:08x} sz={:>8} B@{:08x} sz={:>8} (Δ={:+}) {}",
            sa.table_idx, label, sa.records_offset, sa.block_size, sb_off, sb_sz, size_diff,
            if eq { "OK" } else { "DIFF" });
    }

    println!("\n=== Trailer super-sections ===");
    for (i, sa) in pa.super_sections.iter().enumerate() {
        let sb = pb.super_sections.get(i);
        let (sb_sz, sb_eq) = match sb {
            Some(s) => (s.block_size, sa.block_size == s.block_size),
            None => (0, false),
        };
        println!("  super[{}] A_sz={} B_sz={} {}",
            i, sa.block_size, sb_sz, if sb_eq { "size OK" } else { "size DIFF" });
    }

    Ok(())
}
