use anyhow::Result;
fn main() -> Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let new_bytes = ccd_reverse::tsv_to_ccd(&bytes, std::path::Path::new("reference/ceo_db"))?;
    std::fs::write("regenerated.ccd", &new_bytes)?;
    println!("Wrote {} bytes to regenerated.ccd", new_bytes.len());
    Ok(())
}
