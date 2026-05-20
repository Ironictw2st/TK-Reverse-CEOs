use anyhow::Result;
fn main() -> Result<()> {
    let bytes = std::fs::read("tests/TUP/campaigns/ceo_data.ccd")?;
    let dir = std::env::args().nth(1).unwrap_or_else(|| "tests/TUP/output".to_string());
    let new_bytes = ccd_reverse::tsv_to_ccd(&bytes, std::path::Path::new(&dir))?;
    std::fs::write("tup_regen.ccd", &new_bytes)?;
    println!("Wrote {} bytes to tup_regen.ccd", new_bytes.len());
    Ok(())
}
