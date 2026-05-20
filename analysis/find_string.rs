// Find every occurrence of a needle (literal bytes or ascii) inside the .ccd.
// This is the bread-and-butter of byte-level reverse engineering: take a value
// you KNOW is in there (e.g. a key like "3k_cp01_ancillary_armour_guo_jias_armour_unique")
// and locate it, then study what surrounds it.
//
// Usage:
//   cargo run --bin find_string -- <path> "3k_main_ceo_category_ancillary_armour"
//   cargo run --bin find_string -- <path> --hex "ca ab 00 00"

use std::env;
use std::fs;

fn parse_hex(s: &str) -> Vec<u8> {
    s.split_whitespace()
        .map(|t| u8::from_str_radix(t.trim_start_matches("0x"), 16).expect("bad hex byte"))
        .collect()
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: find_string <path> [--hex] <needle>");
        std::process::exit(2);
    }
    let bytes = fs::read(&args[1]).expect("read file");

    let needle: Vec<u8> = if args[2] == "--hex" {
        parse_hex(&args[3])
    } else {
        args[2].as_bytes().to_vec()
    };

    if needle.is_empty() {
        eprintln!("empty needle");
        std::process::exit(2);
    }

    let mut hits = 0usize;
    let mut i = 0usize;
    while i + needle.len() <= bytes.len() {
        if bytes[i..i + needle.len()] == needle[..] {
            // Print 8 bytes of context before and after.
            let pre = i.saturating_sub(8);
            let post = (i + needle.len() + 8).min(bytes.len());
            print!("0x{:08x}: ", i);
            for b in &bytes[pre..i] {
                print!("{:02x} ", b);
            }
            print!("[ ");
            for b in &bytes[i..i + needle.len()] {
                print!("{:02x} ", b);
            }
            print!("] ");
            for b in &bytes[i + needle.len()..post] {
                print!("{:02x} ", b);
            }
            println!();
            hits += 1;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    eprintln!("{} hits", hits);
}
