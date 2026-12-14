# M6-06 Rename the `standard` dialect to `ansi`

Type: task
Status: open
Blocked by: chronicle-m06-dialects/01

## Goal

"Standard" is unclear: it can mean the SQL standard, a default, or "normal". The baseline dialect is ANSI SQL (ISO/IEC 9075), so its name in code says so. The docs already say "ANSI SQL" (user decision, 14 December 2026); this ticket renames the code to match.

## Slice

`chronicle --check file.sql --dialect ansi` behaves as `--dialect standard` does today, and the default dialect is `ansi`.

## Touches

- `chronicle-dialects/src/standard.rs` → `ansi.rs`; the registry name `standard` → `ansi`, still listed first
- `Dialect::standard()` → `Dialect::ansi()`, `standard_levels()` → `ansi_levels()`, `StandardLevel` → `AnsiLevel`, and any other `standard` identifier that means the SQL standard (about 346 uses in 41 Rust files on 14 December 2026); Rust's "standard library" and similar uses are not renamed
- CLI tests and help text, the benchmark corpus `corpus/standard.jsonl` and its loader, fixtures named `standard.sql`
- docs that still name the code (`standard.rs`, `Dialect::standard()`, `--dialect standard`): README.md, roadmap.md, design.md, GLOSSARY.md, crate READMEs

## Done when

Tests first (conventions.md).

- test: `--dialect ansi` is accepted and is the default; `--dialect standard` is an unknown dialect listing `ansi` (no alias, R14)
- `grep -rnw standard rust/crates --include='*.rs'` finds only uses that do not mean the SQL standard
- `cargo test`, `cargo clippy` and `bazel test //rust/crates/...` pass (conventions.md, verify)

## Out of scope

- changing what the ANSI dialect accepts (for example gating `x::type`: roadmap.md known gaps, M6-04)

## Docs

- README.md, roadmap.md, design.md, GLOSSARY.md
- decisions.md: a dated entry for the rename
