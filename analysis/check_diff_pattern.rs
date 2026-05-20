// Verify that the remaining diff ranges follow the "2 bytes inside a
// 4-byte u32 string_idx" pattern: at every 4-byte aligned position
// containing a diff, the SURROUNDING byte should be the Ascii tag 0x0f.

use anyhow::Result;
use ccd_reverse::parse_bytes;
use std::collections::HashMap;
use std::fs;

fn main() -> Result<()> {
    let a = fs::read("reference/ceo_data.ccd")?;
    let b = fs::read("tests/ref_out/ceo_data.ccd")?;
    let pa = parse_bytes(&a)?;
    let pb = parse_bytes(&b)?;

    // Build reverse maps: u32 string_idx → string.
    let ref_idx_to_str: HashMap<u32, String> = pa.esf_tree.utf8_slot_index().iter()
        .map(|(k, v)| (*v, k.to_string())).collect();
    let out_idx_to_str: HashMap<u32, String> = pb.esf_tree.utf8_slot_index().iter()
        .map(|(k, v)| (*v, k.to_string())).collect();

    let n = a.len().min(b.len());

    // For every diff range, decode as if it's part of a u32 LE string_idx
    // and check whether the strings match.
    let mut string_remap_count = 0;
    let mut other_diff_count = 0;
    let mut samples_other: Vec<(usize, Vec<u8>, Vec<u8>)> = Vec::new();

    let mut i = 0;
    while i < n {
        if a[i] != b[i] {
            // Find end of this diff run.
            let start = i;
            while i < n && a[i] != b[i] { i += 1; }
            let end = i;

            // Try to read as a u32 at a 4-byte aligned offset within the diff.
            // The string_idx u32 starts at some position; check various candidates.
            let mut interpreted = false;
            for off in start.saturating_sub(3)..=start {
                if off + 4 > n { break; }
                let ar = u32::from_le_bytes([a[off], a[off+1], a[off+2], a[off+3]]);
                let br = u32::from_le_bytes([b[off], b[off+1], b[off+2], b[off+3]]);
                if ar != br {
                    let a_str = ref_idx_to_str.get(&ar);
                    let b_str = out_idx_to_str.get(&br);
                    if let (Some(a_str), Some(b_str)) = (a_str, b_str) {
                        if a_str == b_str {
                            string_remap_count += 1;
                            interpreted = true;
                            break;
                        }
                    }
                }
            }
            if !interpreted {
                other_diff_count += 1;
                if samples_other.len() < 6 {
                    let ctx_start = start.saturating_sub(4);
                    let ctx_end = (end + 4).min(n);
                    samples_other.push((
                        start,
                        a[ctx_start..ctx_end].to_vec(),
                        b[ctx_start..ctx_end].to_vec(),
                    ));
                }
            }
        } else {
            i += 1;
        }
    }

    println!("Total diff ranges: {}", string_remap_count + other_diff_count);
    println!("  Explained as string_idx remapping: {}", string_remap_count);
    println!("  Other (structural): {}", other_diff_count);
    for (offset, a_ctx, b_ctx) in &samples_other {
        println!("\n  STRUCTURAL diff @ 0x{:x}", offset);
        println!("    A: {}", a_ctx.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
        println!("    B: {}", b_ctx.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
    }

    Ok(())
}
