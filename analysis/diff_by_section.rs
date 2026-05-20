// Bucket diff offsets by section.

use anyhow::Result;
use ccd_reverse::parse_bytes;
use std::collections::HashMap;
use std::fs;

fn main() -> Result<()> {
    let a_path = std::env::args().nth(1).unwrap_or("reference/ceo_data.ccd".to_string());
    let b_path = std::env::args().nth(2).unwrap_or("tests/ref_out/ceo_data.ccd".to_string());
    let a = fs::read(&a_path)?;
    let b = fs::read(&b_path)?;
    println!("A: {}\nB: {}\n", a_path, b_path);
    let pa = parse_bytes(&a)?;
    let n = a.len().min(b.len());

    let mut section_for_offset = |off: usize| -> String {
        for s in &pa.populate_sections {
            if off >= s.records_offset && off < s.records_offset + s.block_size {
                return format!("POP c0_{:02x}", s.table_idx);
            }
        }
        for s in &pa.create_sections {
            if off >= s.offset && off < s.offset + s.block_size {
                return format!("CREATE c0_{:02x}", s.table_idx);
            }
        }
        for s in &pa.super_sections {
            if off >= s.offset && off < s.offset + s.block_size + 4 {
                return format!("SUPER 0x{:02x}", s.type_byte);
            }
        }
        if off > pa.super_sections.last().map(|s| s.offset + s.block_size).unwrap_or(0) {
            return "STRING_POOL".to_string();
        }
        "HEADER".to_string()
    };

    let mut by_section: HashMap<String, usize> = HashMap::new();
    let mut by_section_bytes: HashMap<String, usize> = HashMap::new();
    let mut i = 0;
    while i < n {
        if a[i] != b[i] {
            let start = i;
            while i < n && a[i] != b[i] { i += 1; }
            let len = i - start;
            let sec = section_for_offset(start);
            *by_section.entry(sec.clone()).or_default() += 1;
            *by_section_bytes.entry(sec).or_default() += len;
        } else {
            i += 1;
        }
    }
    let mut sorted: Vec<_> = by_section.iter().collect();
    sorted.sort_by_key(|(_, v)| std::cmp::Reverse(**v));
    println!("Section            | # diff ranges | total diff bytes");
    for (sec, count) in &sorted {
        let bytes = by_section_bytes.get(*sec).unwrap();
        println!("  {:<20} {:>10}  {:>10}", sec, count, bytes);
    }
    Ok(())
}
