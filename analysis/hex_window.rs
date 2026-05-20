// Print a hex+ascii window around a given offset of ceo_data.ccd.
// Usage:
//   cargo run --bin hex_window -- <path> <offset_hex_or_dec> [length=128]
//
// Examples:
//   cargo run --bin hex_window -- reference/ceo_data.ccd 0x0 64
//   cargo run --bin hex_window -- reference/ceo_data.ccd 4096 256

use std::env;
use std::fs;

fn parse_num(s: &str) -> usize {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        usize::from_str_radix(hex, 16).expect("bad hex offset")
    } else {
        s.parse::<usize>().expect("bad decimal offset")
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: hex_window <path> <offset> [length=128]");
        std::process::exit(2);
    }
    let bytes = fs::read(&args[1]).expect("read file");
    let off = parse_num(&args[2]).min(bytes.len());
    let len = args.get(3).map(|s| parse_num(s)).unwrap_or(128);
    let end = (off + len).min(bytes.len());

    for row_start in (off..end).step_by(16) {
        let row_end = (row_start + 16).min(end);
        print!("{:08x}  ", row_start);
        for i in row_start..row_start + 16 {
            if i < row_end {
                print!("{:02x} ", bytes[i]);
            } else {
                print!("   ");
            }
            if i - row_start == 7 {
                print!(" ");
            }
        }
        print!(" |");
        for i in row_start..row_end {
            let b = bytes[i];
            let c = if (0x20..0x7f).contains(&b) { b as char } else { '.' };
            print!("{}", c);
        }
        println!("|");
    }
}
