//! M1 smoke test: decode `reference/ceo_data.ccd` as an ESF tree
//! using the vendored RPFM decoder, then print a structural summary
//! to compare against what our hand-rolled parser sees.

use ccd_reverse::esf::{ESF, ESFSignature, NodeType};

fn main() -> anyhow::Result<()> {
    let bytes = std::fs::read("reference/ceo_data.ccd")?;
    println!("Loaded {} bytes", bytes.len());

    let esf = ESF::decode_bytes(&bytes)
        .map_err(|e| anyhow::anyhow!("decode: {e}"))?;

    println!("signature     = {}", esf.signature);
    println!("unknown_1     = 0x{:08x}", esf.unknown_1);
    println!("creation_date = 0x{:08x}", esf.creation_date);

    match esf.signature {
        ESFSignature::CAAB => {}
        other => anyhow::bail!("unexpected signature {other:?}"),
    }

    let root = match &esf.root_node {
        NodeType::Record(r) => r,
        other => anyhow::bail!("root is not a Record: {other:?}"),
    };

    println!();
    println!("Root record: name=`{}` version={} flags={:?}",
        root.name, root.version, root.record_flags);
    println!("Root has {} child group(s)", root.children.len());

    // Print the top-level structure of the first child group.
    if let Some(group0) = root.children.first() {
        println!();
        println!("Top-level children in group 0: {} nodes", group0.len());
        for (i, child) in group0.iter().enumerate() {
            print_node_summary(i, child, 0);
        }
    }

    Ok(())
}

fn print_node_summary(idx: usize, node: &NodeType, depth: usize) {
    let indent = "  ".repeat(depth);
    match node {
        NodeType::Record(r) => {
            let total_children: usize = r.children.iter().map(|g| g.len()).sum();
            println!("{indent}[{idx}] Record `{}` v{} flags={:?}  groups={} children={}",
                r.name, r.version, r.record_flags, r.children.len(), total_children);
            // Recurse 1 level so we see the layout under the top-level
            // sections. Truncate at depth 1 to keep output readable.
            if depth < 1 {
                for (gi, group) in r.children.iter().enumerate() {
                    if r.children.len() > 1 {
                        println!("{indent}    group {}:", gi);
                    }
                    for (ci, c) in group.iter().enumerate().take(3) {
                        print_node_summary(ci, c, depth + 1);
                    }
                    if group.len() > 3 {
                        println!("{indent}    ... ({} more)", group.len() - 3);
                    }
                }
            }
        }
        other => {
            println!("{indent}[{idx}] {:?}", short_node_label(other));
        }
    }
}

fn short_node_label(n: &NodeType) -> String {
    match n {
        NodeType::Bool(b)        => format!("Bool({}, opt={})", b.value, b.optimized),
        NodeType::I8(v)          => format!("I8({})", v),
        NodeType::I16(v)         => format!("I16({})", v),
        NodeType::I32(v)         => format!("I32({}, opt={})", v.value, v.optimized),
        NodeType::I64(v)         => format!("I64({})", v),
        NodeType::U8(v)          => format!("U8({})", v),
        NodeType::U16(v)         => format!("U16({})", v),
        NodeType::U32(v)         => format!("U32({}, opt={})", v.value, v.optimized),
        NodeType::U64(v)         => format!("U64({})", v),
        NodeType::F32(v)         => format!("F32({}, opt={})", v.value, v.optimized),
        NodeType::F64(v)         => format!("F64({})", v),
        NodeType::Ascii(s)       => format!("Ascii({:?})", s),
        NodeType::Utf16(s)       => format!("Utf16({:?})", s),
        NodeType::Angle(v)       => format!("Angle({})", v),
        NodeType::U8Array(v)     => format!("U8Array(len={})", v.len()),
        NodeType::U32Array(v)    => format!("U32Array(len={}, opt={})", v.value.len(), v.optimized),
        NodeType::I32Array(v)    => format!("I32Array(len={}, opt={})", v.value.len(), v.optimized),
        NodeType::F32Array(v)    => format!("F32Array(len={})", v.len()),
        NodeType::AsciiArray(v)  => format!("AsciiArray(len={})", v.len()),
        NodeType::Utf16Array(v)  => format!("Utf16Array(len={})", v.len()),
        NodeType::Record(r)      => format!("Record `{}`", r.name),
        other => format!("{:?}", other).chars().take(60).collect(),
    }
}
