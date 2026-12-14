# M20-01 Rename `standard` to `ansi`

Type: task
Status: resolved

## Goal

The baseline dialect is ANSI SQL (ISO/IEC 9075), so its name in code says so (D43). "Standard" can mean the SQL standard, a default or "normal"; the docs already say ANSI.

## Slice

`chronicle --check file.sql --dialect ansi` behaves as `--dialect standard` does today, and the default dialect is `ansi`.

## Touches

- `chronicle-dialects/src/standard.rs` → `ansi.rs`; the registry name `standard` → `ansi`, still listed first
- `Dialect::standard()` → `Dialect::ansi()`, `standard_levels()` → `ansi_levels()`, `StandardLevel` → `AnsiLevel`, and every other `standard` identifier that means the SQL standard (about 346 uses in 41 Rust files on 14 December 2026); Rust's "standard library" and similar uses are not renamed
- CLI tests and help text; the benchmark corpus `corpus/standard.jsonl` → `ansi.jsonl` and its loader; fixtures named `standard.sql`
- the `//!` docs of `chronicle-dialects` (registry order)

## Done when

Tests first (conventions.md).

- `--dialect ansi` is accepted and is the default; `--dialect standard` is an unknown dialect whose error lists `ansi` (no alias, R14)
- `grep -rnw standard rust/crates --include='*.rs'` finds only uses that do not mean the SQL standard
- verification passes with Cargo and Bazel (conventions.md)

## Out of scope

- changing what the ANSI dialect accepts (03)

## Docs

- README.md (Today), roadmap.md (Where we are), design.md (crate map, dialect file list), GLOSSARY.md, `chronicle-parser/README.md`, `chronicle-benchmark/README.md`

## Answer

Resolved 14 December 2026.

- The baseline dialect is `ansi`, listed first in the registry and the CLI default: `Dialect::ansi()`, `chronicle_dialects::ansi`, `AnsiLevel` with `LevelKey::Ansi`, `ansi_levels`, `ansi_types`, `SetOperators::ansi()`, `syntax::ansi()`, `ansi_cases`. Renamed files: `chronicle-dialects/src/ansi.rs`, `tests/ansi.sql` and `chronicle-benchmark/corpus/ansi.jsonl`. The benchmark and corpus report label the dialect `ansi` / `ANSI`.
- No alias (R14): `--dialect standard` prints ``unknown dialect `standard`; expected one of: ansi, postgres, snowflake, sqlite`` and exits 1 (checked by hand). It has no test of its own: an unsupported name is not something to test for.
- Comments that said "standard SQL", "the SQL standard" or used "standard" to mean the ANSI one now say "ANSI SQL" or "ANSI" (GLOSSARY: avoid "standard SQL"); references to a future edition say "ISO SQL edition". `grep -rnw -i standard rust/crates --include='*.rs'` finds nothing.
- Tests first: the new CLI test (`--dialect ansi` accepted, `[default: ansi]` in `--help`) and the updated name, registry and CLI tests failed before the rename.
- Verified: `cargo test --locked` (449 tests in 40 binaries), `cargo clippy --locked --all-targets -- -D warnings`, `cargo doc --locked --no-deps` and `bazel test //rust/crates/...` (26 targets) all pass.
- Docs: README.md, roadmap.md, design.md, GLOSSARY.md, `chronicle-parser/README.md`, `chronicle-benchmark/README.md`.
