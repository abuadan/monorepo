# M6-01 chronicle-dialects registry crate

Type: task
Status: resolved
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

## Answer

Resolved 12 December 2026.

New crate `chronicle-dialects`, depending only on the `chronicle` facade (which now also re-exports `IdentifierQuote`): `standard.rs`, `snowflake.rs` and `sqlite.rs`, each with `pub fn dialect() -> Dialect`, plus `Registry` (`builtin()`, `get(name)`, `names()`) and its own `UnknownDialect { name, known }`. Lookup ignores ASCII case. `chronicle-sqlite` is deleted (R14); its source, fixture and conformance test moved with `git mv`, and `sqlite.rs` is documented as the example to copy.

- **Snowflake:** the POC moved into `snowflake.rs` unchanged and is renamed `snowflake`, so `--dialect snowflake-poc` is gone. `Dialect::snowflake_poc()`, `Dialect::from_str`, `Dialect::known_names` and `chronicle_dialect::UnknownDialect` are deleted, with their re-exports in the parser and facade. The POC's tests moved to `snowflake.rs`. Parser unit tests use a test-only `qualify_and_stage()` dialect, because the parser cannot depend on `chronicle-dialects`.
- **CLI:** `--dialect` is a name looked up in `Registry::builtin()` before any command runs. An unknown name is `CliError::UnknownDialect` (exit 1, not clap's exit 2): `unknown dialect `oracle`; expected one of: standard, snowflake, sqlite`, then `help: to define your own dialect, start from the example in rust/crates/chronicle-dialects/src/sqlite.rs`. `CliError::help()` is new, and the binary prints it on its own line.
- **Fixtures:** new `standard.sql` and `snowflake.sql`. All three dialects pass the conformance harness.
- **Invariants:** the facade's invariants (`chronicle/tests/invariants.rs`, dev-dependency on `chronicle-dialects`) now run over every built-in dialect, not only standard and the POC, and lex with the dialect under test. Lexing with the default config made SQLite's correct `->` error span (`0..2` in `->=`) look misaligned. This was a test bug, not a dialect bug.
- **Benchmark:** uses `chronicle_dialects::snowflake::dialect()`.

Tests first. `check_with_the_sqlite_dialect_accepts_pragma` and `an_unknown_dialect_lists_the_built_ins_and_points_at_the_example` failed first: clap rejected `sqlite`, and an unknown name exited 2. The registry tests and the three conformance tests failed to compile before the crate existed.

What ran:

- `cargo test --locked` (from `rust/`): 287 passed, 0 failed, in 30 binaries (was 278 in 30).
- `cargo clippy --locked --all-targets -- -D warnings`: clean.
- `cargo doc --locked --no-deps`: no warnings. A doc link in `dialect.rs` that went through a removed import was fixed.
- `bazel test //rust/crates/...`: 19 of 19 targets pass (new: `chronicle_dialects_test`, `conformance_test`, `chronicle_dialects_doc_test`; the three `chronicle-sqlite` targets are gone).
