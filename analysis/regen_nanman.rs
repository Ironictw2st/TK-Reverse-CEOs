use anyhow::Result;
fn main() -> Result<()> {
    let bytes = std::fs::read("tests/NanmanChief/campaigns/ceo_data.ccd")?;
    let dir = std::env::args().nth(1).unwrap_or_else(|| "tests/NanmanChief/output".to_string());
    let new_bytes = ccd_reverse::tsv_to_ccd(&bytes, std::path::Path::new(&dir))?;
    std::fs::write("nanman_regen.ccd", &new_bytes)?;
    println!("Wrote {} bytes from {} to nanman_regen.ccd", new_bytes.len(), dir);
    Ok(())
}
