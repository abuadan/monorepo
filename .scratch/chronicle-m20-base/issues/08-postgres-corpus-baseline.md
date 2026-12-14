# M20-08 Postgres corpus as the baseline, one file per dialect

Type: task
Status: open
Blocked by: chronicle-m20-base/01

## Goal

The corpus is a baseline with one file per dialect (D86), and Postgres is the first corpus target (D43). Today `postgres.jsonl` is parsed by nothing although a Postgres dialect exists, and Snowflake has two files.

## Slice

`corpus_report` reports Postgres cases parsed with the Postgres dialect, and the test suite fails if a Postgres case that parses today stops parsing.

## Touches

- `chronicle-benchmark`: `postgres.jsonl` moves from the pending files to a parsed set with `chronicle_dialects::postgres::dialect()`; one Snowflake file (merge `snowflake_poc.jsonl` into `snowflake.jsonl`, parsed with the Snowflake dialect)
- a generated accepted-list for the Postgres corpus, like `upstream/accepted.txt`: a case that stops parsing fails, and a case that starts parsing fails until the list is refreshed
- the upstream Postgres corpus parsed with the Postgres dialect instead of ANSI
- the Postgres corpus grown from public Postgres SQL (dbt projects' `target/run/`, `pg_dump` output) where 07 needs coverage; entries keep only `id` and `sql`

## Done when

Tests first (conventions.md).

- the Postgres corpus and upstream Postgres corpus run with the Postgres dialect and are guarded by accepted-lists
- `snowflake_poc.jsonl` is gone and nothing refers to it
- `cargo test -p chronicle-benchmark` and the Criterion target pass

## Out of scope

- making more cases parse (03, 07)
- reference engines as oracles (later)

## Docs

- `chronicle-benchmark/README.md` (remove the "Not yet as decided" note)
