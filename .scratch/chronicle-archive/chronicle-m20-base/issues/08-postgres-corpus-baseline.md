# M20-08 Postgres corpus as the baseline, one file per dialect

Type: task
Status: resolved
Blocked by: chronicle-m20-base/01 (01 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/01-rename-standard-to-ansi.md`)

## Goal

The corpus is a baseline with one file per dialect (D86), and Postgres is the first corpus target (D43). Today `postgres.jsonl` is parsed by nothing although a Postgres dialect exists, and Snowflake has two files.

## Slice

`corpus_report` reports Postgres cases parsed with the Postgres dialect, and the test suite fails if a Postgres case that parses today stops parsing.

## Touches

- `chronicle-benchmark`: `postgres.jsonl` moves from the pending files to a parsed set with `chronicle_dialects::postgres::dialect()`; one Snowflake file (merge `snowflake_poc.jsonl` into `snowflake.jsonl`, parsed with the Snowflake dialect)
- a generated accepted-list for the Postgres corpus, like `upstream/accepted.txt`: a case that stops parsing fails, and a case that starts parsing fails until the list is refreshed

## Done when

Tests first (conventions.md).

- the Postgres corpus runs with the Postgres dialect and is guarded by an accepted-list
- `snowflake_poc.jsonl` is gone and nothing refers to it
- `cargo test -p chronicle-benchmark` and the Criterion target pass

## Out of scope

- making more cases parse (03, 19, 20, 21); the frozen corpus (18); the upstream Postgres corpus's dialect (14)
- reference engines as oracles (later)

## Docs

- `chronicle-benchmark/README.md` (remove the "Not yet as decided" note)

## Answer

`chronicle-benchmark` now runs the Postgres corpus (`corpus/postgres.jsonl`) with `chronicle_dialects::postgres::dialect()` (D43) and guards it with a generated accepted-list, `corpus/postgres_accepted.txt`, like `corpus/upstream/accepted.txt` (D86). The test `postgres_corpus_never_loses_an_accepted_case` fails when an accepted case stops parsing and when a new case starts parsing until the list is refreshed. Refresh with `CHRONICLE_UPDATE_POSTGRES_BASELINE=1 cargo test -p chronicle-benchmark postgres`. Snowflake is one file: `snowflake_poc.jsonl` is merged into `snowflake.jsonl` and deleted, and `snowflake_cases()` reads it. `pending_dialect_cases()` holds only BigQuery, Databricks and Hive. `corpus_report` and the Criterion `corpus` bench report and measure Postgres and Snowflake by their own dialects. The bench group `snowflake_poc` is renamed `snowflake`. No snapshot changed. `BUILD.bazel` ships the list as `compile_data`, and the README no longer carries the "Not yet as decided" note. design.md, "What we take from sqlparser-rs, DataFusion and dbt Fusion", names the Postgres ratchet beside the upstream one.

Built test first in its own worktree: a compile error before the implementation; after stubs, 3 failed and 6 passed (`snowflake_smoke_case_parses`, `snowflake_has_one_file_holding_every_case`, the ratchet); three mutations of the ratchet, each shown to fail and reverted.

Brought in on top of M20-16 and M20-15 and the list regenerated against that parser: unchanged. 1 of 2 Postgres cases parses (`expression_concat_chain`); `postgres_operator` (`'abc' !~~ '^a'`) does not and belongs to 03/19/20/21. Snowflake: 2 of 3 (`select_quoted`, `snowflake_qualify`; `snowflake_projection_modifiers` does not parse).

The only remaining mention of `snowflake_poc.jsonl` in code is `snowflake_has_one_file_holding_every_case`, which checks that the file is gone: a guard on the merge, not a reference, and a comment there says so and that the check means something under Cargo only (Bazel's runfiles never hold the file). The test `the_snowflake_poc_name_is_gone` in `chronicle-dialects` is about the dialect name and is left alone.

After the review panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-16-15-08-panel/judge.md`, J13, and the doc review's F6 and F7): the comment above; `chronicle-benchmark/README.md` now names the Postgres and upstream ratchets in its "tests assert" sentence, and says the upstream cases use ANSI "until M20-14 maps each to its dialect" (the mapping itself, `upstream_dialect`, is 14's). No code behaviour changed, so no red run.

Tests: `cargo test -p chronicle-benchmark` 9 passed (6 before; 3 new: `postgres_corpus_never_loses_an_accepted_case`, `postgres_corpus_is_parsed_and_guarded`, `snowflake_has_one_file_holding_every_case`; `snowflake_poc_smoke_case_parses` is renamed `snowflake_smoke_case_parses` and reads the merged file); the Criterion target `cargo bench -p chronicle-benchmark --bench corpus -- --test` passes. Whole workspace, with 16 and 15: `cargo fmt --check` clean; `cargo test --locked` 621 passed, 0 failed, in 43 test binaries; `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 31 of 31 pass. No deviation from the ticket.

Counts after the review fixes, with 16, 15 and 08 together: `cargo test -p chronicle-benchmark` 9 passed; the Criterion target passes; `cargo fmt --check` clean; `cargo test --locked` 629 passed, 0 failed, in 43 test binaries; `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 31 of 31 pass.
