// Regenerate .ccd using a mix of reference TSVs and EXTRACTED c0_3a TSVs
// (which use synthesized stage_template_keys). Verify byte-perfect output.

use anyhow::Result;
fn main() -> Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let ref_db = std::env::args().nth(1).unwrap_or("/tmp/ceo_db_synth".to_string());
    let new_bytes = ccd_reverse::tsv_to_ccd(&bytes, std::path::Path::new(&ref_db))?;
    std::fs::write("regenerated_synth.ccd", &new_bytes)?;
    println!("Wrote {} bytes from {} to regenerated_synth.ccd", new_bytes.len(), ref_db);
    Ok(())
}
