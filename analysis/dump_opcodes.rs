// Walk the .ccd's pre-pool opcode stream and dump it as structured records.
//
// The opcode stream starts at 0x21 (after a one-byte `00` separator at 0x20
// the section-marker pool at 0x002d8968. Within it, sections are delimited by
// `c0 <table_idx>` markers and each section contains a stream of typed records:
//
//   `07 0f <u32 LE idx> 16 <u8>`      — 8-byte: u8 payload
//   `06 0f <u32 LE idx> 15`           — 7-byte: NO payload (encodes "null" or value=1)
//   `08 0f <u32 LE idx> 17 <u16 LE>`  — 9-byte: u16 payload
//
// The `idx` field is a global monotonic counter across sections.
//
// Usage:
//   cargo run --bin dump_opcodes -- <path> [start_offset] [byte_limit]
//
//   cargo run --bin dump_opcodes -- reference/ceo_data.ccd
//   cargo run --bin dump_opcodes -- reference/ceo_data.ccd 0x20 1024
//
// The output is one line per record so it diffs cleanly against expected
// row counts. When you hit an unknown opcode the dumper bails and prints
// the surrounding bytes — that's the next thing to study.

use std::env;
use std::fs;

const POOL_START: usize = 0x002d8968; // section-marker pool — opcode stream ends before this

/// Big-endian 7-bit varint: high-bit-set means "more bytes follow."
/// Returns (value, bytes_consumed).
fn read_varint_be(buf: &[u8]) -> (u64, usize) {
    let mut v: u64 = 0;
    let mut i = 0;
    loop {
        let b = buf[i];
        v = (v << 7) | ((b & 0x7F) as u64);
        i += 1;
        if (b & 0x80) == 0 {
            return (v, i);
        }
    }
}

fn parse_offset(s: &str) -> usize {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        usize::from_str_radix(hex, 16).expect("bad hex offset")
    } else {
        s.parse().expect("bad decimal offset")
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: dump_opcodes <path> [start_offset=0x20] [byte_limit]");
        std::process::exit(2);
    }
    let bytes = fs::read(&args[1]).expect("read file");
    let start = args.get(2).map(|s| parse_offset(s)).unwrap_or(0x21);
    let end = args
        .get(3)
        .map(|s| start + parse_offset(s))
        .unwrap_or(POOL_START)
        .min(POOL_START)
        .min(bytes.len());

    let mut i = start;
    let mut section_idx: Option<u8> = None;
    let mut records_in_section: u32 = 0;

    while i < end {
        // Section marker: c0 <table_idx> <varint block_size> <varint row_count>
        if bytes[i] == 0xc0 {
            if let Some(s) = section_idx {
                println!(
                    "                                 (section {:#04x} ended: {} records)",
                    s, records_in_section
                );
            }
            let hdr_start = i;
            let tbl = bytes[i + 1];
            let (block_size, n1) = read_varint_be(&bytes[i + 2..]);
            let (row_count, n2) = read_varint_be(&bytes[i + 2 + n1..]);
            let hdr_total = 2 + n1 + n2;
            section_idx = Some(tbl);
            records_in_section = 0;
            print!(
                "{:#010x}  SECTION c0 {:02x}  block_size={} bytes  row_count={}",
                hdr_start, tbl, block_size, row_count
            );
            print!("  hdr=");
            for b in &bytes[hdr_start..hdr_start + hdr_total] {
                print!("{:02x}", b);
            }
            println!();
            // POPULATE sections (c0 13 and later) use 15-opener records whose body
            // we don't fully decode yet; skip them by their known block_size.
            if tbl >= 0x13 {
                println!(
                    "                                 (POPULATE section — opcode body not yet decoded; skipping {} bytes)",
                    block_size
                );
                i = hdr_start + hdr_total + block_size as usize;
                continue;
            }
            i = hdr_start + hdr_total;
            continue;
        }

        // Scalar record: type-tag, 0f, u32 LE idx, type-tag2, payload
        let kind = bytes[i];
        let kind2_expected = match kind {
            0x07 => 0x16,
            0x06 => 0x15,
            0x08 => 0x17,
            _ => {
                println!(
                    "{:#010x}  UNKNOWN opcode {:#04x} (context: {:02x?}). Stopping.",
                    i,
                    kind,
                    &bytes[i.saturating_sub(4)..(i + 8).min(end)]
                );
                break;
            }
        };
        if i + 7 >= end || bytes[i + 1] != 0x0f {
            println!(
                "{:#010x}  malformed record (expected 0f tag) — stopping. bytes={:02x?}",
                i,
                &bytes[i..(i + 8).min(end)]
            );
            break;
        }
        let idx = u32::from_le_bytes([bytes[i + 2], bytes[i + 3], bytes[i + 4], bytes[i + 5]]);
        let kind2 = bytes[i + 6];
        if kind2 != kind2_expected {
            println!(
                "{:#010x}  type-tag mismatch: leading {:02x} → expected trailing {:02x}, got {:02x}",
                i, kind, kind2_expected, kind2
            );
            break;
        }
        let (payload_str, record_len) = match kind {
            0x07 => (format!("{:>5}", bytes[i + 7] as u32), 8),
            0x06 => ("  NULL".to_string(), 7), // no payload byte
            0x08 => {
                let v = u16::from_le_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                (format!("{:>5}", v), 9)
            }
            _ => unreachable!(),
        };
        records_in_section += 1;
        let sect = section_idx
            .map(|s| format!("c0_{:02x}", s))
            .unwrap_or_else(|| "(none)".into());
        println!(
            "{:#010x}  {}  idx={:>4}  kind={:02x}/{:02x}  val={}",
            i, sect, idx, kind, kind2, payload_str
        );
        i += record_len;
    }

    if let Some(s) = section_idx {
        println!(
            "                                 (section {:#04x} ended: {} records)",
            s, records_in_section
        );
    }
    eprintln!("stopped at 0x{:08x}", i);
}
