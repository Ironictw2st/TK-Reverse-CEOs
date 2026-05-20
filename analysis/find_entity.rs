use anyhow::Result;
use ccd_reverse::parse_bytes;
fn main() -> Result<()> {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap())?;
    let target: u32 = std::env::args().nth(2).unwrap().parse()?;
    let parsed = parse_bytes(&bytes)?;
    let slot_index = parsed.esf_tree.utf8_slot_index();
    for (k, v) in slot_index.iter() {
        if *v == target {
            println!("entity {} = {:?}", target, k);
            return Ok(());
        }
    }
    println!("entity {} not found in slot_index", target);
    Ok(())
}
