# M6-01 chronicle-dialects registry crate

Type: task
Status: open
Blocked by: chronicle-m05-simplify/05

## Goal

`Dialect::from_str` knows only built-ins and the CLI cannot select `sqlite`. Create the one-file-per-dialect crate and the registry the CLI reads, using today's builder, before the hook rewrite.

## Slice

`chronicle-cli --check f.sql --dialect sqlite` works; an unknown name exits non-zero listing the built-ins and pointing at the example dialect file.

## Touches

- new crate `chronicle-dialects` (`standard.rs`, `snowflake.rs` from the POC, `sqlite.rs` from `chronicle-sqlite`)
- `chronicle-cli` dialect lookup
- delete `chronicle-sqlite` (R14)

## Done when

Tests first (conventions.md).

- CLI test: `--dialect sqlite` parses a `PRAGMA` fixture
- CLI test: unknown dialect gives the listed error, not a panic (R4)
- each dialect file exports `pub fn dialect() -> Dialect` using only the facade's public API

## Out of scope

- Postgres (02)
- typed hooks (03)

## Docs

- README.md crates table
- roadmap.md known gaps: remove the `from_str` gap
