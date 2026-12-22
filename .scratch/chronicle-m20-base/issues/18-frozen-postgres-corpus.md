# M20-18 The frozen Postgres corpus

Type: task
Status: open
Blocked by: chronicle-m20-base/08 (08 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/08-postgres-corpus-baseline.md`)

## Goal

M20's exit is measured on real-world Postgres that was chosen before the work it measures (D86; M20 spec, the floor). Split from 08 on 14 December 2026, so 12 waits only on 08's accepted-lists.

## Slice

`corpus_report --dialect postgres` prints the frozen corpus's parse rate, overall and per source, and this ticket's Answer records the rate on the day it was frozen.

## Touches

- at least 500 statements from at least three public, licence-compatible sources, the five that Comments name. Chosen by source, not by what parses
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

## Comments

- 22 December 2026, ruling on the sources, after a research pass (counts measured on the pinned files with libpg_query's scanner split, not with Chronicle):
  - taken whole: [Hatchet v0.126.1](https://github.com/hatchet-dev/hatchet/tree/v0.126.1/pkg/repository), `sqlcv1/*.sql.go` and `sqlcv2/*.sql.go` (MIT, 705); [Ory Kratos v26.2.0](https://github.com/ory/kratos/tree/v26.2.0/persistence/sql/migrations/sql), the up migrations that apply to Postgres (Apache-2.0, 518); [Supabase Storage v1.112.28](https://github.com/supabase/storage/tree/v1.112.28/migrations), `tenant` and `multitenant` (Apache-2.0, 335); [pgwatch v6.2.0](https://github.com/cybertec-postgresql/pgwatch/blob/v6.2.0/internal/metrics/metrics.yaml), the newest SQL per metric (BSD-3-Clause, 76);
  - sampled: [GitLab v19.5.1](https://github.com/gitlabhq/gitlabhq/blob/v19.5.1/db/structure.sql), every 50th statement of `db/structure.sql`, about 310 of 15,562 (MIT). It is the `pg_dump` source, in place of Pagila, whose licence is stated only in its README;
  - no dbt source is needed: none of the nine public dbt projects checked commits its compiled SQL. sqlc's compiled output is accepted;
  - no source is capped, so source sizes set the weights in the overall rate; the per-source rates show any skew;
  - each entry records its source, for example as an `id` prefix, so the benchmark README's "We do not record origins" changes with this ticket;
  - splitting: Hatchet has one query per Go constant (skip the 3 built by concatenation); the others use libpg_query's scanner split. `pglast` is GPL-3: don't vendor it. Licence notices sit beside the corpus.
