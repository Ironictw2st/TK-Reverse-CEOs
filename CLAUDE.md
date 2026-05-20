# CLAUDE.md

> Read this file at the start of every session. Update it whenever you learn
> something new about the binary format.

## What this project is

A Rust tool that reads `ceo_data.ccd` — the compiled binary blob shipped with
Total War: Three Kingdoms that contains all CEO (Character Equipment & Object)
assembly-kit data — and emits the **63 source TSV tables** that the game's
assembly kit would compile *into* that .ccd.

The .ccd is the compiled output. The TSVs are the source. We are going
backwards.

## North star

**Byte-perfect roundtrip of the bytes the .ccd actually encodes.**
`.ccd → in-memory → .ccd` must produce a file identical to the original,
byte for byte. This is the only objective test that we actually understood
the format rather than producing something plausible.

The 63 TSV directories in `reference/ceo_db/` are *not* a uniform input.
The .ccd has 17 `*_TABLE_CREATE` markers in its section-marker pool; each
marker covers one parent TSV plus zero or more sub-block TSVs. TSV
directories that don't map to a marker are RPFM-handled and not in the
.ccd at all. See [`docs/tables.md`](docs/tables.md) for the
per-directory classification. In short:

- **Category A** (RPFM-handled, 19 tables) — no marker; not in the .ccd.
  Pass-through input; excluded from roundtrip.
- **Category B** (key-only, 3 tables) — own marker, keys live in the
  .ccd's string region. Recovered by parsing the B section directly,
  **not** by harvesting from references (orphan keys exist).
- **Category C top-level** (14 tables) — own `*_TABLE_CREATE` marker,
  full per-row payload.
- **Category C-sub** (27 tables) — embedded as a sub-block within a
  parent C/B section. The parser walks the parent's payload and emits
  these alongside.
- **Category U** — empty. The 7 former-U junctions were resolved this
  session as C-sub of their semantic parent.

Intermediate goals on the way to the north star:

1. Locate every Category C/B section inside the .ccd (table boundaries,
   names, row counts) — `cargo run -- inspect reference/ceo_data.ccd`.
2. Decode each Category C table's rows into typed values matching the TSV
   schema. Decode each Category B section's key list.
3. Emit TSVs that diff-match the reference TSVs in `reference/ceo_db/` —
   restricted to Category B and C; Category A TSVs are pass-through.
4. Re-encode the parsed data back to bytes and assert equality with the
   original .ccd.

Tests in `tests/roundtrip.rs` enforce 2-4. Goals 3 and 4 are `#[ignore]`d until
the parser/encoder exist. The skip-lists for A and B live in that file as
`RPFM_HANDLED_TABLES` and `KEY_ONLY_TABLES`.

## Table categories

A four-category model splits the 63 ceo_db TSVs by how the .ccd treats
them. Authoritative table is `docs/tables.md`; the summary here is for
quick recall.

**Category A — RPFM-handled, not in .ccd.** 19 tables. No
`*_TABLE_CREATE` marker association. Direct .ccd probes (17 of 19)
returned 0 hits. The 2 inferred members are `ceos_to_incident_junctions_tables`
(vacuous, 0 rows) and `ceos_to_duel_outcome_modifiers_tables` (every value
shared with `ceos_tables`, no distinctive string to probe).

**Category B — key-only, present in .ccd's string region.** 3 tables,
each with its own `*_TABLE_CREATE` marker:

- `ceo_effect_lists_tables` (3472 rows; 2 orphans, both present in .ccd) — `EFFECTS_LIST_TABLE_CREATE`
- `ceo_groups_tables` (973 rows; 0 orphans) — `CEO_GROUP_TABLE_CREATE`
- `ceo_permissions_tables` (759 rows; 0 orphans) — `PERMISSIONS_TABLE_CREATE`

Orphans are keys defined in the B-table but referenced by no other ceo_db
TSV. They are still in the .ccd's string pool — so the correct extraction
strategy is **parse the B section directly**, not **harvest keys from
referencing payload rows**.

**Category C top-level — own `*_TABLE_CREATE` marker.** 14 tables. Each
anchors one of the 17 sections; full per-row payload.

**Category C-sub — embedded in a parent C/B section.** 27 tables. No
marker of its own; the parser walks the parent's payload and emits these
alongside. Includes all 7 previously-U junction tables (now resolved by
mapping each to its semantic parent in the marker pool) and TSVs like
`ceo_group_ceos_tables`, `ceo_threshold_nodes_tables`, the four
`ceo_initial_data_*` payload children of `INITAL_CEO_TABLE_CREATE`, the
six `ceo_template_manager_*` children of `CEO_TEMPLATE_MANAGER_TABLE_CREATE`,
and the four `ceo_equipment_manager_*` children of
`CEO_EQUIPMENT_MANAGER_TABLE_CREATE`. Full list in `docs/tables.md`.

**Key finding from this session — `auto_id` is export-only.** Sample
auto_id values from both U junctions and a known-C table
(`ceo_group_ceos_tables`) were searched in the .ccd as u32 LE bytes;
*every one* returned 0 hits. The .ccd does not store auto_id values. They
are synthesized by the assembly kit at TSV export time. Two consequences:

1. Auto_id absence cannot be used as evidence that a table is missing
   from the .ccd (which is what blocked the U classification — see
   below).
2. The parser emitting C-sub TSVs from the .ccd will have to either
   recompute auto_ids deterministically (if the algorithm is known) or
   accept that emitted TSVs won't byte-equal the reference TSVs in the
   auto_id column. Per the north star, this is fine — we only need
   `.ccd ↔ .ccd` byte equality, not TSV byte equality.

**Category U — resolved.** The 7 former-U junctions all map cleanly to a
parent `*_TABLE_CREATE` marker by name and naming convention, so they
are C-sub. The marker pool acts as the source of truth: a TSV directory
is in the .ccd iff its name (or parent name) matches a marker. Together
with the discovery that `auto_id` is export-only, this closes the
session-2 question completely.

## Reference assets (do not modify)

- `reference/ceo_data.ccd` — the binary we are decoding (~4.06 MB).
- `reference/ceo_db/` — the assembly-kit TSVs that compile into that .ccd.
  Treat these as ground truth. Every table in the .ccd has a matching directory
  here with at least a `data__.tsv` file containing the canonical schema and
  rows. A few tables also have extra `*.tsv` siblings (test/variant files);
  those are NOT in the .ccd and should be ignored.

There are 63 tables. The table directory name (e.g. `ceos_tables`) is the
identifier used in the .ccd as well (see the `#ceos_tables;0;ceo_db/...` row
marker on TSV line 2).

## Reverse-engineering strategy

We are starting from zero. The workflow is:

1. **Pick a known value from a TSV.** Something distinctive — a unique key
   string like `3k_cp01_ancillary_armour_guo_jias_armour_unique` is ideal
   because it appears in exactly one place.
2. **Find it in the .ccd** with `cargo run --bin find_string -- reference/ceo_data.ccd "<value>"`.
3. **Study the surrounding bytes** with `cargo run --bin hex_window -- reference/ceo_data.ccd <offset> 128`.
4. **Form a hypothesis** about the encoding (varint length prefix? interned
   string ID? type tag?). Write it down in `docs/format.md`.
5. **Test the hypothesis** against a different table or row. If it holds for
   five different cases, promote it from hypothesis to documented fact.

The `analysis/` directory is for scratch binaries that test specific
hypotheses. Don't be precious about that code — it's investigative, not shipping.

## Early observations (verify these, don't trust them blindly)

From a first glance at the file header:

- File starts with `ca ab 00 00 00 00 00 00`. Possible magic; the `ca ab`
  pattern is suspicious (could be a tag).
- Bytes immediately after look like timestamps or version metadata
  (`ca 7f e2 69 67 89 2d 00`).
- The sequences `07 0f XX 00 00 00 16` and similar repeat with an incrementing
  byte at position 2 (00, 01, 02, ... 1e). Strong hypothesis: this is a field
  schema list — `07 0f` = type tag, `XX 00 00 00` = some index/length, `16` =
  another type tag. The 0x1e = 30 final value approximately matches the number
  of columns in `ceos_tables` (17 columns) plus one — but the count doesn't
  quite line up, so dig deeper before committing.
- `c0 02` and `c0 03` may be section delimiters or count prefixes.

**None of this is confirmed.** First real RE task is to find the table layout
(how many tables, where each starts, what its name is).

## Project layout

```
ccd_reverse/
├── Cargo.toml
├── CLAUDE.md                      <- you are here
├── src/
│   └── main.rs                    <- CLI entrypoint (extract / inspect)
├── analysis/                      <- scratch RE binaries
│   ├── hex_window.rs              <- print bytes around an offset
│   └── find_string.rs             <- find every occurrence of a known value
├── tests/
│   └── roundtrip.rs               <- the actual success criteria
├── docs/
│   ├── format.md                  <- binary-format facts (confirmed)
│   └── tables.md                  <- per-directory A/B/C/U classification
└── reference/
    ├── ceo_data.ccd               <- the binary we're decoding
    └── ceo_db/                    <- ground-truth TSVs (63 table dirs)
```

## Working agreements for Claude Code

- **Update `docs/format.md` as you go.** Future sessions of you will thank you.
  Anything in that file should have been verified against at least two
  independent rows or tables. Speculation lives in this file; confirmed facts
  live in `docs/format.md`.
- **Don't guess.** If you're unsure whether a byte is a length, a type tag, or
  an index, write a one-off script in `analysis/` that tests the hypothesis on
  multiple samples.
- **Keep the parser dumb until the format is fully understood.** It's tempting
  to write a generic table parser early. Resist. Hardcode the first table you
  can decode end-to-end, then generalize once the second table works the same
  way.
- **The TSVs are the spec.** When in doubt about what a field should look like,
  open the matching TSV and read what's there. The .ccd MUST round-trip to
  exactly those bytes.
- **Test names matter.** Each new piece of format knowledge should land as a
  named unit test (e.g. `test_field_schema_section_decodes`, `test_string_table_offsets_resolve`),
  so the test suite becomes a living spec of the format.
- **Don't commit `target/` or any extracted intermediates outside `reference/`.**
