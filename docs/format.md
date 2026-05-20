# ceo_data.ccd binary format

> Confirmed facts only. Speculation belongs in `CLAUDE.md`.
> Every claim here should be verified against at least two independent samples
> (different tables, different rows).

## Status

In progress. String encoding and the location of the internal section-marker
pool are confirmed. The structure of the binary row data and the file header is
still unknown.

## TSV table names are not stored in the .ccd

**Description:** The `ceos_tables`, `ceo_categories_tables`, etc. directory
names — and the TSV row-2 marker form (`#ceos_tables;0;ceo_db/...`) — do not
appear in the binary as ASCII or UTF-16. They are an export-tool convention,
not part of the runtime format. Any decoder must identify tables by some other
mechanism (see "Internal section-marker pool" below for what *is* there).

**Verified against (all 0 hits):**
- ASCII `ceos_tables`, `ceos`, `ceo_active_permissions`, `ceo_db`, `data__`, `tables`
- UTF-16 LE `ceos` (`63 00 65 00 6f 00 73 00`)
- UTF-16 LE `ceo_cat` (`63 00 65 00 6f 00 5f 00 63 00 61 00 74 00`)

**Notes:** Localized display strings are also absent (`Trophy Cabinet`, the
`title` cell in `ceo_categories_tables` row `3k_dlc04_ceo_category_factional_liu_chong`,
returns 0 hits). Display strings live elsewhere — typically `.loc` files keyed
by `<table>_<column>_<key>`. The .ccd appears to store only DB-key fields and
the integers/booleans alongside them.

## String encoding (length-prefixed ASCII)

**Description:** Every string in the .ccd — both in the internal section-marker
pool and in row data — uses the same framing.

**Encoding:** `<u16 little-endian length N> <N bytes of raw ASCII>`. No NUL
terminator. No padding. Strings are packed back-to-back with no separator
between them when in a string pool.

**Verified against:**
- `CEO_DATA` (8 chars) at 0x002d896b, prefix `08 00` at 0x002d8969.
- `CEO_DATA_TIMESTAMP` (18 chars) at 0x002d8973, prefix `12 00` at 0x002d8971.
- `CEO_CATEGORY_TABLE_CREATE` (25 chars) at 0x002d8987, prefix `19 00` at 0x002d8985.
- `PERMISSIONS_TABLE_CREATE` (24 chars) at 0x002d89c5, prefix `18 00` at 0x002d89c3.
- `LOOKUPS_ITEMS_BLOCK` (19 chars) at 0x002d9142, prefix `13 00` at 0x002d9140.
- `3k_main_ceo_category_ancillary_armour` (37 chars) at 0x003ccb50, prefix `25 00` at 0x003ccb4e.
- `3k_dlc04_ceo_category_factional_liu_chong` (41 chars) at 0x0037b8b2, prefix `29 00` at 0x0037b8b0.
- `3k_mtu_ancillary_lady_diao_chans_armour_unique` (46 chars) at 0x002d9160, prefix `2e 00` at 0x002d915e.

**Notes:** All observed strings are well under 256 chars, so the high byte of
the length prefix is always zero in our samples. A `<u8 length><u8 reserved=0>`
encoding is technically consistent with the data we have; treating it as `u16
LE` is the simpler hypothesis and is used elsewhere in Total War's .pack
formats. Need a >255-char string to disambiguate; none has been observed yet.

## Internal section-marker pool at 0x002d8968

**Description:** A packed sequence of 40 length-prefixed ASCII strings that
name the binary's logical sections. This is where the .ccd's "table names"
(insofar as they exist) actually live — but they are runtime block identifiers,
not TSV file names.

**Encoding:** Pool runs from offset 0x002d8968 (first byte of the first
length-prefix) through 0x002d9154 (last byte of the last string). The four
bytes immediately before the pool, at 0x002d8964, are `4d 00 08 00` — `08 00`
is already the length prefix of the first string `CEO_DATA`, so the actual
pool-meta is just `4d 00` (= 77 little-endian; meaning unverified, possibly a
count or size field). The four bytes before that, `2d 03 00 00` at 0x002d8960,
are also unidentified.

Pool contents, in order (length, string):

```
0x002d8968   08 00  CEO_DATA
0x002d8973   12 00  CEO_DATA_TIMESTAMP
0x002d8987   19 00  CEO_CATEGORY_TABLE_CREATE
0x002d89a4   21 00  CEO_TEMPLATE_MANAGER_TABLE_CREATE
0x002d89c5   18 00  PERMISSIONS_TABLE_CREATE
0x002d89df   22 00  CEO_EQUIPMENT_MANAGER_TABLE_CREATE
0x002d8a03   2b 00  CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_CREATE
0x002d8a30   1f 00  EQUIPPED_SET_BONUS_TABLE_CREATE
0x002d8a51   16 00  CEO_GROUP_TABLE_CREATE
0x002d8a69   10 00  CEO_TABLE_CREATE
0x002d8a7b   14 00  SPAWNER_TABLE_CREATE  (and so on — 17 *_TABLE_CREATE total)
...
0x002d8b6c   ..     17× *_TABLE_POPULATE markers
...
0x002d9100   13 00  RARITY_DATA_SECTION
0x002d9114   16 00  MANAGER_LOOKUP_SECTION
0x002d912c   11 00  LOOKUPS_MAP_BLOCK
0x002d9140   13 00  LOOKUPS_ITEMS_BLOCK   <- last entry; ends at 0x002d9154
```

Counts (from `find_string`):
- 17 `*_TABLE_CREATE` markers
- 17 `*_TABLE_POPULATE` markers (same 17 base names, different suffix)
- 4 `*_BLOCK`/`*_SECTION` markers (RARITY_DATA, MANAGER_LOOKUP, LOOKUPS_MAP, LOOKUPS_ITEMS)
- 2 special headers (`CEO_DATA`, `CEO_DATA_TIMESTAMP`)
- = 40 strings total in this pool

**Verified against:** the offsets above, all dumped via `cargo run --bin
hex_window -- reference/ceo_data.ccd 0x2d8900 384` and the surrounding hex
windows at 0x2d8950 and 0x2d90f0.

**Notes:** Only 17 distinct table identifiers appear here, vs 63 directories in
`reference/ceo_db/`. The runtime collapses junction/lookup TSVs (e.g.
`ceo_to_target_ceo_junctions_tables`, `ceo_template_manager_*` sub-tables) into
their parent's payload rather than treating them as independent tables. A
mapping of "which TSV directories belong to which `*_TABLE_*` marker" is still
unknown and has to be reconstructed.

`find_string` reports 17 hits each for `_BLOCK` and `_SECTION` overall but only
4 of each appear in this pool — the remaining occurrences are inside row data
later in the file (likely as field values in junction tables that name
sub-blocks). Treat the pool count of 4 as authoritative for this pool, not the
file-wide count.

## Header / row-data / pool layout boundary

**Description:** The .ccd is *not* laid out header-then-rows-then-trailer in
the obvious way. The section-marker pool sits in the middle of the file,
preceded by ~3 MB of binary row data and followed by another large block of
length-prefixed row-key strings.

**Verified offsets:**
- `0x00000000` — file magic / header (`ca ab 00 00 00 00 00 00 ...`)
- `0x00000020` onward — structured opcode-like region (interpretation in
  `CLAUDE.md`, not yet confirmed; do not rely on)
- `0x002d8960` — 8 bytes of pool-meta (`2d 03 00 00 4d 00 08 00`); the trailing
  `08 00` is the first string's length prefix
- `0x002d8968 .. 0x002d9154` — section-marker string pool (40 strings, see above)
- `0x002d9154` — pool ends with last char of `LOOKUPS_ITEMS_BLOCK`
- `0x002d9155 .. 0x002d915d` — 9 bytes (`00 00 00 00 d8 4e 00 00 2e`) acting as
  a transition; the `2e` at 0x002d915d is already the low byte of the next u16
  length prefix
- `0x002d915e` — first length prefix `2e 00` of the row-key string region
- `0x002d9160` — first row-key string `3k_mtu_ancillary_lady_diao_chans_armour_unique`

**Notes:** This means the pool acts as a separator between two large binary
regions, not as a TOC at the top. Whether the row-data region before the pool
is referenced by offsets stored *in* the pool, or simply read sequentially, is
unverified. The 4 unidentified bytes at 0x002d9156-0x002d9159 (`d8 4e 00 00` =
20184 little-endian) could plausibly be an offset or length related to the
row-key region that follows; needs verification before being trusted.

## Two-region binary layout

**Description:** The .ccd file is split into two binary regions separated by
the section-marker pool. Everything before the pool is scalar/numeric data
encoded as a stream of typed opcode records. Everything after the pool is
strings.

**Verified:**
- `0x00000020 .. 0x002d8960` (pre-pool): no ASCII strings appear in this
  region. A grep for any TSV-defined key (row key, icon path, localization
  key) returns no hits below `0x002d915e`. Cross-checked with:
  `3k_dlc04_ceo_category_factional_liu_chong` (first hit at 0x0037b8aa),
  `UI\skins\default\` (first hit at 0x00315451),
  `3k_mtu_ancillary_lady_diao_chans_armour_unique` (first hit at 0x002d9160).
- `0x002d915e .. EOF` (post-pool): all strings live here. The pool sits
  between the two regions.

**Implication:** Row reconstruction requires reading scalar opcode records
(pre-pool) AND resolving string references into the post-pool string region.
The opcode records carry scalar values and string IDs; the strings
themselves are nowhere in the opcode region.

## File header

**Description:** Fixed 32-byte preamble.

**Encoding (verified):**
```
0x00 .. 0x07  ca ab 00 00 00 00 00 00      magic + padding
0x08 .. 0x0f  ca 7f e2 69 67 89 2d 00      header word 2
0x10 .. 0x1f  80 00 00 02 80 81 b6 92      header word 3 (purpose unconfirmed)
              4e 80 01 05 0f 00 00 00
0x20          start of opcode stream (first byte after preamble)
```

**Notes:** Bytes `0x0c..0x0f` = u32 LE `0x002d8967`, which is exactly one
less than the section-marker pool's first byte (`0x002d8968`). Likely the
offset of (or size up to) the marker-pool's first byte. Verification on a
second .ccd from a different game version would settle this; with one
sample it is suggestive but not yet confirmed.

## Pre-pool: opcode stream

**Description:** Starting at `0x21` (one `00` separator byte at `0x20`),
the pre-pool region is a stream of typed records. Each record begins
with a one-byte leading tag that determines its length. Two record
families are observed:

- **Scalar field record** — emits a `(u32 index, value)` pair. The leading
  tag picks the value width:
  - `07 0f <u32 LE idx> 16 <u8>`         — 8 bytes, 1-byte payload
  - `06 0f <u32 LE idx> 15`              — **7 bytes, NO payload**
    (encodes "value = 1"; see permutation note below)
  - `08 0f <u32 LE idx> 17 <u16 LE>`     — 9 bytes, 2-byte payload
- **Section marker** — `c0 <table_idx_u8>` followed by a short
  table-header payload (2-4 bytes), then the records for that table.

**Encoding (verified across two table sections):**
- The `0f` and `15`/`16`/`17` are paired type tags that encode the
  payload width: tag pair `(07, 16)` and `(06, 15)` carry a u8;
  `(08, 17)` carries a u16 LE.
- The 4-byte `idx` between the two tags is a *global* monotonically
  increasing counter across sections (not within-section): the first
  CEO_CATEGORY record has idx `0x01`, the last has idx `0x1e` (= 30),
  the first CEO_TEMPLATE_MANAGER record has idx `0x1f` (= 31), and the
  last has idx `0x2c` (= 44).
- Each section's record count equals its TSV row count:
  - CEO_CATEGORY (block at `c0 02`, header `c0 02 81 6f 1e`): 30 records;
    `ceo_categories_tables` has 30 rows.
  - CEO_TEMPLATE_MANAGER (block at `c0 03`, header `c0 03 6f 0e`): 14
    records; `ceo_template_managers_tables` has 14 rows.
  - The last byte of each section header (`1e` = 30; `0e` = 14) is the
    section's row count.

**Verified offsets:**
- `0x00000020` — `c0 02 81 6f 1e` (CEO_CATEGORY header, 30 rows)
- `0x00000026 .. 0x00000115` — 30 × 8-byte records, idx 0x01..0x1e
- `0x00000118` — `c0 03 6f 0e` (CEO_TEMPLATE_MANAGER header, 14 rows)
- `0x0000011c .. 0x00000187` — 14 × 8-byte records, idx 0x1f..0x2c
- `0x00000188` — `c0 04 b3 2f 85 77` (next block; payload longer)

**Section ↔ marker mapping** (verified on all 17 markers):

`c0 02` through `c0 12` cover the 17 `*_TABLE_CREATE` markers in pool
order. `table_idx` = marker position + 1 (the first two `c0` indices,
0 and 1, are consumed by the `CEO_DATA` / `CEO_DATA_TIMESTAMP` header
markers). Each section's decoded row_count matches the corresponding
TSV row count exactly:

| `c0 NN` | marker name                              | row_count |
|---------|------------------------------------------|-----------|
| 02 | `CEO_CATEGORY_TABLE_CREATE`                    |   30 |
| 03 | `CEO_TEMPLATE_MANAGER_TABLE_CREATE`            |   14 |
| 04 | `PERMISSIONS_TABLE_CREATE` (B)                 |  759 |
| 05 | `CEO_EQUIPMENT_MANAGER_TABLE_CREATE`           |   29 |
| 06 | `CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_CREATE`  |   30 |
| 07 | `EQUIPPED_SET_BONUS_TABLE_CREATE`              |  132 |
| 08 | `CEO_GROUP_TABLE_CREATE` (B)                   |  973 |
| 09 | `CEO_TABLE_CREATE` (ceos_tables)               | 3176 |
| 0a | `SPAWNER_TABLE_CREATE`                         |  868 |
| 0b | `CEO_THRESHOLD_TABLE_CREATE`                   | 3176 |
| 0c | `CEO_NODE_TABLE_CREATE`                        | 3568 |
| 0d | `SCRIPTED_PERMISSIONS_TABLE_CREATE`            |  758 |
| 0e | `INITAL_CEO_TABLE_CREATE`                      | 1803 |
| 0f | `TRIGGER_TARGET_TABLE_CREATE`                  |  214 |
| 10 | `TRIGGER_TABLE_CREATE`                         |  208 |
| 11 | `EFFECTS_LIST_TABLE_CREATE` (B)                | 3472 |
| 12 | `RARITY_TABLE_CREATE`                          |    4 |

After `c0 12` ends, `c0 13` begins the POPULATE phase. See "POPULATE
record layout for CEO_CATEGORY" below for the decoded structure of its
`15` opcode.

**Two-phase hypothesis (consistent with everything observed so far):**

1. **CREATE phase** (`c0 02..c0 12`): assigns each row an internal
   1-based "row ID". The CREATE block emits `(opcode_idx, row_id)` for
   every row — opcode_idx walks the global counter, and row_id is the
   block-local 1..N permutation. Subsequent phases refer to rows by
   this row_id.
2. **POPULATE phase** (`c0 13+`): emits the per-row column values
   (icon_path refs, booleans, enums, etc.) keyed by row ID.

This explains why the CREATE permutation isn't derivable from the key
string — it's just an assembly-kit-internal numbering, used as a
reference label by later phases. For TSV roundtrip we only need to
preserve the bijection (TSV_pos ↔ row_id) and apply it consistently in
both directions; we don't need to *understand* the numbering.

**Permutation property** (verified across 2 sections — significant
finding):

- Block 1 (CEO_CATEGORY, 30 records): payload values are exactly
  `{2, 3, ..., 30}` with one `06 0f`-NULL record at idx=4. Treating
  NULL as value `1`, this is a permutation of `{1, 2, ..., 30}`.
- Block 2 (CEO_TEMPLATE_MANAGER, 14 records): payload values are
  `{2, 3, ..., 14}` with one `06 0f`-NULL at idx=36. Again, treating
  NULL as `1`, this is a permutation of `{1, 2, ..., 14}`.

So in both sections, the first column emits a row-count-sized
permutation of `1..N` and the `06 0f` NULL form is exactly the encoding
of the value `1`. This is two independent samples — strong enough to
treat as fact.

**What the CREATE permutation represents.** The val_k emitted at
position k is the **TSV row number** of the row whose POPULATE record
appears at the same outer idx — i.e. the table's compile-time row
ordering. Confirmed by c0_22 cross-section reference decoding and
re-validated end-to-end against c0_13 (see "POPULATE record layout for
CEO_CATEGORY" below).

**(Historical) Hash hypothesis — exhaustively tested, no match.**
See `analysis/test_key_hash.rs`. All of the following produce a ranking
that disagrees with the CREATE-block permutation at nearly every
position:

Tested hash functions (rank by hash value, ascending):
- DJB2 (mul+add), DJB2 (mul+xor)
- sdbm
- FNV-1a 32-bit, FNV-1a 64-bit
- Total War pack-file hash (mul-31, case-folded, both `+` and `^`
  combinators)
- Byte sum, string length

Tested post-pool-derived orderings:
- Sort by bare-key offset in the post-pool string region
- Sort by `_title_<key>` localization-key offset
- Sort by bare-key `u32 prefix` (each record's prefix in the
  post-pool string format)
- Sort by `_title_` u32 prefix
- Lexicographic / reverse-lexicographic order of the bare key

Result: none produce the observed permutation. **Conclusion: the row
ID is not a function of the key string content nor of its post-pool
placement.** It is most likely an internal label assigned by the
assembly kit during compilation, with no externally-recoverable
semantics. Decoding this is therefore *not* a prerequisite for the
parser — the parser can treat row IDs as opaque labels and use them to
join the CREATE and POPULATE phases.

## Section header encoding (varint format)

**Description:** Each section begins with `c0 <u8 table_idx>` followed
by **two big-endian 7-bit varints**: the size of the records that follow
(in bytes), and the row count. Both varints use high-bit-set as the
continuation marker:

```
read_varint_be(bytes):
    v = 0
    while True:
        b = next_byte()
        v = (v << 7) | (b & 0x7F)
        if (b & 0x80) == 0:
            return v
```

So `0x85 0x77` decodes as `(5 << 7) | 119 = 759`. Single-byte varints
have the high bit clear, so `0x1e` is just `30`.

**Full header layout:**
```
c0 <u8 table_idx> <varint block_size> <varint row_count>
```

The block_size is the length in bytes of the record stream that follows
the header (so the next `c0` marker is at `header_end + block_size`).

**Verified across 7 sections:**

| Header bytes      | table_idx | block_size | row_count | Table                                 |
|-------------------|-----------|------------|-----------|----------------------------------------|
| `c0 02 81 6f 1e`           | 2 | 239   |  30 | CEO_CATEGORY                           |
| `c0 03 6f 0e`              | 3 | 111   |  14 | CEO_TEMPLATE_MANAGER                   |
| `c0 04 b3 2f 85 77`        | 4 | 6575  | 759 | PERMISSIONS (B)                        |
| `c0 05 81 67 1d`           | 5 | 231   |  29 | CEO_EQUIPMENT_MANAGER                  |
| `c0 06 81 6f 1e`           | 6 | 239   |  30 | CEO_EQUIPMENT_CATEGORY_MANAGER         |
| `c0 07 88 1f 81 04`        | 7 | 1055  | 132 | EQUIPPED_SET_BONUS                     |
| `c0 08 c2 35 87 4d`        | 8 | 8501  | 973 | CEO_GROUP (B)                          |

Both fields match independent ground truth — row_count matches the TSV
row count, and block_size matches the byte distance from the byte after
the header to the next `c0` marker.

**`table_idx` semantics:** `c0 N` is the (N−1)-th `*_TABLE_CREATE`
marker in the section-marker pool's enumeration. The pool's first two
entries (`CEO_DATA`, `CEO_DATA_TIMESTAMP`) appear to consume `table_idx`
0 and 1, so the first data table (`CEO_CATEGORY_TABLE_CREATE`) starts at
`c0 02`. This mapping is consistent across all seven verified sections.

**Note on varint scope:** Only section headers use the BE varint. The
opcode records inside a section use fixed-width little-endian values
for their u16 payloads (`0x9c 0x01` = 412 as LE u16, not 3585 as
BE varint).

## Post-pool: string region

**Description:** Begins immediately after the section-marker pool's last
byte (`LOOKUPS_ITEMS_BLOCK` ending at `0x002d9154`). Holds every string
the .ccd refers to — row keys, icon paths, and per-table localization
keys (e.g. `ceo_categories_title_<key>`).

**Encoding (verified):**
```
0x002d9154 .. 0x002d9157   00 00 00 00              4 bytes (terminator/padding)
0x002d9158 .. 0x002d915b   d8 4e 00 00              u32 LE = 20184 (region header — value purpose TBD)
0x002d915c .. EOF          repeated records:
                               <u32 LE prefix> <u16 LE length> <ASCII bytes>
```

The first string record begins at `0x002d915c` with length prefix `2e 00`
(= 46), followed by `3k_mtu_ancillary_lady_diao_chans_armour_unique`. (The
note in the earlier "section-marker pool" section that said the first
string starts at `0x002d9160` was off by 4 bytes — the 4 bytes immediately
before the length prefix are the per-record `u32 prefix`, not part of a
generic transition region.)

**Verified examples** (offset of length prefix; offset of ASCII; u32
prefix; bare-key string):
- `0x002d915c`, `0x002d915e`, prefix `d8 4e 00 00`, `3k_mtu_ancillary_lady_diao_chans_armour_unique`
- `0x002d918c`, `0x002d9192`, prefix `aa 1e 00 00`, `3k_main_ceo_initial_data_character_historical_hu_mao`
- `0x0037b8a4`, `0x0037b8aa`, prefix `d8 28 00 00`, `3k_dlc04_ceo_category_factional_liu_chong`
- `0x003ddd4d`, `0x003ddd53`, prefix `0b 02 00 00`, `3k_main_ceo_category_wealth`

**Strings appear at most twice.** Every `ceo_categories_tables` key (30
of them) has exactly 2 hits in the .ccd: once as the bare key in the
string region, and once as part of a localization key
`ceo_categories_title_<key>` later in the same region. The bare-key
record's u32 prefix is the per-row scalar that opcode records refer to;
the localization-key record's u32 prefix is a separate value (e.g. for
liu_chong: bare-key prefix `0x000028d8` = 10456, loc-key prefix
`0x00002a04` = 10756 — 300 apart).

**What the u32 prefix means:** unconfirmed. It is not the byte offset of
the previous record nor a simple monotonic counter — values are
non-monotonic. It is likely a stable string ID that opcode records use
to reference this string, but the exact ID space (per-region, per-table,
globally) has not been established yet.

## POPULATE record layout for CEO_CATEGORY (`c0 13`)

**Description:** `c0 13` is the first POPULATE block. Its header decodes
as the standard `c0 <table_idx> <varint block_size> <varint row_count>`
form: `c0 13 85 14 1e` → `table_idx=0x13`, `block_size=660`, `row_count=30`.
The 660 bytes that follow encode the 30 ceo_categories rows in fixed
22-byte records (660 ÷ 30 = 22 exactly).

**Per-row layout (22 bytes), confirmed across all 30 rows of the
CEO_CATEGORY POPULATE block:**

```
offset  bytes                    notes
 0..1   15 0f                    row-opener opcode (analogous to CREATE's `07 0f`, `06 0f`, `08 0f`)
 2..5   <u32 LE row_id>          1..30, monotonically by record position
 6..7   84 14                    constant 2-byte literal (purpose unknown — see below)
 8..9   0d 0f                    field-A opener
10      <u8 v_A>                 varies (see table)
11..13  2a 00 00                 constant 3-byte tail of field A
14      0f                       field-B opener (no leading type byte — just `0f`)
15      <u8 v_B>                 varies
16..18  2a 00 00                 constant 3-byte tail of field B
19      12 or 13                 field-C type tag (varies per row)
20      23                       field-C inner tag
21      <u8 v_C>                 0 or 1
```

Three fields A/B/C have 1-byte payloads, plus the leading `15 0f <row_id>`
and the constant `84 14`. Constants don't depend on `row_id`. The
field-C type tag (`12` vs `13`) varies — likely encoding two different
type variants of a 1-byte value (analogous to CREATE's `06`/`07` lead
pair where `06` meant "value=1, no payload" and `07` meant "value in
payload").

**Verified record (row_id 1):**
```
0x29874   15 0f  01 00 00 00  84 14
0x2987c   0d 0f  00           2a 00 00
0x29881   0f     01           2a 00 00
0x29887   13 23  01
```

**All 30 rows' varying fields**, with the TSV row each row_id maps to
(via the CREATE block's permutation) and the column values that row
holds in `data__.tsv`:

| row_id | maps to TSV row → key                                | v_A | v_B | type | v_C | hidden | feed       | icon                          |
|--------|------------------------------------------------------|-----|-----|------|-----|--------|------------|-------------------------------|
| 1  | 4  → `…ancillary_titles`           | 00 | 01 | 13 | 01 | F | ancillary | followers.png |
| 2  | 16 → `…ancillary_weapon`           | 02 | 01 | 13 | 01 | F | ancillary | weapons.png   |
| 3  | 10 → `…nanman_skills`              | 03 | 01 | 13 | 00 | F | default   | placeholder.png |
| 4  | 22 → `…factional_liu_yu`           | 04 | 05 | 13 | 01 | T | ancillary | followers.png |
| 5  | 2  → `…factional_lu_zhi`           | 06 | 01 | 12 | 00 | F | ancillary | books.png     |
| 6  | 29 → `…ytr_learning`               | 07 | 01 | 13 | 00 | T | default   | followers.png |
| 7  | 14 → `…ancillary_follower`         | 08 | 09 | 13 | 01 | F | ancillary | followers.png |
| 8  | 3  → `…political_support`          | 0a | 0b | 13 | 01 | F | default   | followers.png |
| 9  | 6  → `…factional_sun_ce`           | 0c | 01 | 12 | 01 | F | ancillary | followers.png |
| 10 | 13 → `…ancillary_armour`           | 0d | 01 | 13 | 00 | F | ancillary | armour.png    |
| 11 | 27 → `…traits_physical`            | 0e | 01 | 12 | 00 | F | default   | followers.png |
| 12 | 21 → `…factional_liu_bei`          | 0f | 01 | 12 | 00 | T | ancillary | followers.png |
| 13 | 7  → `…dlc05_hidden`               | 10 | 11 | 13 | 00 | T | default   | followers.png |
| 14 | 1  → `…factional_liu_chong`        | 12 | 01 | 12 | 00 | F | ancillary | trophies.png  |
| 15 | 8  → `…king_mulu_rituals`          | 13 | 01 | 12 | 00 | F | default   | followers.png |
| 16 | 17 → `…career`                     | 14 | 15 | 13 | 01 | T | default   | followers.png |
| 17 | 30 → `…chen_wen_members`           | 16 | 17 | 13 | 01 | T | ancillary | followers.png |
| 18 | 11 → `…yuan_shao`                  | 18 | 01 | 12 | 00 | F | default   | followers.png |
| 19 | 18 → `…childhood`                  | 19 | 01 | 12 | 01 | T | default   | followers.png |
| 20 | 15 → `…ancillary_mount`            | 1a | 01 | 12 | 00 | F | ancillary | mounts.png    |
| 21 | 19 → `…class`                      | 1b | 1c | 13 | 01 | T | default   | followers.png |
| 22 | 23 → `…gender`                     | 1d | 01 | 13 | 01 | T | default   | followers.png |
| 23 | 28 → `…wealth`                     | 1e | 01 | 12 | 01 | T | default   | followers.png |
| 24 | 5  → `…factional_lu_bu`            | 1f | 01 | 13 | 00 | F | ancillary | followers.png |
| 25 | 20 → `…equipment_permissions`      | 20 | 01 | 13 | 00 | T | default   | followers.png |
| 26 | 24 → `…potential`                  | 21 | 01 | 12 | 00 | T | default   | followers.png |
| 27 | 25 → `…protagonist`                | 22 | 01 | 13 | 00 | T | default   | followers.png |
| 28 | 26 → `…traits_personality`         | 23 | 01 | 12 | 00 | F | default   | followers.png |
| 29 | 12 → `…ancillary_accessory`        | 24 | 01 | 13 | 01 | F | ancillary | accessories.png |
| 30 | 9  → `…nanman_fealty`              | 25 | 01 | 12 | 00 | F | default   | followers.png |

**What's known about each varying field:**

- **`v_A`** runs monotonically across rows: 0, 2, 3, 4, 6, 7, 8, 10, 12,
  13, …, 37 (= 0x25). The skipped values are exactly 1, 5, 9, 11, …
  → whenever `v_B` is non-`01`, `v_B` equals `v_A + 1`. So `v_A` and
  `v_B` are two ends of a *shared monotone counter*: each row either
  consumes one slot (the next `v_A`; `v_B = 01`) or two consecutive
  slots (`v_A, v_A + 1`; `v_B = v_A + 1`). The 7 rows that consume two
  slots are: 4, 7, 8, 13, 16, 17, 21. The total slot count is 30 + 7 =
  37, matching the highest `v_A = 0x25 = 37`. **Hypothesis:** `v_A` is
  a position in some per-section string list (e.g. one entry per
  ceo_categories-related string in post-pool ordering), and a row
  takes two slots when it contributes an *extra* string (likely an
  additional loc-key or an extra reference). Confirming requires
  identifying which 7 rows have two contributions.
- **`v_C` ∈ {0, 1}** with the field-C type tag in `{12, 13}` — a 2-bit
  pair, so up to 4 possible combinations are seen. Distribution does
  *not* line up with `(hidden, event_feed_category)` from the TSV in
  any obvious assignment; see the column comparisons in the table.
  Hypothesis: one of the bits encodes `is_hidden_from_display` and the
  other encodes a bit in `event_feed_category`, but with an
  off-by-permutation alignment that the parser will only be able to
  pin down by inspecting more sections.
- **`84 14`** appears unchanged in every row of this section.
  Interpreted as a BE varint it would be `(4<<7)|0x14 = 532`, but
  there's no obvious 532 in the ceo_categories schema. It may be a
  per-section literal (encoding column count, schema hash, or
  similar). Decoding requires comparing against the next POPULATE
  section's analogous prefix (likely `c0 14` for CEO_TEMPLATE_MANAGER).

**Column→field mapping for c0_13 — fully confirmed (30/30 rows verified
against TSV):**

| record field | TSV column                  | encoding                                            |
|--------------|------------------------------|-----------------------------------------------------|
| `v_A` (byte 10) | `title` (loc-key)           | local slot in the per-section string list (0-based) |
| `v_B` (byte 15) | `icon_path`                 | local slot in the per-section string list (0-based) |
| `type` (byte 19) | `is_hidden_from_display`   | `0x12` = TRUE, `0x13` = FALSE                       |
| `v_C` (byte 21) | `event_feed_category`      | `1` = `ancillary`, `0` = `default`                  |

The `key` column (TSV col 1) is implicit: the outer u32 `row_id`
together with the CREATE permutation identifies the TSV row.

**Per-section string list — the v_A/v_B encoding rule.** Walking
POPULATE rows in order, each row contributes 1 or 2 strings to a
linear local list:

1. **Title** (always): next unused slot.
2. **Icon path**:
   - If this row's icon equals the same icon used by a prior row
     (most commonly the default `followers.png`), reference the
     existing slot.
   - Otherwise (unique icon), claim the next unused slot.

The first row's icon is *always* fresh by construction. In c0_13 it is
`icon_ancillary_category_followers.png` (the shared default), which
lands in slot 1. The 7 rows whose TSV has a unique icon each emit a
fresh slot for it: trophies, books, accessories, armour, mounts,
weapons, placeholder.

End result for c0_13: 30 titles + 7 unique icons + 1 shared icon =
**38 slots**, indices 0..37. `v_A` for row N counts how many strings
were emitted before this row; `v_B = 1` for default-icon rows or
`v_B = v_A + 1` for unique-icon rows. Both reach exactly 37 at the
last row, matching the slot count.

**Verified rows (sample) showing the slot assignments:**

| POPULATE pos | TSV row → key                       | v_A | v_B | string-list interpretation |
|--------------|--------------------------------------|-----|-----|-----------------------------|
|  1           | 14 (`…ancillary_follower`)          | 0   | 1   | title→slot 0, icon→slot 1 (default `followers.png` introduced here) |
|  2           | 5  (`…factional_lu_bu`)             | 2   | 1   | title→slot 2, icon→slot 1 (default) |
|  4           | 1  (`…factional_liu_chong`)         | 4   | 5   | title→slot 4, icon→slot 5 (unique `trophies.png`) |
|  7           | 13 (`…ancillary_armour`)            | 8   | 9   | title→slot 8, icon→slot 9 (unique `armour.png`) |
| 30           | 17 (`…career`)                       | 37  | 1   | title→slot 37, default icon |

This means the format encodes column data using two analogous
"reference by local position" idioms:

- **Within-section string references** (c0_13): `v_A`/`v_B` index into
  the linear sequence of strings introduced by the section's rows.
- **Cross-section row references** (c0_22): inner u32 indexes into
  the target table's CREATE permutation.

Both encodings let the parser resolve references using only local,
deterministic information — no string-pool offset arithmetic, no
hashes.

## POPULATE phase: full section survey

Running `dump_opcodes reference/ceo_data.ccd` (with the unknown-opcode
skip-by-block_size workaround) yields a clean enumeration of all 17
POPULATE sections. They all use the same outer header format
(`c0 <table_idx> <varint block_size> <varint row_count>`), so even
without decoding the `15` body we can confirm each section's row count
matches the corresponding TSV exactly:

| `c0 NN` | Offset       | Table (marker)                              | rows |  block_size (bytes) | bytes/row |
|---------|--------------|---------------------------------------------|------|---------------------:|----------:|
| 13      | `0x00029865` | CEO_CATEGORY                                |   30 |            660       |  22.0     |
| 15      | `0x00029afe` | CEO_TEMPLATE_MANAGER                        |   14 |         57,961       | 4140.1    |
| 1c      | `0x00037d6d` | PERMISSIONS (B)                             |  759 |        363,543       |  479.0    |
| 20      | `0x0009098b` | CEO_EQUIPMENT_MANAGER                       |   29 |        154,994       | 5344.6    |
| 22      | `0x000b6703` | CEO_EQUIPMENT_CATEGORY_MANAGER              |   30 |            896       |  29.9     |
| 24      | `0x000b6a88` | EQUIPPED_SET_BONUS                          |  132 |          7,056       |  53.5     |
| 27      | `0x000b861e` | CEO_GROUP (B)                               |  973 |        109,767       | 112.8     |
| 2a      | `0x000d32ec` | CEO_TABLE (ceos)                            | 3176 |        210,105       |  66.2     |
| 2e      | `0x001067b1` | SPAWNER                                     |  868 |         37,619       |  43.3     |
| 32      | `0x0010faab` | CEO_THRESHOLD                               | 3176 |        113,598       |  35.8     |
| 36      | `0x0012b670` | CEO_NODE                                    | 3568 |        124,886       |  35.0     |
| 38      | `0x00149e4d` | SCRIPTED_PERMISSIONS                        |  758 |        368,064       | 485.6     |
| 3a      | `0x001a3c14` | INITAL_CEO                                  | 1803 |        828,329       | 459.4     |
| 41      | `0x0026dfc9` | TRIGGER_TARGET                              |  214 |          8,547       |  39.9     |
| 43      | `0x00270132` | TRIGGER                                     |  208 |          4,392       |  21.1     |
| 45      | `0x00271260` | EFFECTS_LIST (B)                            | 3472 |        409,779       | 118.0     |
| 48      | `0x002d531a` | RARITY                                      |    4 |             63       |  15.8     |

All row counts match the source-of-truth TSV counts.

**Why `table_idx` jumps non-consecutively (`13, 15, 1c, 20, 22, …`):**
the section-marker pool has both `*_TABLE_POPULATE` markers and
`*_DATA` / `*_BLOCK` sub-markers (e.g.
`CEO_TEMPLATE_MANAGER_DATA`, `CEO_LIMITS_INFO`, `CEO_CATEGORY_LIMITS_BLOCK`,
`CEO_LIMITS_BLOCK`, `NODE_LIMITS_BLOCK`, `CEO_SPAWN_LIMITS_BLOCK`,
`PERMISSIONS_DATA_SECTION`, …). Each marker (whether outer-table or
sub-block) consumes one `c0` index. The gaps from `15` to `1c`, for
example, exactly span the 6 sub-block markers visible in
`CEO_TEMPLATE_MANAGER`'s section. So `c0_N`'s `N` is literally the
marker pool's position in document order; outer POPULATE sections sit
at the table-marker positions while sub-blocks sit at the
`*_DATA`/`*_BLOCK` positions between them.

**Per-row size varies sharply across tables.** CEO_CATEGORY and
CEO_EQUIPMENT_CATEGORY_MANAGER (no sub-blocks of their own) clock in
at ~22 and ~30 bytes/row — the "clean" per-row payload size for a
table with only scalar columns. Tables with embedded sub-blocks
(CEO_TEMPLATE_MANAGER at 4140 b/row, SCRIPTED_PERMISSIONS at 486,
INITAL_CEO at 459, CEO_EQUIPMENT_MANAGER at 5344) blow up because
each outer row carries a nested payload corresponding to the C-sub
junction TSVs that share its marker.

**Implication for the parser:** start with `c0 22`
(CEO_EQUIPMENT_CATEGORY_MANAGER POPULATE) — 30 rows × 29.9 bytes/row
is the smallest "table without sub-blocks" target. Once its row
layout matches the 5-column schema of
`ceo_equipment_category_managers_tables`, generalize. Tables *with*
sub-blocks should be deferred until the simple case is solid.

## BOB compiler symbolic dump (ground truth for section semantics)

The assembly kit's BOB compiler ships at
`<steam>/Total War THREE KINGDOMS/assembly_kit/binaries/bob.modder.x64.exe`.
With the only available config (`BOB/export_changes_from_database_editor_configuration.xml`,
referenced from `bob.log` as `default_configuration.xml`) it executes the
single action **"Campaign / Process ceos data"** and writes a 18.5 MB
human-readable symbolic dump to:

```
raw_data/EmpireDesignData/campaigns/debug_ceo_data_output.txt
```

The dump's section headers map 1:1 to the 17 outer `c0_NN` POPULATE
sections. The dump's row order also matches the .ccd's row order
(verified: RARITY_TABLE order is `common, unique, refined, exceptional`
— the .ccd c0_48 row order, not the alphabetical TSV order).

| `c0 NN` | Marker-pool name (`_TABLE_CREATE`) | Debug-dump header (no `_CREATE`) |
|---------|-------------------------------------|----------------------------------|
| 13      | CEO_CATEGORY_TABLE_CREATE           | CEO_CATEGORY_TABLE               |
| 15      | CEO_TEMPLATE_MANAGER_TABLE_CREATE   | CEO_TEMPLATE_MANAGER_TABLE       |
| 1c      | PERMISSIONS_TABLE_CREATE            | PERMISSIONS_TABLE                |
| 20      | CEO_EQUIPMENT_MANAGER_TABLE_CREATE  | CEO_EQUIPMENT_MANAGER_TABLE      |
| 22      | CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE_CREATE | CEO_EQUIPMENT_CATEGORY_MANAGER_TABLE |
| 24      | EQUIPPED_SET_BONUS_TABLE_CREATE     | EQUIPPED_SET_BONUS_TABLE         |
| 27      | CEO_GROUP_TABLE_CREATE              | CEO_GROUP_TABLE                  |
| 2a      | CEO_TABLE_CREATE                    | CEO_TABLE                        |
| 2e      | SPAWNER_TABLE_CREATE                | SPAWNER_TABLE                    |
| 32      | CEO_THRESHOLD_TABLE_CREATE          | CEO_THRESHOLD_TABLE              |
| 36      | CEO_NODE_TABLE_CREATE               | CEO_NODE_TABLE                   |
| 38      | SCRIPTED_PERMISSIONS_TABLE_CREATE   | SCRIPTED_PERMISSIONS_TABLE       |
| 3a      | INITAL_CEO_TABLE_CREATE (sic)       | INITAL_CEO_TABLE (sic)           |
| 41      | TRIGGER_TARGET_TABLE_CREATE         | TRIGGER_TARGET_TABLE             |
| 43      | TRIGGER_TABLE_CREATE                | TRIGGER_TABLE                    |
| 45      | EFFECTS_LIST_TABLE_CREATE           | EFFECT_LIST_TABLE                |
| 48      | RARITY_TABLE_CREATE                 | RARITY_TABLE                     |

The "Inital" typo in `INITAL_CEO_TABLE` is preserved by the compiler and
is the canonical spelling in both the marker pool and the debug dump.

### Field semantics exposed by the dump

The dump prints every row with named fields, which lets us validate /
name the binary fields we'd previously identified only by offset:

- **RARITY_TABLE** (c0_48): `KEY, Rarity value, Rarity localisation key`.
  Confirms the third column is the loc-key string
  `ceo_rarities_rarity_name_<key>` (computed, not a real slot lookup) —
  matches our finding that the rarity_name slot field in the row is
  filler.
- **SCRIPTED_PERMISSIONS_TABLE** (c0_2a): each row has `KEY`, then
  `PERMISSION DATA`, then exactly **5 LOCATION blocks** in fixed order:
  `character_ceo_manager, faction_ceo_manager, world_ceo_manager,
  only_display, none`. Each LOCATION holds zero or more `CEO [key, id]
  points_enabled/disabled active/inactive` entries plus `SPAWNER [key,
  id] points_enabled/disabled spawning_enabled/disabled` entries. This
  is the "5 lists per row" structure we observed in c0_2a's body.
- **INITAL_CEO_TABLE** (c0_3a): each row has `KEY` + `TARGET`, then N
  `Stage [n]` blocks. A stage holds a heterogeneous mix of `CEO`,
  `SCRIPTED PERMISSION`, `INITIAL EQUIPMENT [target, category, ceo,
  slot]`, `TRIGGER`, and `SPAWNER` entries — explaining why c0_3a row
  payloads vary so wildly in size.

### What is NOT in the dump (and so must be implicit at compile time)

- No record_uuid or record_timestamp values appear in the dump or the
  .ccd. They live only in the source XML (e.g. `ceo_rarities.xml`'s
  `record_uuid="{7d14a47c-...}"`, `record_timestamp="1515421730951"`)
  and are dropped during compile.
- No `auto_id` values appear in the dump *or* the .ccd. Auto_id IS
  present in the source XML for junction tables (e.g.
  `ceo_anti_ceo_pairs.xml` rows carry both
  `record_key="1008409083"` and `<auto_id>1008409083</auto_id>`), but
  BOB discards it on compile — junction-table rows get flattened into
  their parent's payload as a sub-block, so their primary key is no
  longer needed. The TSV exporter re-synthesizes auto_id values from
  the source XML; the .ccd-side encoder must not.
- The compiler's stderr-equivalent (~198,000 `Warning:` lines about
  duplicate scripted-permissions and missing limit targets) confirms
  the asskit-dedup invariant captured in memory: BOB notices duplicates
  in the input but emits them once into the .ccd.

## CEO build pipeline (source XML → .ccd)

The assembly kit's source-of-truth lives in `raw_data/db/` (3,923 XML
files total; **63 of them are CEO tables** — exact match to the
`reference/ceo_db/` TSV directory count). Each source XML carries
DAVE-editor audit metadata (`record_uuid`, `record_timestamp`,
per-column `state="APPROVED" last_edit_user="bob"`); no `.xsd` files
ship — schemas are baked into the DAVE editor binary
(`binaries/dave/dave.modder.x64.exe`).

The full pipeline:

```
   [DAVE editor]                                     human edits
        |
        v
   raw_data/db/<table>.xml          working_data/text/db/<table>.txt
   (63 CEO XMLs + 3860 others)      (UTF-16 LE loc strings, keyed by
        |                            <table>_<column>_<key>)
        +-----------+    +----------+
                    |    |
                    v    v
                [BOB compiler]
                bob.modder.x64.exe
                BOB/*configuration.xml
                          |
        +-----------------+-----------------+
        v                                   v
   ceo_data.ccd                    debug_ceo_data_output.txt
   (binary, indexed                (~18.5 MB symbolic dump;
    runtime form;                   same content, named fields,
    17 c0_NN sections;              same row order — the "ground
    no auto_id, no UUIDs)           truth" companion to the .ccd)

        + per-table .loc binaries in the same pass
```

### A CEO_TABLE row is a denormalized JOIN

The 3,176-row `ceos.xml` is the *base record* for a CEO, supplying the
~17 scalar fields shown in every CEO_TABLE debug-dump entry (`KEY`,
`CATEGORY`, `RARITY`, the `OWNED/EQUIP LOCATION` pair,
`PRIORITY`/`TURNS`/`POINT CHANGE` numerics, and the seven boolean
flag columns). On compile, BOB **joins** several adjacent CEO XMLs
into each CEO_TABLE row and **denormalizes** the result into a single
c0_2a payload:

| Sub-block in debug dump            | Source XML (joined on `ceo` field)        | Row count |
|------------------------------------|-------------------------------------------|----------:|
| `ANTI_CEOS: [...]`                 | `ceo_anti_ceo_pairs.xml`                  |       247 |
| `PART OF EQUIPPED SETS: [...]`     | `ceo_equipped_set_bonus_ceos.xml` (likely)|         — |
| `THRESHOLD_BEHAVIOUR [...]`        | `ceo_nodes.xml` (1:1 join, likely)        |     3,568 |

This is the structural reason c0_2a is so heterogeneous per-row: most
rows contain only the base scalar payload, but rows whose key is
mentioned in a junction XML grow extra optional sub-blocks. Our
Category C-sub junction-table classification (in `docs/tables.md`)
identifies these source-side tables; the .ccd's compiled form has
flattened them away.

The same join-and-denormalize pattern explains every other
sub-block-bearing c0_NN section — `SCRIPTED_PERMISSIONS_TABLE`'s 5
LOCATION blocks are joined from per-location junction XMLs,
`INITAL_CEO_TABLE`'s Stage entries are joined from
`ceo_initial_data_stages.xml` + its four payload XMLs
(`ceo_initial_data_active_ceos.xml`,
`ceo_initial_data_active_spawners.xml`,
`ceo_initial_data_equipments.xml`,
`ceo_initial_data_scripted_permissions.xml`), etc.

**Implication for `tsv_to_ccd`:** the natural encoder input is *not* a
single TSV. To synthesize a new CEO row, the caller must produce a
matching set of TSV rows across `ceos_tables`, `ceo_anti_ceo_pairs_tables`
(if anti-CEOs are wanted), `ceo_nodes_tables`, the equipped-set
junction TSVs, and so on. The encoder joins them in-memory before
emitting one c0_2a row.

## POPULATE record layout for CEO_EQUIPMENT_CATEGORY_MANAGER (`c0 22`)

**Description:** `c0 22` is the POPULATE section for
`ceo_equipment_category_managers_tables` (30 rows, 11 columns). Header
decodes as the standard form: `c0 22 87 00 1e` → table_idx=0x22,
block_size=896, row_count=30. The 896 bytes split into 30 **variable-length
records** whose length is `opener_byte + 1`.

**Two record shapes observed:**

```
Length-31 record (opener 0x1e):  16 of 30 rows
   0      1e                          opener (length = 30 + 1 = 31)
   1      0f
   2..5   <u32 LE outer_idx>          global POPULATE counter
   6..7   84 23                       row prefix literal (constant in section)
   8      16                          field-group tag (u8/u8 variant)
   9      0f
  10..13  <u32 LE inner_id>           purpose TBD — see note below
  14      16                          inner u8 tag
  15      <u8 min>                    minimum_slots
  16      16                          inner u8 tag
  17      <u8 max>                    maximum_slots
  18..21  <4 × bool tag>              col 5..8 booleans (12 = TRUE, 13 = FALSE)
  22      09                          location field tag
  23      <u8 loc_mask>               bitmask: bit0=character_ceo_manager, bit1=faction_ceo_manager
  24..30  00 ... 00                   7-byte padding

Length-29 record (opener 0x1c):  14 of 30 rows — used iff min == max == 1
   0      1c                          opener (length = 28 + 1 = 29)
   1      0f
   2..5   <u32 LE outer_idx>
   6..7   84 23
   8      14                          field-group tag (NULL-pair variant)
   9      0f
  10..13  <u32 LE inner_id>
  14      15                          NULL tag for min  (= value 1)
  15      15                          NULL tag for max  (= value 1)
  16..19  <4 × bool tag>
  20      09
  21      <u8 loc_mask>
  22..28  00 ... 00                   7-byte padding
```

The two shapes differ only in how min/max are encoded: `16 <u8> 16 <u8>`
(2 explicit u8 payloads, 4 bytes) vs `15 15` (NULL pair = 1, 2 bytes).
The field-group leading tag tracks this: `16` for u8-pair, `14` for
NULL-pair (consistent with CREATE-phase tag pairs `06/15`, `07/16`,
`08/17`).

**Verified across all 30 rows.** Cross-referenced against the TSV by
running `analysis` Python (paste in tools dir): every (min, max, 4
bools, location bitmask) matches the corresponding TSV row with the
following conventions:

- **Bool tag**: `0x12` = TRUE, `0x13` = FALSE. Independent of column.
- **Bool order in record**: matches the TSV column order — `(col 5,
  col 6, col 7, col 8)` = `(slots_can_be_empty,
  slots_allow_equipped_inactive_ceos,
  slot_ceos_are_permanent_once_equipped, slot_ceos_are_selectable)`.
- **Location bitmask**: bit 0 = `character_ceo_manager`, bit 1 =
  `faction_ceo_manager`. Bitmask `0x03` means both. This is the
  encoded form of TSV cols 9, 10, 11 (`ceo_source_location_1/2/3`) —
  the .ccd treats them as a set, not as ordered slots.

## POPULATE row ↔ TSV row mapping (CRITICAL)

The CREATE val emitted at outer idx N is the **TSV row number** of the
row that POPULATE will emit data for at the same outer idx N. So both
phases iterate through the same compile-determined permutation, and at
the same idx they refer to the same TSV row. Reformulated:

```
For each section S:
  For k in 1..row_count:
    Let val_k  = CREATE_S.records[k].payload     (val_k ∈ 1..row_count, no repeats)
    Then POPULATE_S.records[k] carries the column values for TSV row val_k.
```

This was previously the open question for c0_13's permutation. The c0_22
data confirms `val_k` is literally the TSV row number, not a separate
"internal row ID". The order CREATE/POPULATE iterate (the permutation
[18, 23, 17, 30, 2, …] for this table) is some compile-determined
order that we don't need to derive — we just preserve the bijection.

**Verified row mapping for c0_22 against TSV data**, with 17 rows
cross-checked (column counts: min/max + 4 bools + location mask):

| POPULATE pos | CREATE val_k = TSV row # | TSV key (suffix)              | match |
|--------------|---------------------------|--------------------------------|-------|
|   1          | 18                       | `…_chen_wen`                   |   OK  |
|   2          | 23                       | `…factional_liu_yu`            |   OK  |
|   3          | 17                       | `…career`                      |   OK  |
|   4          | 30                       | `…learning`                    |   OK  |
|   5          |  2                       | `…factional_lu_zhi`            |   OK  |
|   6          | 13                       | `…ancillary_armour`            |   OK  |
|   7          | 22                       | `…factional_liu_bei`           |   OK  |
|   8          | 27                       | `…trait_personality`           |   OK  |
|   9          | 21                       | `…equipment_permissions`       |   OK  |
|  10          | 26                       | `…protagonist`                 |   OK  |
|  11          |  5                       | `…factional_lu_bu`             |   OK  |
|  12          | 15                       | `…ancillary_mount`             |   OK  |
|  16          |  1 (NULL=1 in CREATE)     | `…factional_liu_chong`         |   OK  |
|  20          | 10                       | `…factional_nanman_fealty`     |   OK  |
|  25          |  8                       | `…character_nanman_skills`     |   OK  |
|  29          | 11                       | `…factional_yuan_shao`         |   OK  |
|  30          |  9                       | `…king_mulu_rituals`           |   OK  |

(The remaining 13 rows decode without ambiguity once the bool/location
conventions are applied; not listed for brevity. Confirmed by the
exhaustive comparison run in `analysis/` Python harness — see commit
history.)

**Inner u32 = position-in-target-section of the FK target.**

The `<u32 LE inner_id>` encodes the `category` foreign-key column (TSV col 2):
each row's `category` references a row in `ceo_categories_tables`, and
the .ccd stores that reference as **the local POPULATE position
(1..N) where the referenced row lives in the target table's
section**. Equivalently: the local CREATE position, since CREATE and
POPULATE share outer-idx alignment.

Verified across all **30 of 30 rows**:

```
target_local_pos = inv_perm[ category_TSV_row ]
              where inv_perm is the inverse of c0_02's CREATE val_k permutation.
```

For example, row at POPULATE pos 1 (= TSV row 18, `chen_wen`) has
`category = ironic_…_chen_wen_members`, which is TSV row 30 in
`ceo_categories_tables`. The `val_k` permutation of c0_02 places TSV
row 30 at local position 9 (since `val_9 = 30`). The inner u32 value
in the row is exactly `9`. All 30 rows resolve identically.

**Significance.** FK references are encoded as **positions within the
target table's section**, not as string-pool offsets or hashed keys.
This is a clean, deterministic encoding:

1. To decode an FK: read the inner u32 `k`, look up the target table's
   `val_k` from its CREATE block, map that to the target TSV row.
2. To re-encode: track each row's local position in its own table's
   section; emit FK values as those positions.

The CREATE phase's val_k permutation now has a clear purpose: it lets
other tables address rows by stable local positions even when the
TSV-emit order is arbitrary. The permutation is the section's index.

**Implication for the parser.** No string-pool lookup is required to
resolve FKs — only CREATE permutations of each referenced table. This
simplifies parsing significantly: walk the 17 CREATE blocks first to
record permutations, then walk POPULATE blocks resolving FKs via
those permutations.

## Tag-byte conventions established so far

Across sections decoded, these tag bytes have consistent meaning:

| Byte | Meaning                                       | Context |
|------|-----------------------------------------------|---------|
| `0f` | "u32 LE follows" sub-tag                      | between leading tag and index/value in nearly every record opener |
| `15` | NULL/default value (= integer 1)              | CREATE `06 0f <idx> 15`; c0_22 NULL min/max pair |
| `16` | u8 payload follows                            | CREATE `07 0f <idx> 16 <u8>`; c0_22 explicit min/max |
| `17` | u16 LE payload follows                        | CREATE `08 0f <idx> 17 <u16>` |
| `09` | "location bitmask" field tag                  | c0_22 trailing field |
| `0d` | string-ID field tag                           | c0_13 fields A/B (subject to confirmation) |

Bool tags `12` / `13` map to TRUE / FALSE respectively, verified on all
4 boolean columns of `ceo_equipment_category_managers_tables`. Their
behavior in c0_13's field-C was inconclusive in the previous session
and should be re-examined with this convention in mind.

## Outer-idx is a global row-entity identifier (revised model)

**Description:** Previously assumed to be a per-section sequential counter,
the `<u32 idx>` in CREATE / POPULATE record headers is actually a
**globally-scoped row-entity identifier** keyed by the row's `key`
string. Tables that share keys share the same idx for the corresponding
records.

**Verified by cross-table coincidence on idx 7096 and 7097.**

| outer_idx | c0_0c (CEO_NODE) val | TSV row in `ceo_nodes_tables`                              | c0_11 (EFFECTS_LIST) val | TSV row in `ceo_effect_lists_tables`                     |
|-----------|----------------------|------------------------------------------------------------|--------------------------|----------------------------------------------------------|
| 7096      | 727                  | `3k_dlc06_ceo_node_career_generated_common_earth_01_03`    | 640                      | `3k_dlc06_ceo_node_career_generated_common_earth_01_03`  |
| 7097      | 343                  | `3k_dlc05_ceo_node_career_historical_li_jue_01`            | 282                      | `3k_dlc05_ceo_node_career_historical_li_jue_01`          |

Both tables emit a CREATE record at the same outer_idx because the row's
`key` is the same string. The per-section `val_k` then localizes the
global entity to a TSV row number within each table.

c0_0b (CEO_THRESHOLD) also shows the same pattern, sharing some idx
values with c0_0c. The shared idx for related rows means the .ccd has
a single global allocation of row-entity IDs covering every unique row
key, and each table's CREATE block lists the entities it owns plus the
local TSV row number where each lives.

**Consequences for the parser.**

1. **FK encoding (corrected).** A foreign-key column in a POPULATE
   record is the target row's **global entity ID** (the target's
   outer_idx), not "position within target's section". The two earlier
   sections that decoded clean were c0_22 (where inner_u32 happened to
   equal `inv_perm_of_c0_02[target_TSV_row]` because c0_02 starts at
   entity 1 and is sequential, so position == entity) and the c0_36
   case where col 1 == col 2, making inner_u32 == outer_idx.
2. **Sequential idx ranges are an artifact of allocation order, not a
   rule.** Small tables at the front of the marker pool (c0_02 entity
   1..30, c0_06 entity 833..862, etc.) appear sequential because their
   keys are the first to claim global IDs. Later tables — especially
   ones with keys also referenced from other tables — produce
   non-monotonic idx sequences because their keys' IDs were allocated
   in some compile-time order, not in CREATE-emit order.

**The unified row-mapping rule that survives the revision.** At any
CREATE position k in section S, `val_k` is the TSV row number in S for
the entity with that outer_idx. POPULATE record at the same outer_idx
carries the column data for that TSV row. So for each section S:

```
For k in 1..row_count_S:
    entity_id  = CREATE_S.records[k].outer_idx
    tsv_row    = CREATE_S.records[k].val
    POPULATE_S.record_at_outer_idx(entity_id) carries data for tsv_row.
```

For c0_22 the chain is: POPULATE pos k → CREATE pos k → entity =
outer_idx → val = TSV row. For c0_36 the same chain applies; the
idx sequence inside c0_0c happens to be non-monotonic because of
how the entity IDs for those nodes were allocated globally.

## POPULATE record layout for CEO_NODE (`c0 36`)

**Description:** Variable-length records (35 or 36 bytes) covering
ceo_nodes_tables's 7 columns:
`key, ceo_effect_list, point_change_per_turn_if_active, title,
description, icon_path, opinion_topic_modifier`.

The two record shapes encode whether `point_change_per_turn_if_active`
takes its default value (0) or the only other observed value (-1).
3562 of 3568 rows have opener `0x22` (35 bytes, default); 6 rows have
opener `0x23` (36 bytes, explicit `0xff` = -1 as i8).

**35-byte record (col 3 default):**

```
0..1   22 0f                  opener (length = 0x22 + 1 = 35)
2..5   <u32 LE entity_id>     row's global entity ID
6..7   86 37                  section-specific row prefix
8..9   1a 0f                  field-group tag (col 2, ceo_effect_list FK)
10..13 <u32 LE>               ceo_effect_list target entity ID (== entity_id in this table, since col 1 == col 2)
14..15 19 0f                  next-field tag
16..19 <u8 v1> 2b 00 00       col 4 title slot in per-section string list
20..24 0f <u8 v2> 2b 00 00    col 5 description slot
25..29 0f <u8 v3> 2b 00 00    col 6 icon_path slot
30..34 0f <u8 v4> 2b 00 00    col 7 opinion_topic_modifier slot
```

The 4 string-reference fields use either `<v> 2b 00 00` (non-empty
value, allocates a fresh slot in the per-section list) or
`<55> 2a 00 00` (empty value, references the section's sentinel slot
55). All 6 oddball-opener-0x23 rows still have the same `2b`/`2a`
suffix pattern after the col-3 byte.

**36-byte record (col 3 = -1):**

```
0..1   23 0f                  opener (length = 0x23 + 1 = 36)
2..5   <u32 LE entity_id>
6..7   86 37
8..9   1b 0f                  field-group tag advanced by 1 (= "explicit val follows")
10..13 <u32 LE>               ceo_effect_list FK
14..16 1a ff 0f                next-field tag includes col-3 value byte (0xff = -1 as i8)
17..20 <v1> 2b 00 00          col 4
21..25 0f <v2> 2b 00 00       col 5
26..30 0f <v3> 2b 00 00       col 6
31..35 0f <v4> 2b 00 00       col 7
```

The 36-byte form lifts the field-group tag from `1a` to `1b` (consistent
with the CREATE-phase pattern `06/15`→`07/16`→`08/17` where the tag
pair advances when a payload byte is present) and inserts the actual
`0xff` value between the next-field tag bytes.

**Suffix tags `2a` vs `2b` (verified).** A column's value-emission tag
distinguishes "fresh allocation" from "reference to the section's
empty/default sentinel":

| Suffix         | Meaning                              | Byte semantics       |
|----------------|--------------------------------------|----------------------|
| `2b 00 00`     | Non-empty value, new slot allocated  | `<v>` = slot index  |
| `2a 00 00`     | Empty value, references sentinel     | `<v>` = `0x37` (55) |

CEO_NODE rows with empty col 6 or col 7 use `2a 00 00 <0x37>`.
Earlier-section c0_13 (CEO_CATEGORY) only ever used `2a` because none
of its columns are nullable — all title/icon/feed values are always
emitted. The two-suffix convention generalizes:

- `2a` = read from the section's per-column default/sentinel slot
- `2b` = read from the row's per-column allocated slot

**Verified row mapping (sample).** Decoding c0_36's first two records
through the global-entity-ID model:

| POPULATE pos | outer_idx | c0_0c val_k | TSV row in CEO_NODE                                       | col 3 |
|--------------|-----------|-------------|-----------------------------------------------------------|-------|
|  1           | 7096      | 727         | `3k_dlc06_ceo_node_career_generated_common_earth_01_03`   |   0   |
|  2           | 7097      | 343         | `3k_dlc05_ceo_node_career_historical_li_jue_01`           |   0   |
|  3           | 1837      | 3485        | `ep_dyn_ancillary_weapon_axes_of_the_bandit_queen`        |   0   |
|  4           | 1838      | 1788        | `3k_main_ceo_career_historical_cao_xi`                    |   0   |
|  5           | 1839      | 2468        | `3k_main_ceo_career_historical_yi_liao_title`             |   0   |
|  6           | 1840      | 1485        | `3k_main_ancilliary_armour_miao_wanwan_armour_unique`     |   0   |

Each row's 4 string-slot field values increment in lockstep through the
per-section string list (slots 95→98, 99→102, 103→105+sentinel, etc.).
Empty col-7 fields fall back to sentinel slot 55, consistent with the
TSV column emptiness.

## POPULATE record layout for CEO_GROUP (`c0 27`, B-table)

**Description:** 973 rows of `ceo_groups_tables` (a B-table — TSV
parent has just 1 column, `key`). The interesting data is in two C-sub
junctions both embedded inline:

- `ceo_group_ceos_tables` — nested `c0 29` **CEOS_BLOCK** sub-section,
  one fixed 11-byte inner row per `(ceo, trigger_weighting)` entry.
- `ceo_group_spawners_tables` — inline `4f <count> <N × u32>`
  spawner-FK list (the canonical c0_43/c0_24/c0_38 pattern).

**Row layout:**

```
0..k    <varint opener>          length = opener_value + opener_byte_count
k       0f
k+1..   <u32 LE entity_id>
k+5..   80 28                    row-body wrapper (marker 0x28 = CEO_GROUP_DATA_SECTION)
        <varint body_length>
                                ─── body ───
        c0 29 <varint blk_size> <varint row_count>  CEOS_BLOCK sub-section
        <row_count × 11-byte inner record>
        4f <varint count_bytes>  spawner list opener
        <N × u32 LE>             spawner FK entity_ids (FK to c0_0a)
```

**CEOS_BLOCK inner record (fixed 11 bytes):**

```
0..0   0a                       opener (length = 11)
1..1   0f                       inner tag
2..5   <u32 LE>                 ceo entity_id (FK to c0_09)
6..6   0a                       new type tag: f32 LE follows
7..10  <f32 LE>                 trigger_weighting
```

**New tag — `0a` = f32 LE.** First seen here; the same tag is also
the inner row's opener (since `len = 11` happens to equal `0x0a + 1`).
Observed f32 values: 0.1, 0.15, 0.2, 0.25, 0.31, 0.5, 1.0, 5.0 — all
decode cleanly as LE-byte u32 → IEEE-754 f32.

**Asskit dedup rule discovered.** The TSV junctions have many
auto_id-only duplicates AND (rarely) genuine semantic conflicts where
the same `(group, ceo)` pair appears with two different
trigger_weighting values. The binary dedupes at the **`(group, ceo)`**
granularity — keeping ONE weight per ceo per group — not at the
`(group, ceo, weight)` granularity. The largest example is
`3k_main_ceo_group_ancillary_trigger_starting_ancillaries_faction`:
312 TSV rows → 173 distinct (ceo, weight) pairs → 163 distinct ceos
→ 163 binary entries. Roundtrip emit would synthesise one TSV row per
binary entry (with a fresh auto_id) and necessarily lose the asskit's
duplicate/conflicting rows — consistent with the `auto_id is
export-only` invariant.

**Marker pool indices used:**
- 0x27 = `CEO_GROUP_TABLE_POPULATE` (this section)
- 0x28 = `CEO_GROUP_DATA_SECTION` (the `80 28` row-body wrapper)
- 0x29 = `CEOS_BLOCK` (the inner sub-section)

**Verified:** all 973 rows decode and cross-verify against the parent
TSV plus both junction TSVs (with dedup tolerance per the asskit rule
above) — test `ceo_group_populate_decodes_all_rows_against_tsv`.

## POPULATE record layout for INITIAL_DATA (`c0 3a`)

**Description:** 1803 rows of `ceo_initial_datas_tables` — the
largest section by total bytes (828,329 b). TSV has 2 surface columns
(`key`, `template_manager` — same 4-value enum as c0_15 `behviour`).
Each binary row embeds a `c0 3c` SETUP_STAGE_BLOCK holding N stage
records; each stage carries five inline structures matching five
per-stage junction TSVs.

**Row layout:**

```
0..k    <varint opener>
k       0f
k+1..   <u32 LE entity_id>
k+5..6  82 3b                    row wrapper (marker 0x3b = INITIAL_CEOS_RECORD)
        <varint body_length>
                                ─── body ───
        <enum>                   col 2 template_manager (same shape as c0_15)
        c0 3c <varint blk> <varint stage_count>   SETUP_STAGE_BLOCK
          <stage_count stage records>
```

**Stage record layout:**

```
<varint opener>
82 3d                            stage wrapper (marker 0x3d = INITAL_SETUP_STAGE_INFO)
<varint stage_body_length>
                                ─── stage body ───
c0 3e <varint blk> <varint rc>   CEO_STARTING_POINTS_PAIRS_BLOCK
  <rc inner rows>                06 0f <u32 ceo> <u8 NULL or 16 <u8>>
                                 = (active_ceo, starting_points_delta) pairs
c0 3f <varint blk> <varint rc>   SPAWNER_STARTING_POINTS_PAIRS_BLOCK
  <rc inner rows>                same shape as c0_3e
                                 = (active_spawner, starting_points) pairs
4f <varint> <N × u32>            scripted_permissions FKs (→ c0_0d)
c0 40 <varint blk> <varint rc>   INITIAL_EQUIPMENT_BLOCK
  <rc inner rows>                0c 14 0f <u32 cat> 0f <u32 ceo> <target enum>
                                 = (category, slot_index, equipped_ceo, target)
4f <varint> <N × u32>            triggers FKs (→ c0_10)
```

**Stages are ordered by `ceo_initial_data_to_stages_tables.stage_order`
ascending.** The TSV junction table is Category A (RPFM-handled, not
in .ccd as its own section), but the binary uses it implicitly: the
N stage records embedded per initial_data correspond, in order, to
the TSV rows for that initial_data sorted by `stage_order`.

**Inner-row pair format.** `c0 3e` and `c0 3f` inner rows carry a u8
column (`starting_points_delta` or `starting_points`) with the
established 3-form encoding: `06 0f <u32 fk> 14` (7 bytes, value 0),
`06 0f <u32 fk> 15` (7 bytes, value 1), or `07 0f <u32 fk> 16 <u8>`
(8 bytes, explicit). The reference data has `delta` ∈ {0, 1, 6, 8,
10} for active_ceos and always 0 for active_spawners.

**Equipment inner row** is fixed 13 bytes in the reference data
(`0c 14 0f <u32 cat> 0f <u32 ceo> 14`) because every TSV row has
`slot_index=0` and `target=character_equipment`. Non-default forms
aren't observed and would lengthen the row by the same NULL→explicit
delta as elsewhere; the decoder bails clearly if it ever sees one.

**Asskit drops empty stages on compile.** A stage with **zero rows in
all five junction TSVs** doesn't get a binary stage record. Concrete:
`3k_main_ceo_initial_data_faction_zhang_lu` has 4 TSV `to_stages`
entries but only 3 binary stages — `_stage1` (which has no junction
rows anywhere) is compiled away. Roundtrip therefore can't recover
the dropped stage's identity (no binary trace).

**Junction data is denormalised per initial_data.** Each shared stage's
contents are re-embedded once per initial_data that includes that
stage. Total binary active_ceo entries = 29,407 while total TSV
active_ceos rows = 12,375 (≈2.4× expansion). Same shape as c0_15 /
c0_20's `all_ceos` denormalisation; the encoder needs to reconstruct
the binary's expanded form on every TSV→ccd write.

**Marker pool indices used:**
- 0x3a = `INITAL_CEO_TABLE_POPULATE` (asskit *sic* — `INITAL`)
- 0x3b = `INITIAL_CEOS_RECORD` (the `82 3b` row wrapper)
- 0x3c = `SETUP_STAGE_BLOCK` (the `c0 3c` stage container)
- 0x3d = `INITAL_SETUP_STAGE_INFO` (the `82 3d` stage wrapper)
- 0x3e = `CEO_STARTING_POINTS_PAIRS_BLOCK` (active_ceos sub-section)
- 0x3f = `SPAWNER_STARTING_POINTS_PAIRS_BLOCK` (active_spawners sub-section)
- 0x40 = `INITIAL_EQUIPMENT_BLOCK` (equipments sub-section)

**Verified:** all 1803 rows decode end-to-end. Per row: template_manager
enum matches TSV; binary stage count = TSV `to_stages` count *minus*
empty stages; binary stages match TSV-stage-keys positionally
(stage_order ascending); each stage's five junction lists are
set-equal to the TSV's per-stage junction rows. Test:
`ceo_initial_data_populate_decodes_all_rows_against_tsv`.

## POPULATE record layout for TEMPLATE_MANAGER (`c0 15`)

**Description:** 14 rows of `ceo_template_managers_tables` — the
densest section in the .ccd by bytes-per-row (average ~4140 b/row).
TSV has 2 surface columns (`key`, `behviour` — asskit typo for
"behaviour"; values come from
`ceo_template_manager_types_tables` which has 4 entries:
character/faction/only_display/world). Each binary row embeds:

- Two `80 17` **limit-group sub-blocks** (local-scope, then
  global-scope). Each holds 3 nested sub-sections matching the
  `ceo_template_manager_ceo_limits_tables` rows for this manager,
  split by which target column is set:
    - `c0 18` = ceo_category_to_limit entries
    - `c0 19` = ceo_to_limit entries
    - `c0 1a` = ceo_node_to_limit entries
- One `c0 1b` sub-section holding the
  `ceo_template_manager_ceo_spawn_limits_tables` rows.
- Four `4f`-pattern u32 lists.

**Row layout:**

```
0..k    <varint opener>          length = opener_value + opener_byte_count
k       0f
k+1..   <u32 LE entity_id>
k+5..6  80 16                    row-body wrapper (marker 0x16 = CEO_TEMPLATE_MANAGER_DATA_SECTION)
        <varint body_length>
                                ─── body ───
        <enum>                   col 2 behviour: 14=character, 15=faction, 16 <u8>=explicit (02=world)
        80 17 <varint blk_len>   LOCAL_LIMITS_GROUP
          c0 18 <hdr> <rows>     ceo_category_to_limit entries (local)
          c0 19 <hdr> <rows>     ceo_to_limit entries (local)
          c0 1a <hdr> <rows>     ceo_node_to_limit entries (local)
        80 17 <varint blk_len>   GLOBAL_LIMITS_GROUP
          c0 18 <hdr> <rows>     ceo_category_to_limit entries (global)
          c0 19 <hdr> <rows>     ceo_to_limit entries (global)
          c0 1a <hdr> <rows>     ceo_node_to_limit entries (global)
        c0 1b <hdr> <rows>       spawn_limits sub-section
        4f <varint> <N×u32>      supported_categories with can_spawn_ceos=true (FKs to c0_02)
        4f <varint> <N×u32>      supported_categories with can_own_ceos=true (FKs to c0_02)
        4f <varint> <N×u32>      all_ceos expansion (FKs to c0_09)
        4f <varint> <N×u32>      spawner list (FKs to c0_0a — see below)
```

**4-value enum, new explicit-form usage.** The `behviour` column has
4 possible values. Most rows use the established NULL forms (`14` =
default 0 = `character_ceo_manager`, `15` = default 1 =
`faction_ceo_manager`). One row (`3k_main_ceo_template_manager_world_generic`)
uses the explicit `16 <u8>` form with value `02` — the first time
we've seen `16` used to encode an enum index ≥ 2. Maps:
0=character, 1=faction, 2=world. `only_display` (the 4th enum entry)
isn't observed in the reference and so its byte value is unconfirmed
(presumably `03`).

**The 4th `4f` list is a spawner list, not a ceo list.** Despite
sitting alongside `all_ceos` and having a similar shape, every entry
in this list resolves into c0_0a (`ceo_spawners_tables`), not c0_09.
The exact derivation rule isn't fully pinned down — for
`character_generic`, 451 character-scoped spawners target ceos in
the manager's expansion but the binary stores only 437; for nanman,
346 derivable spawners → 298 in binary. Best guess: spawners that
target one of `all_ceos` *and* satisfy some additional scope filter
not yet identified. Decoded as `Vec<u32>`; each entry is verified to
resolve into c0_0a but the *set* isn't strictly checked against a
derived TSV expansion.

**Asskit `(manager, target)` dedup applies to `ceo_to_limit` rows.**
The TSV `world_generic`/global/ceo_to_limit bucket has 899 rows but
only 898 distinct ceo keys — one duplicate collapses in the binary.
This is the same `(parent, child)` dedup rule observed in c0_27 /
c0_38 and contrasts with c0_45's no-dedup pattern.

**The `ceo_template_manager_campaign_lookups_tables` junction is not
in c0_15.** Same story as c0_20's campaign_lookups — campaign / faction
/ culture references that aren't CEO-internal FKs. Almost certainly
lives in the trailer `86 4a` super-sections.

**Marker pool indices used:**
- 0x15 = `CEO_TEMPLATE_MANAGER_TABLE_POPULATE` (this section)
- 0x16 = `CEO_TEMPLATE_MANAGER_DATA_SECTION` (the `80 16` row-body wrapper)
- 0x17 = (a wrapping marker for the two limit-group sub-blocks; pool
  name not yet confirmed, but contextually `CEO_LIMITS_GROUP`)
- 0x18 = (CEO_CATEGORY_LIMITS_BLOCK; pool name unconfirmed)
- 0x19 = (CEO_LIMITS_BLOCK; pool name unconfirmed)
- 0x1a = (CEO_NODE_LIMITS_BLOCK; pool name unconfirmed)
- 0x1b = (SPAWN_LIMITS_BLOCK; pool name unconfirmed)

**Verified:** all 14 rows decode end-to-end. Per row: behviour enum
matches TSV; per-bucket limit counts (local/global × cat/ceo/node)
match TSV-derived distinct-target counts (with asskit dedup);
spawn-limit row count matches TSV; supported_spawn_categories and
supported_own_categories sets match TSV; all_ceos expansion matches
the TSV-derived `groups → ceos` set. Test:
`ceo_template_manager_populate_decodes_all_rows_against_tsv`.

## POPULATE record layout for EQUIPMENT_MANAGER (`c0 20`)

**Description:** 29 rows of `ceo_equipment_managers_tables`. TSV has 2
surface columns (`key`, `exists_in_location`); each binary row also
carries two inline u32 lists totaling most of the row bytes.

**Row layout:**

```
0..k    <varint opener>          length = opener_value + opener_byte_count
k       0f
k+1..   <u32 LE entity_id>
k+5..6  84 21                    row-body wrapper (marker 0x21 = CEO_EQUIPMENT_MANAGER_DATA_SECTION)
        <varint body_length>
                                ─── body ───
        14|15                    col 2 exists_in_location (14=character_equipment, 15=faction_equipment)
        4f <varint> <N×u32>      to_category_managers junction (FKs to c0_06)
        4f <varint> <N×u32>      all_ceos — expanded list of every ceo this manager covers (FKs to c0_09)
```

**`all_ceos` is denormalised.** The TSV's
`ceo_equipment_manager_all_possible_ceos_tables` stores rows of
`(equipment_manager, include_ceo_group)` (450 rows total). The binary
*expands* these group references via `ceo_group_ceos_tables` and
stores the flat ceo-id set per manager — so `all_ceos` for a single
`character_equipment` row is ~2,500–2,700 ceo entity_ids (the cross
product of its included groups). The expansion is verified in the
test by deriving the expected set from the TSV (manager → groups →
ceos) and asserting set equality against the binary.

For `faction_equipment` rows the lists are much smaller (0–70 ceos
each — they cover faction-specific subsets rather than the global
character-ceo pool).

**Two TSV junctions are not encoded in c0_20:**

- `ceo_equipment_manager_all_possible_ceos_tables` — the *source*
  of `all_ceos` but stored expanded (group→ceos), not as group keys.
- `ceo_equipment_manager_campaign_lookups_tables` — campaign/faction/
  culture references that aren't CEO-internal FKs. Likely lives in
  the trailer `86 4a` super-sections (these are still undecoded).

**Marker pool indices used:**
- 0x20 = `CEO_EQUIPMENT_MANAGER_TABLE_POPULATE` (this section)
- 0x21 = `CEO_EQUIPMENT_MANAGER_DATA_SECTION` (the `84 21` row-body wrapper)

**Verified:** all 29 rows decode end-to-end. Per row:
- `exists_in_location` matches TSV col 2.
- `to_category_managers` set equality with TSV junction (290 entries
  total = TSV row count).
- `all_ceos` set equality with the expansion from TSV
  `(manager → include_ceo_group → ceos)` via `ceo_group_ceos_tables`.

Test: `ceo_equipment_manager_populate_decodes_all_rows_against_tsv`.

## POPULATE record layout for PERMISSIONS (`c0 1c`, B-table)

**Description:** 759 rows of `ceo_permissions_tables` (a B-table — TSV
parent has just 1 column, `key`, with 0 orphans). Each row wraps a
nested `c0 1e` LOCATION_PERMISSIONS_BLOCK that carries the same
per-permission metadata block-type that c0_38 also embeds (in c0_38's
case, one such block per scripted-permission row; here, one per
permission). The block-internal data isn't decoded — none of its bytes
map to TSV columns.

**Row layout:**

```
0..k    <varint opener>          length = opener_value + opener_byte_count
k       0f
k+1..   <u32 LE entity_id>
k+5..6  84 1d                    row-body wrapper (marker 0x1d = PERMISSIONS_DATA_SECTION)
        <varint body_length>
                                ─── body ───
        c0 1e <varint blk_size>  nested LOCATION_PERMISSIONS_BLOCK (marker 0x1e)
        <varint row_count>       always 5 in the reference
        <blk_size bytes>         opaque (per-permission rule metadata; not decoded)
```

**Fixed inner row count = 5.** Across all 759 rows, the nested c0_1e
section has exactly 5 inner records (3,795 inner rows total). Inner
records are variable-length (the per-row size ranges from ~146 to
~1158 bytes for the outer block), and the inner records use the
`82 NN`-style row prefix with further `80 1f`-wrapped
`CEO_AND_SPAWNER_PERMISSIONS_SECTION` sub-blocks — same shape c0_38
documents at its end. Decoding the inner block in detail is a
follow-up that doesn't affect TSV emit.

**Marker pool indices used:**
- 0x1c = `PERMISSIONS_TABLE_POPULATE` (this section)
- 0x1d = `PERMISSIONS_DATA_SECTION` (the `84 1d` row-body wrapper)
- 0x1e = `LOCATION_PERMISSIONS_BLOCK` (the nested `c0 1e` sub-section)
- 0x1f = `CEO_AND_SPAWNER_PERMISSIONS_SECTION` (the `80 1f` sub-blocks
  inside each c0_1e inner row — not yet decoded)

**Verified:** all 759 rows decode end-to-end; every entity_id resolves
into c0_04 (PERMISSIONS_TABLE_CREATE); the set of resolved keys equals
the TSV key set; the inner c0_1e row count is exactly 5 in every row
(asserted by the decoder). Test:
`ceo_permissions_populate_decodes_all_rows_against_tsv`.

## POPULATE record layout for CEO (`c0 2a`)

**Description:** 3176 rows of `ceos_tables`. TSV has 18 columns but the
.ccd compiles **only 15 of them** into c0_2a:

- **`key` (col 1)** — implicit (recovered via entity_id → c0_09 row).
- **`turns_to_expire` (col 5)** — *not in .ccd*. Only 2 of 3176 rows
  have a non-zero value (10 each); the column is compiled away and
  must be reconstructed from elsewhere (likely c0_15
  CEO_TEMPLATE_MANAGER) on TSV emit.

Each row also embeds three C-sub junctions inline (`4f <varint
count_bytes> <N × u32 LE>` lists) plus two loc-key `StringSlot`s that
have no TSV counterpart (loc strings live in the localisation file,
not `data__.tsv`):

- `ceo_can_equip_requirements_tables` — empty in the reference (TSV
  has 0 rows).
- `ceo_anti_ceo_pairs_tables` — **bidirectional**: each TSV row
  `(ceo, anti_ceo)` contributes *two* binary entries (once in each
  ceo's list). 247 TSV rows → 494 binary entries.
- `ceo_equipped_set_bonus_ceos_tables` *(reverse direction)* — list
  of set-bonus FKs containing this ceo. The forward direction
  (set_bonus → ceos) is already encoded in c0_24; c0_2a stores the
  reverse.

**Row layout:**

```
0..k    <varint opener>          length = opener_value + opener_byte_count
k       0f
k+1..   <u32 LE entity_id>
k+5..6  8e 2b                    row prefix (wrapper 0x8e + marker 0x2b = CEO_RECORD)
        <varint body_length>
                                ─── body ───
        0f <u32 LE>              col 3: category FK → c0_02
        15                       col 4 priority (always NULL=1 form)
        14                       (always `14`; likely col 10 inheritance_chance NULL=0)
        <i8_NULL_or_explicit>    col 6 point_change_per_turn_if_inactive
        <i8_NULL_or_explicit>    col 7 point_change_per_turn_while_active
        <i8_NULL_or_explicit>    col 18 point_change_per_turn_while_equipped
        14|15                    col 2 exists_in_location (14=char_ceo, 15=faction_ceo)
        14|15                    col 17 equipped_in_location (14=char_equip, 15=faction_equip)
        80 2c 04 c0 2d 00 00     CEO_REQUIREMENTS_SECTION sub-block #1 (always empty)
        80 2c 04 c0 2d 00 00     CEO_REQUIREMENTS_SECTION sub-block #2 (always empty)
        4f <varint> <N×u32>      can_equip_requirements junction (always empty)
        0f <u16> 00 00           col 8 provides_scripted_permissions_on_spawn slot
                                 (always 0x2a37 empty sentinel)
        4f <varint> <N×u32>      anti_ceo_pairs junction
        0f <u16> 00 00           loc-key slot #1 (NOT in TSV; skipped)
        <bool 12|13>             col 9 can_be_looted_post_battle
        07 00 00                 3-byte constant (unresolved meaning)
        <bool 12|13>             col 11 can_be_traded_in_diplomacy
        <bool 12|13>             col 12 can_be_stolen
        0f <u32 LE>              col 13: rarity FK → c0_12
        4f <varint> <N×u32>      set_bonus_ceos junction (reverse direction)
        <bool 12|13>             col 14 can_be_unequipped
        <bool 12|13>             col 15 can_be_transferred_if_equipped
        <bool 12|13>             col 16 cannot_reequip_until_next_round_if_unequipped
```

**New wrapper byte — `0x8e`.** Previous row-prefix wrappers had high
nibble `0x80/0x82/0x84/0x86`; c0_2a uses `0x8e`. The low-nibble flag
bits (`0e` vs the values seen elsewhere) are not yet decoded, but
`0x8e` is constant across all 3176 rows.

**Two empty `c0_2d` sub-blocks per row.** Each is a 7-byte
`80 2c 04 c0 2d 00 00` (wrapper marker 0x2c = CEO_REQUIREMENTS_SECTION,
varint body_len=4, nested `c0 2d 00 00` = empty MATCH_ANY_CEO_SET_BLOCK
with block_size=0, row_count=0). Both are empty across all 3176 rows
in the reference, but the two slots exist regardless — analogous to
c0_41's two trailing empty c0_31 sub-blocks.

**The 3-byte `07 00 00` constant.** Sits between col 9 and col 11 in
every row (its only variations across the section are the surrounding
bool tags that flip with TSV values). Doesn't correspond to any TSV
column whose value would be 7; treat as format-internal padding for
now. Possible interpretations include an unresolved NULL-form for a
non-TSV column, or a reserved field.

**Marker pool indices used:**
- 0x2a = `CEO_TABLE_POPULATE` (this section)
- 0x2b = `CEO_RECORD` (the `8e 2b` row prefix)
- 0x2c = `CEO_REQUIREMENTS_SECTION` (the `80 2c` empty sub-blocks)
- 0x2d = `MATCH_ANY_CEO_SET_BLOCK` (the nested `c0 2d` inside each
  CEO_REQUIREMENTS_SECTION)

**Verified:** all 3176 rows decode and cross-verify against
`ceos_tables/data__.tsv` for 15 columns (key implicit; turns_to_expire
not in .ccd) plus both non-empty junctions:
- anti_ceos: 494 binary entries = 2 × 247 TSV rows (bidirectional).
- set_bonuses: 457 binary entries — matches the TSV's per-ceo distinct
  set-bonus set. (Note 457 ≠ 413 TSV rows because some set_bonuses
  have the same ceo listed multiple times in TSV; the binary collapses
  per ceo to a distinct set.)

Test: `ceo_populate_decodes_all_rows_against_tsv`.

## POPULATE record layout for EFFECTS_LIST (`c0 45`, B-table)

**Description:** 3472 rows of `ceo_effect_lists_tables` (a B-table —
TSV parent has just 1 column, `key`, with 2 orphans that no other
ceo_db TSV references). The interesting data is in one C-sub junction
embedded inline:

- `ceo_effect_list_to_effects_tables` — nested `c2 47` **EFFECT_INFOS_BLOCK**
  sub-section, one variable-length inner row per junction entry
  (4 surface columns: `effect, value, effect_scope, optional_only_in_game_mode`;
  the parent FK is implicit and `auto_id` is export-only).

**Row layout:**

```
0..k    <varint opener>          length = opener_value + opener_byte_count
k       0f
k+1..   <u32 LE entity_id>
k+5..   80 46                    row-body wrapper (marker 0x46 = EFFECTS_LIST_DATA_SECTION)
        <varint body_length>
                                ─── body ───
        c2 47 <varint blk_size> <varint row_count>  EFFECT_INFOS_BLOCK
        <row_count × inner record (17 or 21 bytes)>
```

**NEW MARKER VARIANT — `c2 NN`.** Unlike CEOS_BLOCK (`c0 29`) inside
c0_27 or LOCATION_PERMISSIONS_BLOCK (`c0 1e`) inside c0_38, this
nested sub-section's marker byte is **`c2 47`** rather than `c0 47`.
Structurally the header is identical to a normal `c0 NN` section
(`<marker> <varint blk_size> <varint row_count> <body>`); only the
leading byte differs. This is the first and so far only `c2 NN`
marker observed in the .ccd. Semantics of the `c2` prefix are
unresolved; for now, parse it as a c0-variant. Marker pool slot
0x47 is named `EFFECT_INFOS_BLOCK`.

**Inner row — variant A (21 bytes, opener `0x14`, explicit value):**

```
0      14                        opener (length = 21)
1      0f
2..5   <u32 LE>                  effect string slot (low u16, high u16 = 0)
6      0a                        f32-tag (same `0a` = f32 LE as c0_27)
7..10  <f32 LE>                  value
11     0f
12..15 <u32 LE>                  effect_scope string slot
16     0f
17..20 <u32 LE>                  optional_only_in_game_mode string slot
```

**Inner row — variant B (17 bytes, opener `0x10`, value defaults to 0.0):**

```
0      10                        opener (length = 17)
1      0f
2..5   <u32 LE>                  effect string slot
6      1d                        NULL-form value tag (implicit 0.0)
7      0f
8..11  <u32 LE>                  effect_scope string slot
12     0f
13..16 <u32 LE>                  optional_only_in_game_mode string slot
```

The `1d` NULL-form tag follows the established "default value
collapses tag-pair → single tag" pattern (c0_22 `12/13` bools;
c0_41 `14/15` enum NULL forms; c0_43 `14/16` num_to_target). For
the `value` column the default is `0.0`; 851 of 17,317 TSV rows
have `value == 0.0` and consequently take the 17-byte form.

**Slot allocation.** Every inner-row column (effect, scope, mode)
references a `StringSlot` (low u16 inside a `<u16> 00 00` field).
Each distinct effect-string maps to a unique slot, and likewise for
scope and mode strings — verified globally: the binary's count of
distinct effect-slots (1116), scope-slots (15), and mode-slots
(4) matches the TSV's distinct-string count for each column. Mode
slot **`0x2a37`** is the empty sentinel (same value as c0_36's
`CEO_NODE_EMPTY` — 16,459 of 17,317 junction rows have a blank
`optional_only_in_game_mode` and use this slot).

**No dedup — every TSV row is materialised.** Unlike c0_27 (which
collapses same-`(group, ceo)` pairs across multiple TSV rows) or
c0_38 (which drops the auto_id-only `lu_xun` duplicate), this
junction stores **one binary entry per TSV row, even when two TSV
rows are byte-identical except for `auto_id`**. Concrete example:
`3k_main_ancillary_accessory_crane_feather_fan` has 5 TSV rows of
which two are full duplicates (same effect/value/scope/mode); the
binary stores 5 entries. Total binary inner rows = 17,317 = total
TSV junction rows.

This is a *new* dedup-rule data point: the asskit's collapsing
behaviour is per-table, not universal. For c0_45 there is no
collapse at all — `auto_id` is the only column the encoder strips
when going TSV → .ccd, but identical rows are preserved.

**Marker pool indices used:**
- 0x45 = `EFFECTS_LIST_TABLE_POPULATE` (this section)
- 0x46 = `EFFECTS_LIST_DATA_SECTION` (the `80 46` row-body wrapper)
- 0x47 = `EFFECT_INFOS_BLOCK` (the inner `c2 47` sub-section)

**Verified:** all 3472 parent rows + 17,317 inner rows decode and
cross-verify against `ceo_effect_lists_tables/data__.tsv` and
`ceo_effect_list_to_effects_tables/data__.tsv` — test
`ceo_effect_list_populate_decodes_all_rows_against_tsv`. The test
asserts: (1) parent entity_ids cover c0_11 exactly; (2) per parent,
binary inner row count equals TSV row count; (3) per-parent
occurrence-count histograms match between binary slot-ids and TSV
strings for each column (effect / scope / mode); (4) per-parent
value sets match; (5) per-parent count of `mode_slot == 0x2a37`
equals count of TSV blank-mode rows; (6) global distinct-slot count
per column equals global distinct-string count per column in TSV.

## POPULATE record layout for SCRIPTED_PERMISSIONS (`c0 38`)

**Description:** 758 rows × ~456..1064 b/row. TSV schema is tiny —
just 2 columns (`key, exists_in_and_provides_permission_to_location`) —
but each row carries a much larger nested
`LOCATION_PERMISSIONS_BLOCK` (c0_1e) holding per-permission rule data
that is NOT in any of the 63 TSV directories (it's metadata derivable
from the assembly kit's `*_permissions_*` permissions schema).

**Surface row layout (decoded by `decode_ceo_scripted_permissions_populate`):**

```
0..k    <varint opener>          length = opener_value + opener_byte_count
k       0f
k+1..   <u32 LE entity_id>
k+5..   84 39                    row-body wrapper marker
        <varint body_length>     body bytes follow
                                ─── body ───
        14 | 15                  exists_in_location enum (same bytes as c0_2e/c0_43)
        4f <varint count_bytes>  permission-FK list opener
        <N × u32 LE>             permission entity_ids (FK to c0_04, ceo_permissions B-table)
        c0 1e <varint blk_size>  nested LOCATION_PERMISSIONS_BLOCK
        <varint row_count>
        <blk_size bytes of c0_1e body — not yet decoded>
```

**Row-body wrapper differs from c0_2e.** Where c0_2e uses `80 2f`,
c0_38 uses `84 39`. Both wrappers carry a varint body length agreeing
with the outer opener; the high nibble `80` vs `84` is not yet
explained.

**Junction is the inline `4f` list** — NOT the c0_1e block. Each entry
is a permission entity_id from c0_04 (the ceo_permissions B-table).
This is the third section after c0_24 and c0_43 to use the
`4f <count> <N × u32>` pattern, confirming it as the canonical
"embedded entity_id list" form.

**Duplicate-junction handling.** The reference TSV has 759 rows in
`ceo_scripted_permissions_to_permissions_tables` but only 758 distinct
`(scripted_permissions, permissions)` pairs. The duplicate is for
`*_lu_xun` (same pair appears twice with different `auto_id`s — a
data error in the asskit). The binary stores 1 entry per distinct
pair. Per the established invariant that `auto_id` is export-only and
need not roundtrip, this is the correct behaviour.

**Marker-pool name evidence.** Decoded from the 40-entry marker pool
at 0x002d8968:
- 0x1c = `PERMISSIONS_TABLE_POPULATE` (B-table)
- 0x1d = `PERMISSIONS_DATA_SECTION`
- 0x1e = `LOCATION_PERMISSIONS_BLOCK` (the nested block in c0_38 rows)
- 0x1f = `CEO_AND_SPAWNER_PERMISSIONS_SECTION` (a `80 1f`-wrapped sub-block seen inside c0_1e bodies — to be decoded later)

The `LOCATION_PERMISSIONS_BLOCK` row body in c0_1e starts with a
`82 NN`-style row prefix and contains further `80 1f`-wrapped
`CEO_AND_SPAWNER_PERMISSIONS_SECTION` sub-blocks; per-row sizes vary
enormously (433..~1041 b). Decoding this block in detail is a
follow-up task; it isn't required for parent-TSV emission since none
of its bytes correspond to TSV columns in
`ceo_scripted_permissions_tables` or
`ceo_scripted_permissions_to_permissions_tables`.

**Verified:** all 758 rows decode and the surface fields cross-verify
against the parent TSV + junction TSV (with the duplicate `lu_xun`
pair deduplicated) — test
`ceo_scripted_permissions_populate_decodes_all_rows_against_tsv`.

## POPULATE record layout for SPAWNER (`c0 2e`)

**Description:** 868 rows of `ceo_spawners_tables` (13 TSV columns).
Almost every column is highly compressible — 4 booleans are always
`false`, `min_points` and `points_change_disabled` are always 0,
`spawn_threshold`/`max_points` are usually 1 and
`points_change_enabled` is usually 0. The bulk of compression is
achieved through the NULL-form tag-pair collapse on every nullable
column.

**Row body wrapper.** Unlike c0_24 (which uses a 2-byte prefix), c0_2e
inserts a `80 2f <varint body_length>` wrapper between the entity id
and the column payload. The wrapper's body length redundantly agrees
with the outer opener (`row_length = opener_value + opener_byte_count`
and `body_length = row_length − 9` for 1-byte openers).

**Record layout:**

```
0      <opener byte>            length = opener + 1 (all observed openers < 0x80)
1      0f
2..5   <u32 LE entity_id>
6..7   80 2f                    row-body wrapper marker
8..    <varint body_length>     body bytes follow (= row_length − 9)
                                ─── body (column payload) ───
       <u8 nullable>            spawn_threshold       (15 = NULL→1; 16 <u8> = explicit)
       <u8 nullable>            min_points            (14 = NULL→0; 16 <u8> = explicit)
       <u8 nullable>            max_points            (15 = NULL→1; 16 <u8> = explicit)
       <i8 nullable>            points_change_enabled  (19 = NULL→0; 1a <i8> = explicit)
       <i8 nullable>            points_change_disabled (19 = NULL→0; 1a <i8> = explicit)
       <bool> <bool> <bool> <bool>   four bool columns (12=T / 13=F)
       14 | 15                  exists_in_location (14 = character_ceo_manager, 15 = faction)
       0f <u32 LE>              spawns_ceo FK to c0_09
       80 30 04 c0 31 00 00     empty c0_31 sub-block #1 (junction, always empty in ref)
       80 30 04 c0 31 00 00     empty c0_31 sub-block #2 (junction, always empty in ref)
       0f <u16 LE> 00 00        provides_scripted_permissions_on_spawn slot (always 0x2a37 empty)
```

**Row-size variants (3 openers seen):**

| Opener | Rows | Length | Explicit fields                                              |
|--------|------|-------:|--------------------------------------------------------------|
| `0x2a` |  749 |    43  | none — every nullable column uses its NULL-form tag          |
| `0x2b` |   44 | (split)| exactly one explicit field (30 enabled=-1 alone, 1 max=9)    |
| `0x2d` |   46 |        | three explicit fields (spawn=max ≠ 1 AND enabled=-1; 88 rows)|

The 86 (spawn=max=100) + 2 (spawn=max=10) = 88 rows with opener `0x2d`
all match the pattern `spawn_threshold = max_points` AND
`points_change_enabled = -1`. Combined with the bool/i8 NULL-form
collapse this gives byte-level evidence that explicit-tag emissions
are perfectly correlated with TSV explicit values.

**Signed-int NULL form is `19`.** First seen in c0_24 for `sort_order`,
c0_2e uses it twice (both points_change_* columns). It is the signed
analogue of unsigned `15` (= 1) — a single-byte representation of
value 0 saving 1 byte over `1a 00`.

**Two empty c0_31 sub-blocks per row.** Same `80 30 04 c0 31 00 00`
shape as c0_41 has. One of the two is
`ceo_spawner_can_spawn_requirements_tables` (0 rows in reference);
the other corresponds to a second junction table also empty in the
reference. Both decode identically.

**Verified:** all 868 rows decode and cross-verify against the parent
TSV — test `ceo_spawner_populate_decodes_all_rows_against_tsv`.

## POPULATE record layout for EQUIPPED_SET_BONUS (`c0 24`)

**Description:** Variable-length records (~32..100+ bytes) for the 132
rows of `ceo_equipped_set_bonuses_tables` (6 TSV columns:
`key, location, title, description, icon_path, sort_order`). Each row
also embeds two C-sub junction tables inline:

- `ceo_equipped_set_bonus_ceos_tables` — N ceo FKs, list encoded with
  the c0_43 `4f` pattern.
- `ceo_equipped_set_bonus_effect_bundles_tables` — nested `c0 26`
  sub-section, one inner row per `(num_ceos_equipped, ceo_effect_list)`
  bundle.

**Record layout:**

```
0..k    <varint opener>          length-prefix; total bytes = opener_value + opener_byte_count
k       0f                       row inner tag
k+1..   <u32 LE entity_id>
k+5..   86 25                    section-specific row prefix
k+7..   <varint group_lead>      = bytes from `location` byte to row end
        14 | 15                  location enum (14 = character_equipment, 15 = faction_equipment)
        4f <varint byte_count>   ceos-in-set FK list opener
        <N × u32 LE>             N = byte_count / 4 ceo entity_ids (FK to c0_09)
        c0 26 <varint block_size> <varint row_count>   nested effect-bundle sub-section
          <M × inner record>     M = row_count rows, 7 or 8 bytes each
        0f <u16 LE> 00 00        title StringSlot
        0f <u16 LE> 00 00        description StringSlot
        0f <u16 LE> 00 00        icon_path StringSlot (0x2a37 = empty)
        19 | 1a <i8>             sort_order (19 = NULL/0; 1a <i8> = explicit signed)
```

**Effect-bundle inner record (c0_26):**

| Bytes | Layout                                  | Meaning                          |
|-------|-----------------------------------------|----------------------------------|
| 8     | `07 16 <u8 num_ceos> 0f <u32 LE effect_list>` | explicit num_ceos (1..N)   |
| 7     | `06 14         0f <u32 LE effect_list>` | NULL form, num_ceos = 0          |

The tag-pair collapse `(07, 16, <u8=0>) → (06, 14)` is the same +1
opcode/payload trick the CREATE phase uses (06/15 ↔ 07/16 ↔ 08/17) and
that c0_24 itself uses for `sort_order = 0` (`19` instead of `1a 00`).
One sub-row at offset 0x000b6e6e is the only observed 7-byte form
(the `empty_effects` bundle for `*_authority_locked`).

**Empty cases.** One set_bonus (`3k_mtu_item_set_master_writer`,
entity 886) has 0 ceos AND 0 effect_bundles: row collapses to 32 bytes
with `4f 00` (empty list) and `c0 26 00 00` (empty sub-section header).
62 of 132 rows have an empty icon_path, which uses the shared global
empty sentinel **slot `0x2a37`** — the same value c0_36 uses for empty
loc-key fields and c0_41 uses for empty FK columns.

**`sort_order` signed-int NULL form.** Tag `19` is the signed-int
analogue of unsigned `15` (= 1) — a single-byte representation of
value 0, saving 1 byte vs `1a 00`. 67 of 132 rows (sort_order = 0)
use the `19` form.

**Verified:** all 132 rows decode and cross-verify against the parent
TSV plus both junction TSVs (`ceo_equipped_set_bonus_ceos_tables`,
`ceo_equipped_set_bonus_effect_bundles_tables`) — test
`ceo_equipped_set_bonus_populate_decodes_all_rows_against_tsv`. The
test also confirms title/description slots are unique per non-empty
TSV value across the whole section.

## POPULATE record layout for CEO_TRIGGER_TARGET (`c0 41`)

**Description:** Variable-length records (39 / 40 / 41 bytes) for
ceo_trigger_targets_tables's 7 columns:
`key, trigger_behaviour, target_individual_ceo, target_group,
num_to_target, min_points_applied, max_points_applied`. 214 rows.

The size variants encode whether `trigger_behaviour` uses its NULL-form
tag (1 byte) vs an explicit u8 tag (2 bytes), and likewise for
`num_to_target`:

| Opener | Rows | Length | `trigger_behaviour` | `num_to_target` |
|--------|------|-------:|---------------------|-----------------|
| `0x26` |   15 |    39  | NULL form (`14`) → 0 | NULL form (`15`) → 1 |
| `0x27` |  197 |    40  | explicit (`16 <u8>`) | NULL form (`15`) → 1 |
| `0x28` |    2 |    41  | explicit (`16 <u8>`) | explicit (`16 <u8>`) |

**40-byte record (the common case):**

```
0..0   27                       opener (length = 0x27 + 1 = 40)
1      0f                       row inner tag
2..5   <u32 LE entity_id>       row's global entity ID
6..7   82 42                    section-specific row prefix
8      1f                       field-group lead varint (= 31)
9..10  16 <u8>                  col 2 trigger_behaviour (explicit u8)
11     0f
12..15 <u32 LE>                 col 3 target_individual_ceo FK (10807 = empty)
16     0f
17..20 <u32 LE>                 col 4 target_group FK (10807 = empty)
21     15                       col 5 num_to_target (NULL → 1)
22..23 1a <i8>                  col 6 min_points_applied (SIGNED i8)
24..25 1a <i8>                  col 7 max_points_applied (SIGNED i8)
26..32 80 30 04 c0 31 00 00     empty c0_31 sub-block #1
33..39 80 30 04 c0 31 00 00     empty c0_31 sub-block #2
```

**39-byte record:** identical except offsets 8..10 collapse from
`1f 16 <u8>` to `1e 14` — the group-lead drops by 1, and the
`16 <u8>` tag-pair drops to a single NULL-form `14` byte (value 0 →
`all_ceos_and_spawners`). All downstream offsets shift by −1.

**41-byte record:** group-lead becomes `20` and col 5 num_to_target
expands from `15` to `16 <u8>` (explicit 3 or 4 — the only two non-1
values in the reference TSV).

**Empty-FK sentinel.** Both `target_individual_ceo` (FK to c0_09) and
`target_group` (FK to c0_08) use the same global "empty" entity_id
**10807 = `0x2a37`**. That id never appears as a real entity in any
CREATE section, so the resolver can treat it as "TSV column blank"
unambiguously. (Same byte-pattern coincidentally matches c0_36's
empty *slot-id* sentinel; the two sentinels are unrelated semantically
— c0_36's `0x2a37` is a string-pool slot, c0_41's is an entity_id.)

**`trigger_behaviour` byte → enum string mapping** (discovered via
cross-table TSV correspondence; not strictly alphabetical):

| Byte | TSV enum string                                          |
|------|----------------------------------------------------------|
| 0    | `all_ceos_and_spawners`                                  |
| 2    | `ceos_and_spawners_with_ceos_that_exist`                 |
| 3    | `spawners_with_ceos_that_dont_exist`                     |
| 5    | `spawners_with_ceos_that_dont_exist_avoiding_anti_ceo`   |
| 6    | `spawners_that_can_get_points_and_spawn`                 |

Bytes 1 and 4 (`ceos_and_spawners_with_ceos_that_are_equipped` and
`spawners_and_spawn_regardless_of_anti_ceos`) are valid enum slots but
unused in the reference data. The 7-element enum likely matches the
assembly-kit schema's declared order, which would also explain why
alphabetical bytes 3/4/5/6 (`spawners_*`) come out shuffled.

**Trailing sub-blocks.** Each row ends with two
`80 30 04 c0 31 00 00` (7-byte) inline sub-blocks. The wrapper is
`80 <marker> <varint block_size> <body>`; the body is an empty c0_31
section header (block_size=0 row_count=0). c0_31 =
`ceo_trigger_target_requirements_tables` which has 0 rows in the
reference, so every observed sub-block is empty. Two slots per row
suggests there are two distinct relationships (one to
ceo_trigger_target_requirements, one to a second junction sub-table)
that will both decode the same way once non-empty data is encountered.

**Verified:** all 214 rows decode and cross-verify against
ceo_trigger_targets_tables/data__.tsv (test
`ceo_trigger_target_populate_decodes_all_rows_against_tsv`).

## Trailer region: `86 NN` super-sections

**Description:** The bytes between the last POPULATE section (`c0_48`
RARITY POPULATE, ending at `0x002d535d`) and the section-marker pool
form the **trailer region**. It holds exactly two **super-sections**
marked with `86 NN` rather than `c0 NN`. Each super-section wraps a
nested `c0 4b` section that in turn contains many `c0 4c` sub-sections.

The trailer tiles perfectly: `super1_size + super2_size = 13,834 bytes`
and the boundary lands exactly at the pool prologue.

**Super-section header (4 bytes):**

```
86 <u8 type_byte> <varint block_size>
```

Same big-endian 7-bit varint as the C0 section headers. The two
observed super-sections both carry type byte `0x4a` — likely a
section-kind tag rather than an index, since both wrappers serve the
same structural role.

**Verified across the two trailer super-sections:**

| Offset       | header bytes      | type | block_size | content end   |
|--------------|-------------------|------|------------|---------------|
| `0x002d535d` | `86 4a 91 29`     | 0x4a |      2,217 | `0x002d5c0a`  |
| `0x002d5c0a` | `86 4a da 59`     | 0x4a |     11,609 | `0x002d8967`  |

Both super-sections' content opens with `c0 4b <varint block_size>
<varint row_count>` — a regular C0 section header, but living inside a
`86` wrapper.

The content end of super-section 2 lands at exactly `0x002d8967`,
which is the **true pool start byte** (the `4d` pool-meta byte).

## Pool prologue (corrected)

The pool start was previously documented as `0x002d8968`. That value is
the **byte index of the `00` in `4d 00`**, not the byte index of `4d`
itself. Correcting from raw bytes:

```
0x002d8963..0x002d8966   2d 03 00 00          unidentified
0x002d8967..0x002d8968   4d 00                pool-meta count (= 77 LE u16)
0x002d8969..0x002d896a   08 00                u16 LE length prefix (= 8, for `CEO_DATA`)
0x002d896b..0x002d8972   CEO_DATA             first pooled string content
```

`POOL_START` in the parser is therefore `0x002d8967` — the first byte
of the pool-meta count. Earlier sections of this doc that quoted
`0x002d8968` were off by one and should be read with this offset in
mind.

The trailer's super-section 2 ends at `0x002d8967` exclusive, meeting
the pool prologue with no gap.

## String pool: full format decoded

Following the 4-byte unidentified prefix at `0x002d8963..0x002d8966`,
the pool consists of three regions:

```
<u16 LE meta_count = 77>                            ; pool-meta count
repeated meta_count times:
  <u16 LE len> <len bytes>                          ; marker pool entry (no slot_id)
<4 bytes 00 00 00 00>                               ; separator
repeated until end-of-file:
  <u32 LE slot_id> <u16 LE len> <len bytes>         ; string region entry
<4 bytes file footer>                               ; not yet decoded
```

**Marker pool** (77 entries). Names section / sub-block markers
indexed by *position* (not slot_id). Used by the format itself:
`CEO_DATA`, `CEO_DATA_TIMESTAMP`, all the `*_TABLE_CREATE` /
`*_TABLE_POPULATE` / `*_DATA_SECTION` / `*_BLOCK` names. Pure ASCII.

**String region** (20,184 entries). Per-entry header is 6 bytes
(`<u32 slot_id> <u16 len>`), then the string content.

**Strings are Latin-1, not UTF-8.** This was the structural surprise
that broke a strict-UTF-8 walker — e.g. slot `0x2389` contains
`ceo_nodes_title_3k_main_ceo_career_historical_lü_you_ironic` where
`ü` is the single byte `0xFC` in the .ccd but two bytes `0xC3 0xBC`
in the reference TSV (UTF-8). The decoder transcodes by reading each
byte as a Unicode codepoint (`b as char`), which is the canonical
Latin-1 → UTF-8 mapping.

**Slot_id ≠ entity_id.** Pool slots span 0..=20184 (one more than
entry count, so non-contiguous). Entity_ids span ~1..~10800. The two
spaces overlap numerically but mean different things: `entity_id N`
and `slot_id N` are not related — e.g. slot 7096 holds a loc-key
(`ceo_nodes_description_3k_main_ceo_career_historical_cao_zhen`)
while entity 7096 is a row in three different CREATE tables.

**Slot allocation order is opaque.** For any given CREATE table, the
slots holding its row keys are scattered across the *whole* pool
range (e.g., `ceo_categories_tables`'s 30 keys span slots
229..19752). Slots are neither monotonic with entity_id nor with TSV
row val.

### The entity_id → key index does not exist in the .ccd

Investigated and ruled out:

- **CREATE section bodies** are pure `(entity_id, val)` records — no
  embedded slot references. (`07 0f <u32 entity> 16 <u8 val>` and
  variants; all bytes accounted for.)
- **Header bytes 0..0x20** parse as `<magic 2 bytes> <zeros 6>
  <timestamp 8 bytes> <varint 4 bytes> <varint = 2,983,758 (5 bytes)>
  <varint = 1> <05> <0f> <zeros 3> <separator 0>`. The 2,983,758
  varint is **inside the trailer's last MANAGER_LOOKUP_SECTION's
  content** (just an offset / count pointing into already-decoded
  bytes; not an index location).
- **The 4-byte unidentified prefix at 0x002d8963** (just before
  POOL_START) is the *last* 4 content bytes of trailer super-section
  2 — part of the MANAGER_LOOKUP_SECTION, not a separate structure.
- **The 4-byte file footer** at end-of-file = `a7 33 00 00` =
  u32 LE `13223`. This is **the slot_id of a row referenced from
  row data but absent from the pool** (the only "missing" slot in
  the 0..=20184 range). The footer records this dangling-but-known
  reference. Not an index.
- **Hash-function search** (DJB2/sdbm/FNV-1a/TW-pack/byte-sum/length/
  alphabetic/reverse-alphabetic, on bare keys and `<prefix>_<key>`
  loc-key forms): no candidate's rank ordering matches CREATE-section
  `val` allocation. The `val` permutation is opaque.
- **Exhaustive contiguous-slot-list scan** of the entire 4.06 MB
  file for the 3-prefix u32/u16/`<u16>00 00`/BE-varint encodings of
  c0_02's entity-sorted and val-sorted slot lists: 0 hits.

The slot allocation appears to be an opaque artifact of the asskit's
compile-time ordering, not a derivable rule, and **not stored in the
.ccd at all**. The asskit's data model treats `data__.tsv` files as
companion source data: the .ccd is a binary structure index keyed by
entity_id, and the keys live in the TSV files that ship alongside.
The game runtime presumably loads both.

### Pool slot density and the dangling-reference footer

The 20,184 string region entries cover slot_ids `0..=20184` with
**exactly one missing slot: 13223**. Slot 13223 is *referenced* once
by an in-row slot ref (inside a c0_36 row at file offset 0x132cef)
but isn't present in the pool. The 4-byte file footer records this:
`a7 33 00 00` = LE u32 `13223`.

Practical implication for encoding: if/when the string pool itself
gets an encoder, it must reproduce both the dense slot range and the
exact missing slot — record-keeping the footer as the "known
dangling reference" prevents accidental hole-filling.

### Resolving entity_id → key in practice

Without the index, the working strategies are:

- **Reference-TSV bootstrap** — what
  [`emit_b_table_tsv`](../src/lib.rs) currently uses. Read column 0
  of `data__.tsv` at row `val` to get the key. Not "cheating": this
  matches how the asskit's runtime appears to work.
- **Search the pool for known keys** — given a known key string,
  `parsed.string_pool.get(...)` reverse lookup. Useful for
  verifying the bootstrap.

**Decoder API:**

- `pub fn decode_string_pool(bytes: &[u8]) -> Result<StringPool>` —
  called automatically by `parse_bytes`; the result is exposed on
  `Ccd::string_pool`.
- `StringPool::get(slot_id) -> Option<&str>` — slot lookup.
- `StringPool::strings: Vec<PoolString>` — full enumerable list.
- `StringPool::markers: Vec<String>` — 77 marker-pool names.

## Trailer super-sections: MANAGER_LOOKUP_SECTION decoding

Each `86 4a` super-section wraps a single `c0 4b` MANAGER_LOOKUP_SECTION
holding the **campaign_lookups** junction data that's missing from
c0_15 and c0_20. The per-super-section assignment is:

- **Super-section 1** (2,217 bytes) →
  `ceo_template_manager_campaign_lookups_tables` (57 rows in 15 outer
  groups; manager FKs resolve into c0_03).
- **Super-section 2** (11,609 bytes) →
  `ceo_equipment_manager_campaign_lookups_tables` (319 rows in 10
  outer groups; manager FKs resolve into c0_05).

This closes one of the three open "data not in any of the 17 POPULATE
sections" threads from earlier — campaign_lookups data lives here,
not in any `c0_NN` section.

**MANAGER_LOOKUP_SECTION (`c0 4b`) layout:**

```
c0 4b <varint blk_size> <varint outer_row_count>
  <outer_row_count outer rows>:
    <varint opener>                      length = opener_value + opener_byte_count
    0f <u32 outer_group_slot>            string-slot grouping key
    c0 4c <varint blk_size> <varint inner_row_count>   LOOKUPS_ITEMS_BLOCK
      <inner_row_count fixed-36-byte items>:
        23                               opener (length 36)
        6 × `0f <u32 slot>`              6 per-row slot fields
        0f <u32 manager_FK>              manager entity_id
```

**Inner records are fixed 36 bytes.** Six slot fields plus a manager
FK = 7 fields total. Combined with the outer group slot, each outer
row + inner record pair carries 8 fields, matching the 8 non-`auto_id`
columns of `ceo_*_manager_campaign_lookups_tables` (campaign, faction,
subculture, culture, manager, agent, agent_subtype,
character_generation_template). Without a string-slot resolver we
can't yet pin which TSV column maps to which slot, but the row count
and FK coverage both check out exactly against the TSV.

**The empty sentinel (`0x2a37`) dominates the inner slot fields** —
consistent with most TSV columns being blank for most rows in this
junction (e.g. only ~25% of template_lookups rows have a non-blank
`faction`). The test asserts that >50% of the ~2200 inner slot fields
across both super-sections are `0x2a37`; the actual figure is higher.

**Outer-row counts vary because the grouping isn't a single TSV
column.** Super-section 1's 15 outer rows don't correspond to any
single TSV-column cardinality (14 distinct managers, 5 distinct
campaigns, etc.). The outer slot is most likely a *synthesized
grouping key* — perhaps a tuple-hash of (campaign × faction × subculture
× culture) — compiled into a single slot at asskit-build time. Inner
row counts within each outer row (template: 1×10, 8×2, 9×1, 11×2;
equipment: 1×0, 8×2, 9×1, 11×1, 12×1, 24×1, 27×1, 40×1, 90×2) line up
neatly with such a "compile-time hash bucket" interpretation.

**Marker pool indices used (corrected from the prior speculative
mapping):**
- 0x4a = `MANAGER_LOOKUP_SECTION` (the `86 4a` super-section type)
- 0x4b = `LOOKUPS_MAP_BLOCK` (the `c0 4b` outer container)
- 0x4c = `LOOKUPS_ITEMS_BLOCK` (the `c0 4c` inner records)

**Verified:** both super-sections decode end-to-end. Per super-section:
total inner row count matches the corresponding TSV (57 / 319);
every inner record's manager FK resolves into the expected CREATE
section (c0_03 / c0_05); distinct manager FK set equals the distinct
managers referenced in the TSV. Test:
`trailer_manager_lookup_sections_decode_against_tsvs`.

## POPULATE decoder progress

The parser in `src/lib.rs` decodes the following POPULATE sections
end-to-end, with column data cross-verified against the corresponding
`data__.tsv` (test names in parens):

| `c0_NN` | Table                                      | Rows | b/row    | Verified test                                                |
|---------|--------------------------------------------|------|----------|---------------------------------------------------------------|
| `c0_13` | `ceo_categories_tables`                    |   30 | 22       | `ceo_category_populate_decodes_all_rows_against_tsv` + slot-assignment |
| `c0_22` | `ceo_equipment_category_managers_tables`   |   30 | 29 / 31  | `ceo_equipment_category_manager_populate_decodes_all_rows_against_tsv` |
| `c0_24` | `ceo_equipped_set_bonuses_tables`          |  132 | 32..~100 | `ceo_equipped_set_bonus_populate_decodes_all_rows_against_tsv` |
| `c0_27` | `ceo_groups_tables` (B + both junctions)   |  973 | 26..~700 | `ceo_group_populate_decodes_all_rows_against_tsv` |
| `c0_2e` | `ceo_spawners_tables`                      |  868 | 43 / 44 / 46 | `ceo_spawner_populate_decodes_all_rows_against_tsv` |
| `c0_38` | `ceo_scripted_permissions_tables` *(parent + junction; LOCATION_PERMISSIONS_BLOCK skipped)* | 758 | 456..~1064 | `ceo_scripted_permissions_populate_decodes_all_rows_against_tsv` |
| `c0_32` | `ceo_thresholds_tables`                    | 3176 | varies   | `ceo_threshold_populate_decodes_all_rows_against_tsv` |
| `c0_36` | `ceo_nodes_tables`                         | 3568 | 35 / 36  | `ceo_node_populate_decodes_all_rows_against_tsv` |
| `c0_41` | `ceo_trigger_targets_tables`               |  214 | 39 / 40 / 41 | `ceo_trigger_target_populate_decodes_all_rows_against_tsv` |
| `c0_43` | `ceo_triggers_tables`                      |  208 | 21 / 25 / 29 | `ceo_trigger_populate_decodes_all_rows_against_tsv` |
| `c0_15` | `ceo_template_managers_tables` (+ limit sub-blocks + 4 lists) | 14 | 2776 .. 12765 | `ceo_template_manager_populate_decodes_all_rows_against_tsv` |
| `c0_1c` | `ceo_permissions_tables` (B; inner block opaque) | 759 | 157 .. 1169 | `ceo_permissions_populate_decodes_all_rows_against_tsv` |
| `c0_20` | `ceo_equipment_managers_tables` (+ 2 lists) | 29 | 14 .. 10897 | `ceo_equipment_manager_populate_decodes_all_rows_against_tsv` |
| `c0_2a` | `ceos_tables` (parent + 3 junctions)       | 3176 | 65 / 66 / 69+ | `ceo_populate_decodes_all_rows_against_tsv` |
| `c0_3a` | `ceo_initial_datas_tables` (+ 5 per-stage junctions) | 1803 | varies | `ceo_initial_data_populate_decodes_all_rows_against_tsv` |
| `c0_45` | `ceo_effect_lists_tables` (B + junction)   | 3472 | 13..~370 | `ceo_effect_list_populate_decodes_all_rows_against_tsv` |
| `c0_48` | `ceo_rarities_tables`                      |    4 | 15 / 16  | `ceo_rarity_populate_decodes_all_rows_against_tsv` |

**All 17 outer POPULATE sections are now decoded** end-to-end against
their reference TSVs. Remaining work to reach the byte-perfect
roundtrip north star: build an encoder (TSV → .ccd bytes) and start
decoding the trailer `86 4a` super-sections (which hold the
campaign_lookups data missing from c0_15 / c0_20 — those are
referenced from the marker pool as `MANAGER_LOOKUP_SECTION`,
`LOOKUPS_MAP_BLOCK`, `LOOKUPS_ITEMS_BLOCK`).

**Patterns established by the decoded sections** that will
generalize to the rest:

1. **Variable-length records**: opener byte = record length − 1. Single
   table can mix 2-3 record sizes when an optional column is omitted
   (c0_22 NULL min/max → opener 0x1c; c0_36 col 3 default → 0x22; c0_43
   single-ref → 0x14; c0_45 NULL value → opener 0x10).
2. **Row prefix**: 2 constant bytes after `<u32 entity_id>` — unique
   per table (`84 14` for c0_13, `84 23` for c0_22, `86 37` for c0_36,
   `82 49` for c0_48, `82 44` for c0_43, **`8e 2b` for c0_2a** — new
   wrapper high-nibble `0x8e`). B-table rows skip this prefix and go
   straight to the row-body wrapper (`80 NN <varint body_len>`).
3. **Field-group tag pairs**: opener-byte pairs spaced by 0x0f differ
   between "default value" and "explicit value" forms (analogous to
   CREATE's `06/15`, `07/16`, `08/17`). New addition from c0_45: the
   `0a <f32>` (explicit) ↔ `1d` (NULL = 0.0) pair for f32 columns.
4. **String/FK references**: `<u16 LE slot_id> 00 00` (4 bytes). The
   slot_id is a global ID in the .ccd's slot/string space. Section-wide
   sentinels (e.g., `0x2a37` for c0_36 empty and c0_45 mode-empty) are
   just specific slots. FK entity_ids fit in u16 for every section
   decoded so far.
5. **Enum columns**: encoded by single-byte tag values (e.g.,
   `12 = TRUE / 13 = FALSE` for c0_22 bools; `14 / 15` for c0_43
   target_location). Tag values are per-column conventions.
6. **u32 lists**: c0_43 introduced a `<group_size_tag> <enum_byte> 4f
   <count*4> <N × u32>` form embedding junction-table refs in the
   trigger row. This is the most likely shape for the C-sub junction
   data that has been confounding the larger POPULATE sections.
7. **Sub-section markers**: nested sub-sections inside a row body use
   the standard `c0 NN <varint blk_size> <varint row_count>` header
   shape (c0_27's CEOS_BLOCK = `c0 29`; c0_38's
   LOCATION_PERMISSIONS_BLOCK = `c0 1e`). **Variant `c2 NN`** appears
   in c0_45's EFFECT_INFOS_BLOCK (`c2 47`) — same structural shape,
   different leading byte, meaning unresolved. Treat `c2 NN` as a
   c0-variant for parsing purposes.
8. **Asskit dedup is per-table, not universal.** Three rules observed:
   c0_27 collapses `(group, ceo)` pairs (binary picks one weight);
   c0_38 collapses `(scripted, permission)` pairs (the `lu_xun`
   auto_id-only duplicate is dropped); c0_45 applies **no collapse**
   at all (auto_id-only duplicates are materialised in the binary).
   Each junction encoder needs its own dedup discipline.

The non-trivial work for the remaining 5 outer sections is mapping
each table's schema to the binary field order and handling the
embedded C-sub junction sub-blocks (where the c0_43 multi-u32 and
c0_45 `c2 47` patterns are the clearest precedents).

## Template for new entries
</invoke>

When you confirm something, add it like this:

### \<thing\>

**Description:** what it is.

**Encoding:** byte-level layout.

**Verified against:**
- table X, row Y, offset 0x____
- table Z, row W, offset 0x____

**Notes:** any edge cases.
