use anyhow::Result;
use ccd_reverse::*;
use std::collections::HashMap;
fn main() -> Result<()> {
    let bytes = std::fs::read("tests/TUP/campaigns/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let decoded = decode_ceo_group_populate_tree(&parsed, &bytes)?;
    let synth = synthesize_ceo_group_rows(&parsed, &bytes,
        std::path::Path::new("C:/Users/ARSALZ~1/AppData/Local/Temp/tup_mixed"))?;

    let slot_index = parsed.esf_tree.utf8_slot_index();
    let key_of_eid: HashMap<u32, String> = slot_index.iter()
        .map(|(k, v)| (*v, k.to_string())).collect();

    let mut shown = 0;
    let mut total_dec_ceos = 0;
    let mut total_syn_ceos = 0;
    for (d, s) in decoded.iter().zip(synth.iter()) {
        total_dec_ceos += d.ceos.len();
        total_syn_ceos += s.ceos.len();
        let dn = d.ceos.len();
        let sn = s.ceos.len();
        let dsp = d.spawners.len();
        let ssp = s.spawners.len();
        if dn != sn || dsp != ssp {
            if shown < 10 {
                let key = key_of_eid.get(&d.entity_id).cloned().unwrap_or_default();
                println!("Group {}: decoded ceos={} spawners={} | synth ceos={} spawners={}",
                    key, dn, dsp, sn, ssp);
                shown += 1;
            }
        }
    }
    println!("Total decoded ceos: {}, synth ceos: {}", total_dec_ceos, total_syn_ceos);
    println!("rows: decoded={} synth={}", decoded.len(), synth.len());

    let encoded = encode_ceo_group_populate(&synth);
    let section = parsed.populate_by_table_idx(0x27).unwrap();
    println!("Encoded synth: {} bytes; section size: {}", encoded.len(), section.block_size);

    // Try encoding decoded directly — should match section size.
    let dec_encoded = encode_ceo_group_populate(&decoded);
    println!("Encoded decoded: {} bytes; section size: {}", dec_encoded.len(), section.block_size);

    // Byte-diff encoded vs original section.
    let original = &bytes[section.records_offset..section.records_offset + section.block_size];
    let n = original.len().min(dec_encoded.len());
    let mut diff_offset = None;
    for i in 0..n {
        if original[i] != dec_encoded[i] {
            diff_offset = Some(i);
            break;
        }
    }
    match diff_offset {
        Some(i) => {
            println!("First diff at section-offset 0x{:x} ({})", i, i);
            let start = i.saturating_sub(16);
            let end = (i + 32).min(n);
            println!("  ORIG: {}", original[start..end].iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
            println!("  ENCD: {}", dec_encoded[start..end].iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
        }
        None => println!("Match up to len {}", n),
    }
    Ok(())
}
