# ccd_reverse

Reverse-engineer Total War: Three Kingdoms `ceo_data.ccd` back into the source
TSV files of the CEO assembly kit.

**Goal:** byte-perfect roundtrip. `.ccd → TSV → .ccd` must produce an identical file.

## Quickstart

```bash
# build
cargo build

# (eventually) extract TSVs from a .ccd
cargo run -- extract reference/ceo_data.ccd out/

# inspect the binary structure
cargo run -- inspect reference/ceo_data.ccd

# RE workflow helpers
cargo run --bin hex_window  -- reference/ceo_data.ccd 0x0 256
cargo run --bin find_string -- reference/ceo_data.ccd "3k_cp01_ancillary_armour_guo_jias_armour_unique"

# tests (the success criteria live here)
cargo test
```

See `CLAUDE.md` for the working strategy and `docs/format.md` for confirmed
format facts.

## Reference assets

- `reference/ceo_data.ccd` — the compiled binary (input).
- `reference/ceo_db/` — the 63 source TSV tables this should decompile into
  (ground truth).
