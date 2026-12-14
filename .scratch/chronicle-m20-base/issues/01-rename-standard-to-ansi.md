# M20-01 Rename `standard` to `ansi`

Type: task
Status: open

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
