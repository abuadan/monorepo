# M6-02 Minimal postgres.rs

Type: task
Status: resolved
Blocked by: chronicle-m06-dialects/01

## Goal

Postgres is the first target for models and migrations. Add only what the M7 to M13 slices need so they are not blocked on the full hook rewrite.

## Slice

`chronicle-cli --check models/ --dialect postgres` parses the orders/revenue fixtures and common Postgres DDL.

## Touches

- `chronicle-dialects/src/postgres.rs`
- `chronicle-lexer` (a dollar-quoting option; see Notes)
- conformance fixtures

## Notes

- **Dollar quoting is not a dialect choice yet** (found 12 December 2026). The scanner reads `$tag$...$tag$` as a string in every dialect (`chronicle-lexer/src/scanner.rs`, the `b'$'` arm calling `dollar_delimiter`); no `LexicalConfig` option gates it, so `$a$x$a$` is a string even in `standard`. Add an option, have the scanner check it before producing a `Quoting::Dollar` candidate, and declare it in `postgres.rs`. Snowflake has `$$...$$` strings too, so `snowflake.rs` declares it as well; `standard` and `sqlite` do not. Test first: the same source lexes as a string under `postgres` and not under `standard`.

## Done when

Tests first (conventions.md).

- conformance harness passes for `postgres` with fixtures for: lowercase name folding declared, `::` cast, `$n` parameters, `CREATE TABLE` with Postgres types, `DROP ... IF EXISTS`, `CREATE OR REPLACE VIEW`
- the dialect records `Fold::Lower` for unquoted names (used by M7 binding)

## Out of scope

- pg_dump specifics (M11-01)
- functions (M8-03)
- procedural bodies

## Docs

- roadmap.md M6

## Answer

Resolved 12 December 2026.

- **Dollar quoting is a dialect choice.** It is the new `LexicalConfig::dollar_quotes: DollarQuotes::{Unsupported, Strings}` (an enum, not a `bool`), `Unsupported` by default, set with `DialectBuilder::dollar_quotes`. The scanner's `$` arm and the classifier's `Quoted::of` both check it. The classifier needs the check too: with the scanner arm off, `$` is a word character, so `$a$x$a$` still reached classification as one candidate and would have been read as a string. `postgres` and `snowflake` declare `Strings`; `standard` and `sqlite` do not.
- **`Fold`** (`Upper`, `Lower`, `None`) is new on `Dialect`, declared with `DialectBuilder::fold`, inherited through `extends`, and `Upper` in the standard baseline. Postgres declares `Lower`. `DollarQuotes` and `Fold` are re-exported by the parser and the facade.
- **`chronicle-dialects/src/postgres.rs`** declares `Fold::Lower`, `$n` parameters, dollar quotes and nested block comments, and nothing else. A probe showed that the standard grammar already reads `::` casts (including `numeric(10, 2)`, `text[]` and `timestamp with time zone`), Postgres type names (`bigserial`, `timestamptz`, `jsonb`, `uuid`, ...), `DROP ... IF EXISTS` and `CREATE OR REPLACE VIEW`. Only `$n` parameters failed. `postgres` is registered (the registry order is `standard, postgres, snowflake, sqlite`).
- **Fixtures:** `chronicle-dialects/tests/postgres.sql` covers each item in "done when" (fold is a unit test, because it has no SQL spelling). The models M7 will reuse are in `chronicle-cli/tests/fixtures/postgres/models/` (`orders.sql`: `DROP TABLE IF EXISTS` and `CREATE TABLE`; `revenue.sql`: `CREATE OR REPLACE VIEW` with `::` casts).

Tests first, each watched failing before the change:

- the lexer test `dollar_quoted_strings_exist_only_where_the_dialect_declares_them` (the same source is a string with `Strings` and not with the default),
- builder tests for declaring and inheriting `dollar_quotes` and `fold`,
- `postgres.rs` tests (`$a$x$a$` is a string under `postgres` and not under `standard`; `$1` is a parameter; fold is lower),
- Snowflake's dollar quoting, the registry names, the conformance fixture,
- the CLI test `check_with_the_postgres_dialect_accepts_the_models` (`--check models/ --dialect postgres`, exit 0).

Existing lexer tests that relied on dollar quoting being always on now opt in. The all-forms `lex()` helper and the scanner test turn it on.

Found, not fixed (recorded in roadmap.md known gaps): every dialect accepts `x::type`, and `$` is a word character everywhere, so `$a$x$a$` is a valid name in `standard`. Both belong to M6-04's reshaping of operators and lexical options.

What ran:

- `cargo test --locked`: 297 passed, 0 failed, in 30 binaries. The upstream corpus ratchet is unchanged.
- `cargo clippy --locked --all-targets -- -D warnings`: clean.
- `cargo doc --locked --no-deps`: no warnings.
- `bazel test //rust/crates/...`: 19 of 19 pass (`check_command_test` gained `compile_data` for the fixtures).
