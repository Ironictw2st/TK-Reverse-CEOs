# Attribution for vendored ESF code

The source files in this directory (`mod.rs`, `types.rs`, `binary.rs`,
`error.rs`, `caab.rs`, `utils.rs`) are derived from
[RPFM (Rusted PackFile Manager)](https://github.com/Frodo45127/rpfm) —
specifically from `rpfm_lib::files::esf` and `rpfm_lib::binary` in
the `rpfm-develop` branch (commit current as of 2026-05-18).

RPFM is **MIT-licensed**. Copyright (c) 2017-2026 Ismael Gutiérrez González.
Full license text:
https://github.com/Frodo45127/rpfm/blob/master/LICENSE

## What was changed vs upstream

- Subset only: ESF format module + the parts of the binary read/write
  traits that ESF actually uses. Other RPFM modules (PackFile,
  animation tables, SQL integration, etc.) are not included.
- Compression handling is stubbed out (our `.ccd` has no
  `CAMPAIGN_ENV` sections).
- The `Decodeable` / `Encodeable` trait pattern is collapsed into
  direct methods on `ESF` (`decode` / `encode`).
- `crate::binary` / `crate::error` / `crate::files` imports are
  rewritten to `crate::esf::{binary, error}`.
- Read-only initially: `save_*` / `write_*` paths are not yet
  vendored. They'll arrive in milestone M3+ when the encoder side
  of the replumb starts.

The Three Kingdoms `ceo_data.ccd` is a CAAB-format ESF file. See
[`reference-rpfm-esf-format`](../../memory/reference-rpfm-esf-format.md)
for the format overview.
