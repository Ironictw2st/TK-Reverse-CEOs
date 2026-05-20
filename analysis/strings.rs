//! Minimal strings extractor — like POSIX `strings`. Usage:
//!   cargo run --bin strings -- <path> [min-len]

use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();
    let path = args.get(1).expect("usage: strings <path> [min-len]");
    let min: usize = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(6);
    let bytes = std::fs::read(path).expect("read");
    let mut cur = Vec::new();
    for &b in &bytes {
        if (0x20..=0x7e).contains(&b) {
            cur.push(b);
        } else {
            if cur.len() >= min {
                println!("{}", std::str::from_utf8(&cur).unwrap());
            }
            cur.clear();
        }
    }
    if cur.len() >= min {
        println!("{}", std::str::from_utf8(&cur).unwrap());
    }
}
