use anyhow::Result;
fn main() -> Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    let new_bytes = ccd_reverse::tsv_to_ccd(&bytes, std::path::Path::new("tests/ref_out"))?;
    std::fs::write("regenerated_from_out.ccd", &new_bytes)?;
    println!("Wrote {} bytes", new_bytes.len());
    Ok(())
}
