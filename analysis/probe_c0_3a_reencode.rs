// Validate field-by-field stage encoder by re-encoding each decoded stage
// from its structured fields and comparing the bytes to raw_body.
//
// If byte-identical for all stages, we can replace raw_body in the encoder
// with field-by-field synthesis.

use anyhow::Result;
use ccd_reverse::{decode_ceo_initial_data_populate_tree, parse_bytes, TargetLocation, CeoInitialDataStage};
use std::collections::HashMap;
use std::fs;

fn write_varint_be(out: &mut Vec<u8>, mut v: u64) {
    let mut bytes = [0u8; 10];
    let mut n = 0;
    loop {
        bytes[n] = (v & 0x7f) as u8;
        n += 1;
        v >>= 7;
        if v == 0 { break; }
    }
    for i in (0..n).rev() {
        let mut b = bytes[i];
        if i != 0 { b |= 0x80; }
        out.push(b);
    }
}

/// Minimum-width U32 encoding.
fn write_u32_opt(out: &mut Vec<u8>, v: u32) {
    if v == 0 { out.push(0x14); }
    else if v == 1 { out.push(0x15); }
    else if v <= 0xff { out.push(0x16); out.push(v as u8); }
    else if v <= 0xffff { out.push(0x17); out.extend_from_slice(&(v as u16).to_le_bytes()); }
    else if v <= 0xffffff {
        out.push(0x18);
        let bytes = v.to_le_bytes();
        out.push(bytes[0]); out.push(bytes[1]); out.push(bytes[2]);
    } else {
        out.push(0x08); out.extend_from_slice(&v.to_le_bytes());
    }
}

fn write_pair_block(out: &mut Vec<u8>, marker: u8, entries: &[(u32, u32)]) {
    out.push(0xc0); out.push(marker);
    let mut body = Vec::new();
    for (str_idx, value) in entries {
        let mut entry = Vec::new();
        entry.push(0x0f);
        entry.extend_from_slice(&str_idx.to_le_bytes());
        write_u32_opt(&mut entry, *value);
        write_varint_be(&mut body, entry.len() as u64);
        body.extend_from_slice(&entry);
    }
    write_varint_be(out, body.len() as u64);
    write_varint_be(out, entries.len() as u64);
    out.extend_from_slice(&body);
}

fn write_ascii_array_block(out: &mut Vec<u8>, entries: &[u32]) {
    out.push(0x4f);
    write_varint_be(out, (entries.len() * 4) as u64);
    for v in entries { out.extend_from_slice(&v.to_le_bytes()); }
}

fn write_equipment_block(out: &mut Vec<u8>, entries: &[(u32, u8, u32, u8)]) {
    out.push(0xc0); out.push(0x40);
    let mut body = Vec::new();
    for (cat, slot, ceo, target) in entries {
        let mut entry = Vec::new();
        write_u32_opt(&mut entry, *slot as u32);
        entry.push(0x0f); entry.extend_from_slice(&cat.to_le_bytes());
        entry.push(0x0f); entry.extend_from_slice(&ceo.to_le_bytes());
        write_u32_opt(&mut entry, *target as u32);
        write_varint_be(&mut body, entry.len() as u64);
        body.extend_from_slice(&entry);
    }
    write_varint_be(out, body.len() as u64);
    write_varint_be(out, entries.len() as u64);
    out.extend_from_slice(&body);
}

fn encode_stage_body(stage: &CeoInitialDataStage) -> Vec<u8> {
    let mut out = Vec::new();
    let ac: Vec<(u32, u32)> = stage.active_ceos.iter().map(|(e, v)| (*e, *v as u32)).collect();
    write_pair_block(&mut out, 0x3e, &ac);
    let as_: Vec<(u32, u32)> = stage.active_spawners.iter().map(|(e, v)| (*e, *v as u32)).collect();
    write_pair_block(&mut out, 0x3f, &as_);
    write_ascii_array_block(&mut out, &stage.scripted_permissions);
    let eq: Vec<(u32, u8, u32, u8)> = stage.equipments.iter().map(|e| (
        e.category_entity_id, e.slot_index, e.equipped_ceo_entity_id,
        match e.target { TargetLocation::Character => 0, TargetLocation::Faction => 1 },
    )).collect();
    write_equipment_block(&mut out, &eq);
    write_ascii_array_block(&mut out, &stage.triggers);
    out
}

fn main() -> Result<()> {
    let bytes = fs::read("reference/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let rows = decode_ceo_initial_data_populate_tree(&parsed, &bytes)?;

    let slot_index = parsed.esf_tree.utf8_slot_index();
    let key_of_eid: HashMap<u32, String> = slot_index.iter()
        .map(|(k, v)| (*v, k.to_string())).collect();

    let mut total_stages = 0;
    let mut matching = 0;
    let mut mismatches: Vec<(String, usize, Vec<u8>, Vec<u8>)> = Vec::new();
    for row in &rows {
        let parent = key_of_eid.get(&row.entity_id).cloned().unwrap_or_default();
        for (i, stage) in row.stages.iter().enumerate() {
            total_stages += 1;
            let encoded = encode_stage_body(stage);
            if encoded == stage.raw_body {
                matching += 1;
            } else if mismatches.len() < 5 {
                mismatches.push((parent.clone(), i, encoded, stage.raw_body.clone()));
            }
        }
    }
    println!("Stages re-encoded byte-perfect: {}/{}", matching, total_stages);
    for (parent, i, enc, raw) in &mismatches {
        println!("\nMISMATCH parent={} stage={}", parent, i);
        println!("  encoded ({:>3}b): {}", enc.len(),
            enc.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
        println!("  raw     ({:>3}b): {}", raw.len(),
            raw.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
        // Show first differing offset
        for (j, (e, r)) in enc.iter().zip(raw.iter()).enumerate() {
            if e != r {
                println!("  diff at byte {}: enc=0x{:02x} raw=0x{:02x}", j, e, r);
                break;
            }
        }
    }

    Ok(())
}
