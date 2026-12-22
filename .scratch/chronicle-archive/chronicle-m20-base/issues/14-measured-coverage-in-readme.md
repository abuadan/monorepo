# M20-14 State measured parse coverage, not "complete"

Type: task
Status: resolved

## Goal

The documents claim only what is measured (conventions.md, "Claims match the code"). README.md's "Today" section says "The parser half is complete", but the upstream ratchet accepts 62 of 615 sqlparser-rs cases (20 of 207 Postgres, 29 of 278 Snowflake), and everyday Postgres (`ON CONFLICT`, `RETURNING`, `DISTINCT ON`, `ILIKE`) does not parse. Found by the review panel on 14 December 2026.

## Slice

README.md's "Today" section and roadmap.md's "Built and verified" state what parses, per dialect, as numbers from `corpus_report` with the date measured, and point at conventions.md's current state for re-running them.

## Touches

- `chronicle-benchmark`: `upstream_dialect` parses the Postgres file with `chronicle_dialects::postgres::dialect()` (today only Snowflake is mapped, in `upstream_dialect` in `src/lib.rs`); the accepted-list is regenerated. (08 owns the rest of the Postgres corpus; this is the one line the numbers need.)
- README.md "Today": "the parser half is complete" becomes what is built (lossless CST, recovery, typed hooks) plus the measured acceptance per dialect
- roadmap.md "Built and verified": the same numbers; roadmap.md "Where we are" (Verification): the counts; conventions.md: the command that produces them, if it changes

## Done when

- no document says the parser is complete; each coverage claim is a number with the date it was measured
- the upstream Postgres cases are parsed with the Postgres dialect, and the ratchet passes with the regenerated list
- `cargo test -p chronicle-benchmark` passes

## Out of scope

- raising coverage (03, 07, 08); a parse-rate floor for M20's exit

## Answer

Built (22 December 2026):

- `upstream_dialect` parses the upstream Postgres file with `chronicle_dialects::postgres::dialect()` (test `upstream_postgres_is_parsed_with_the_postgres_dialect`).
- `upstream_coverage` and its `Coverage` type in `chronicle-benchmark`, which `corpus_report` now prints (test `upstream_coverage_counts_what_each_file_holds_and_what_is_accepted`).
- README.md "Today" and roadmap.md "Built and verified" state the measured acceptance per dialect with its date; neither says the parser is complete. roadmap.md "Verification" has the new counts. `chronicle-benchmark/README.md` no longer says Postgres waits for this ticket.
- conventions.md "Verify" gives the coverage command, and README.md and roadmap.md point there.

Measured, unchanged from 14 December: Postgres 20 of 207, Snowflake 29 of 278, BigQuery 2 of 40, Databricks 5 of 45, Hive 6 of 45, 62 of 615 in all.

Snapshots: none changed. The regenerated `corpus/upstream/accepted.txt` is byte for byte the old one, because the Postgres dialect accepts the same upstream Postgres cases as `ansi`.

Counts after this ticket: `cargo test --locked` 631 passed, 0 failed, 0 ignored, 43 binaries; fmt, clippy and doc clean; `bazel test //rust/crates/...` 30 of 31 targets passed in the full run, `chronicle:invariants_test` timing out at 300 s on a loaded machine, and passing alone in 284.9 s.

Deviations:

- `corpus_report` did not report the upstream corpus, so it could not give the per-dialect numbers the Slice asks for. It now does.
- The ticket's Goal lists `RETURNING` as not parsing under Postgres. `RETURNING` with expressions parses today; `RETURNING *` does not (20 has it), so the documents name `ON CONFLICT`, `DISTINCT ON`, `ILIKE` and `RETURNING *`.
