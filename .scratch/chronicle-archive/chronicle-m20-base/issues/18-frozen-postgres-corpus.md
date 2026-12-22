# M20-18 The frozen Postgres corpus

Type: task
Status: resolved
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

## Answer

`chronicle-benchmark/corpus/postgres.jsonl` now holds the frozen corpus: 1,945 statements from the five sources that Comments name, beside the two hand-written cases (`expression_concat_chain`, `postgres_operator`). Hatchet gave 705, Ory Kratos 518, Supabase Storage 335, pgwatch 76 and GitLab 311, the counts the ruling expected. A case's `id` starts with its source, and entries keep only `id` and `sql` (D86). The benchmark README ("The frozen Postgres corpus") records each source's commit and licence, what was left out, the splitting method and the freeze; the licence texts are in `corpus/licenses/`.

**Splitting.** libpg_query 17-6.2.5, `pg_query_split_with_scanner`, built and run outside the repository. The only text it discarded was comments, whitespace and `;`. Every downloaded file's git blob hash matched the pinned commit. libpg_query's parser reads all 1,945 statements as Postgres 17, a check that selected and changed nothing. No case holds an unrendered template placeholder, and a pattern search found no credential or email address.

**Report.** `corpus_report` takes `--dialect ansi`, `postgres` or `snowflake` (`ReportScope`); with no argument it prints everything. For Postgres it prints the frozen corpus's rate overall and per source (`postgres_coverage`), the hand-written cases apart, and the upstream Postgres rate. Rejected frozen cases are listed without their SQL, which is over a megabyte.

**Benchmark.** By ruling, the Criterion bench keeps measuring only the hand-written Postgres cases, so baselines stay comparable.

**M20's starting point**, measured on 22 December 2026 at commit 52b8ccd, a statement being accepted when it parses without a diagnostic. The floor is 95%, 1,848 statements.

| Source | Accepted | Statements | Rate |
|---|---|---|---|
| Hatchet | 410 | 705 | 58.2% |
| Ory Kratos | 283 | 518 | 54.6% |
| Supabase Storage | 24 | 335 | 7.2% |
| pgwatch | 38 | 76 | 50.0% |
| GitLab | 25 | 311 | 8.0% |
| **Overall** | **780** | **1,945** | **40.1%** |

Apart from it: 1 of the 2 hand-written cases, and 20 of 207 upstream Postgres cases (9.7%). Every frozen case lowers without a panic, and no accepted one has a part of unknown shape (`every_corpus_case_lowers`).

**Guards.** `frozen_postgres_corpus_holds_what_each_source_gave` checks the count per source and a digest of every frozen case's ID and SQL, so no case can be edited or replaced unnoticed. `postgres_accepted.txt` was refreshed once, approved after the failing run was shown: 780 IDs added, none removed; `upstream/accepted.txt` is unchanged.

**Deviation from Touches.** `githooks/pre-commit` rejects files over 1024 KB, and `postgres.jsonl` is 1,182 KB. By ruling, that one path is exempt from the size check.

`cargo test -p chronicle-benchmark`: 20 passed (12 before, 8 new); the Criterion target passes in test mode.
