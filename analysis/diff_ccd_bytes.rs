// Find where two .ccd files start differing.

use anyhow::Result;
use ccd_reverse::parse_bytes;
use std::fs;

fn main() -> Result<()> {
    let a = fs::read(std::env::args().nth(1).unwrap())?;
    let b = fs::read(std::env::args().nth(2).unwrap())?;
    println!("A: {} bytes", a.len());
    println!("B: {} bytes", b.len());
    println!();

    let pa = parse_bytes(&a)?;
    let pb = parse_bytes(&b)?;

    // Print where the last "shared offset" section ends.
    let last_a_section = pa.populate_sections.iter()
        .map(|s| s.offset + s.block_size).max().unwrap_or(0).max(
            pa.create_sections.iter().map(|s| s.offset + s.block_size).max().unwrap_or(0));
    let last_b_section = pb.populate_sections.iter()
        .map(|s| s.offset + s.block_size).max().unwrap_or(0).max(
            pb.create_sections.iter().map(|s| s.offset + s.block_size).max().unwrap_or(0));
    println!("Last A section end: 0x{:x}", last_a_section);
    println!("Last B section end: 0x{:x}", last_b_section);

    // Trailer super-sections
    println!("\nTrailer super-sections (A):");
    for (i, ss) in pa.super_sections.iter().enumerate() {
        println!("  super[{}] @0x{:x} type_byte=0x{:02x} sz={}", i, ss.offset, ss.type_byte, ss.block_size);
    }
    println!("\nTrailer super-sections (B):");
    for (i, ss) in pb.super_sections.iter().enumerate() {
        println!("  super[{}] @0x{:x} type_byte=0x{:02x} sz={}", i, ss.offset, ss.type_byte, ss.block_size);
    }

    // Find first differing byte.
    let n = a.len().min(b.len());
    let mut first_diff = None;
    for i in 0..n {
        if a[i] != b[i] {
            first_diff = Some(i);
            break;
        }
    }
    match first_diff {
        Some(i) => println!("\nFirst differing byte: 0x{:x} ({})", i, i),
        None => println!("\nIdentical up to len {}", n),
    }
    if let Some(i) = first_diff {
        let start = i.saturating_sub(8);
        let end = (i + 16).min(n);
        println!("  A context: {}", a[start..end].iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
        println!("  B context: {}", b[start..end].iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
    }

    // Count diff ranges (contiguous runs of differing bytes).
    let mut diff_ranges: Vec<(usize, usize)> = Vec::new();
    let mut in_diff = false;
    let mut start = 0;
    for i in 0..n {
        if a[i] != b[i] {
            if !in_diff { in_diff = true; start = i; }
        } else if in_diff {
            in_diff = false;
            diff_ranges.push((start, i));
        }
    }
    if in_diff { diff_ranges.push((start, n)); }
    println!("\nDiff ranges (same-length region only): {}", diff_ranges.len());
    for (s, e) in diff_ranges.iter().take(20) {
        println!("  0x{:x}..0x{:x}  ({} bytes)", s, e, e - s);
    }
    if diff_ranges.len() > 20 {
        println!("  ... and {} more", diff_ranges.len() - 20);
    }

    Ok(())
}
