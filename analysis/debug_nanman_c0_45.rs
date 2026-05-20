use anyhow::Result;
use ccd_reverse::*;
fn main() -> Result<()> {
    let bytes = std::fs::read("tests/NanmanChief/campaigns/ceo_data.ccd")?;
    let parsed = parse_bytes(&bytes)?;
    let decoded = decode_ceo_effect_list_populate_tree(&parsed, &bytes)?;
    let synth = synthesize_ceo_effect_list_rows(&parsed, &bytes,
        std::path::Path::new("tests/NanmanChief/extracted"))?;
    let enc_dec = encode_ceo_effect_list_populate(&decoded);
    let enc_synth = encode_ceo_effect_list_populate(&synth);
    let section = parsed.populate_by_table_idx(0x45).unwrap();
    println!("Section size:       {}", section.block_size);
    println!("Encoded (decoded):  {}", enc_dec.len());
    println!("Encoded (synth):    {}", enc_synth.len());
    println!("Diff (synth - dec): {}", enc_synth.len() as i64 - enc_dec.len() as i64);

    // Find rows where synth differs from decoded.
    let mut mismatches = 0;
    for (i, (d, s)) in decoded.iter().zip(synth.iter()).enumerate() {
        let de = encode_ceo_effect_list_populate(std::slice::from_ref(d)).len();
        let se = encode_ceo_effect_list_populate(std::slice::from_ref(s)).len();
        if de != se {
            mismatches += 1;
            if mismatches < 6 {
                println!("\nrow {} (entity {}): dec_bytes={} synth_bytes={} (diff {})",
                    i, d.entity_id, de, se, se as i64 - de as i64);
                println!("  dec effects: {:?}", d.effects.iter().map(|e| e.value).collect::<Vec<_>>());
                println!("  syn effects: {:?}", s.effects.iter().map(|e| e.value).collect::<Vec<_>>());
            }
        }
    }
    println!("\nTotal row mismatches: {}", mismatches);
    Ok(())
}
