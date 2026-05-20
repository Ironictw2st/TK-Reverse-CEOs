// Find where two .ccd files diverge structurally (where the shorter file
// becomes shifted vs the longer one).

use anyhow::Result;
use std::fs;

fn main() -> Result<()> {
    let a = fs::read(std::env::args().nth(1).unwrap())?;
    let b = fs::read(std::env::args().nth(2).unwrap())?;
    let (longer, shorter, label) = if a.len() >= b.len() {
        (&a, &b, "A>=B")
    } else {
        (&b, &a, "B>A")
    };
    let delta = longer.len() - shorter.len();
    println!("{}, delta={}", label, delta);

    // Try aligning shorter to longer by skipping `delta` bytes at some
    // offset `k`. Look for a `k` such that:
    //   longer[..k] matches shorter[..k] mostly
    //   longer[k+delta..] matches shorter[k..]
    //
    // Brute force: for k = 0, 1MB, 2MB, ... find the alignment that
    // makes the suffix match.

    let mut best_match = 0;
    let mut best_k = 0;
    for k in (0..longer.len() - delta).step_by(1024) {
        let suffix_long = &longer[k + delta..];
        let suffix_short = &shorter[k..];
        let cmp_len = suffix_long.len().min(suffix_short.len()).min(4096);
        let matches = suffix_long.iter().zip(suffix_short.iter()).take(cmp_len)
            .filter(|(a, b)| a == b).count();
        if matches > best_match {
            best_match = matches;
            best_k = k;
        }
    }
    println!("Best alignment: k = 0x{:x} (matches {} of 4096 in suffix)", best_k, best_match);

    // Refine k with byte-step around the best position.
    let refine_start = best_k.saturating_sub(2048);
    let refine_end = (best_k + 2048).min(longer.len() - delta);
    let mut best_k = best_k;
    let mut best_match = best_match;
    for k in refine_start..refine_end {
        let suffix_long = &longer[k + delta..];
        let suffix_short = &shorter[k..];
        let cmp_len = suffix_long.len().min(suffix_short.len()).min(4096);
        let matches = suffix_long.iter().zip(suffix_short.iter()).take(cmp_len)
            .filter(|(a, b)| a == b).count();
        if matches > best_match {
            best_match = matches;
            best_k = k;
        }
    }
    println!("Refined alignment: k = 0x{:x} (matches {})", best_k, best_match);

    // Print context around k.
    let start = best_k.saturating_sub(16);
    let end = (best_k + 32).min(longer.len());
    println!("\nLONGER  @ 0x{:x}..0x{:x}: {}", start, end,
        longer[start..end].iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
    println!("SHORTER @ 0x{:x}..0x{:x}: {}", start, end.min(shorter.len()),
        shorter[start..end.min(shorter.len())].iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));

    println!("\nLONGER+delta @ 0x{:x}: {}", best_k + delta,
        longer[best_k + delta..(best_k + delta + 32).min(longer.len())]
            .iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
    println!("SHORTER      @ 0x{:x}: {}", best_k,
        shorter[best_k..(best_k + 32).min(shorter.len())]
            .iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));

    Ok(())
}
