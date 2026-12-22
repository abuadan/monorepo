# M20-18 The frozen Postgres corpus

Type: task
Status: open
Blocked by: chronicle-m20-base/08 (08 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/08-postgres-corpus-baseline.md`)

## Goal

M20's exit is measured on real-world Postgres that was chosen before the work it measures (D86; M20 spec, the floor). Split from 08 on 14 December 2026, so 12 waits only on 08's accepted-lists.

## Slice

`corpus_report --dialect postgres` prints the frozen corpus's parse rate, overall and per source, and this ticket's Answer records the rate on the day it was frozen.

## Touches

- at least 500 statements from at least three public, licence-compatible sources: compiled dbt projects' `target/run/` (any public project; M22-01 may reuse it), `pg_dump --schema-only` of public sample databases, and migration folders of open-source applications. Chosen by source, not by what parses
- one statement per entry, split by a method that does not use Chronicle (for example `psql`'s own splitting, or the source's own files), recorded beside the corpus; entries keep only `id` and `sql`
- each source and its licence recorded beside the corpus
- the statements go into `postgres.jsonl`, D86's one file per dialect, and the floor is measured over that file's statements from these sources (today's hand-written cases are reported apart and do not count)
- frozen until M20 closes: no case is added to or removed from `postgres.jsonl` until then (D86), so no list of frozen ids is needed. Cases found later wait for M20 to close
- `corpus_report` prints the rate overall and per source, and the upstream Postgres rate beside it

## Done when

- the corpus meets the size, source and splitting rules above, before 19 starts
- its starting parse rate, overall and per source, is recorded in this ticket's Answer as M20's starting point
- `cargo test -p chronicle-benchmark` passes

## Out of scope

- making more cases parse (19, 20, 21)

## Docs

- `chronicle-benchmark/README.md` (the corpus's sources and the freeze)
