# M20-14 State measured parse coverage, not "complete"

Type: task
Status: open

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
