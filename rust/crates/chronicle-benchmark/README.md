# Chronicle corpus and benchmark harness

This package is a home for SQL examples and a quick way to see what Chronicle
currently parses. Each case has exactly two fields: `id` and `sql`.

## Corpus layout

- `corpus/ansi.jsonl`: examples parsed with `chronicle_dialects::ansi::dialect()`.
- `corpus/postgres.jsonl`: examples parsed with `chronicle_dialects::postgres::dialect()`: two
  hand-written cases and the frozen corpus of real-world statements
  ([below](#the-frozen-postgres-corpus)). It is guarded by `corpus/postgres_accepted.txt`, a
  generated list of the case IDs the dialect accepts (see the ratchet below).
- `corpus/licenses/<source>.txt`: the licence of each source of the frozen corpus and, in
  `sqlparser_rs.txt` with its notice, of the upstream corpus.
- `corpus/snowflake.jsonl`: examples parsed with `chronicle_dialects::snowflake::dialect()`.
- `corpus/{bigquery,databricks,hive}.jsonl`: examples for
  dialects that do not yet have Chronicle configurations. These stay as
  examples until those configurations can be selected by the parser.
- `corpus/upstream/{bigquery,databricks,hive,postgres,snowflake}.jsonl`: about 600
  statements harvested from sqlparser-rs's per-dialect test suites. The ID is
  `<dialect>_<line>`, the line in upstream `tests/sqlparser_<dialect>.rs`.
  Upstream `format!()` templates (SQL containing `{…}`) are not included.
- `corpus/upstream/accepted.txt`: generated list of the upstream case IDs that
  Chronicle accepts. It is the ratchet baseline described below.

The ID carries any useful human grouping, such as query shape, expression
style, malformed input, or relative complexity. In the frozen Postgres corpus it
starts with the statement's source; the other files' own
examples record no origins. We do not record expected outcomes, implementation status, or legacy
parser verdicts in the cases. These examples are a language test corpus, not a parity target
(decisions.md D86): the corpus is a baseline, the upstream corpus a ratchet, and
reference engines, when used, optional oracles during development.

Add cases by adding an `id` and the exact `sql` to the relevant JSONL file. For
new dialects, add the examples to that dialect's file; once Chronicle exposes
that dialect, wire its file into the parse baseline test and benchmark.
`postgres.jsonl` is the exception: it is frozen until M20 closes.

## The frozen Postgres corpus

M20 closes when at least 95% of these 1,945 statements parse with the Postgres
dialect. They were chosen by source, before the work they measure, and not by
what parses. **No case is added to or removed from `postgres.jsonl` until M20
closes** (decisions.md D86), and none is edited; a case found later waits. The
test `frozen_postgres_corpus_holds_what_each_source_gave` checks the count per
source and a digest of every frozen case's ID and SQL, in file order. If it
fails, restore the file; don't update the test.

| ID starts with | Source, version and commit | Licence | Taken | Statements |
|---|---|---|---|---|
| `hatchet_` | [Hatchet](https://github.com/hatchet-dev/hatchet) v0.126.1, `cb6bdfc942c02480e2e0c4029ee2aaa92e270abf` | MIT | the queries sqlc compiled, one per Go constant, in `pkg/repository/sqlcv1/*.sql.go` and `sqlcv2/*.sql.go` | 705 |
| `kratos_` | [Ory Kratos](https://github.com/ory/kratos) v26.2.0, `9d7085948039ffb8960160d4979f71527b5cf4d5` | Apache-2.0 | the up migrations that apply to Postgres, in `persistence/sql/migrations/sql` | 518 |
| `supabase_storage_` | [Supabase Storage](https://github.com/supabase/storage) v1.112.28, `afb259db351d9ce8abf175c005893401f8556fd7` | Apache-2.0 | `migrations/tenant` and `migrations/multitenant` | 335 |
| `pgwatch_` | [pgwatch](https://github.com/cybertec-postgresql/pgwatch) v6.2.0, `e6b5e94908148256094b73602c368907f3fdc66d` | BSD-3-Clause | the SQL for the newest version of each metric, in `internal/metrics/metrics.yaml` | 76 |
| `gitlab_` | [GitLab](https://github.com/gitlabhq/gitlabhq) v19.5.1, `449ed2875c2e3c4b51169484b799f4f803194ab5` | MIT | every 50th statement (the 50th, the 100th, ...) of the 15,562 in `db/structure.sql`, a `pg_dump` | 311 |

Only GitLab is sampled. No source is capped, so a source's size is its weight in
the overall rate; the rates per source show any skew. Repeated statements are
kept: Supabase Storage has 9 exact copies. What was left out:

- Hatchet: the 3 constants of 708 built by concatenation
  (`bulkCreateDurableEventLogEntries`, `updateLogFile`,
  `updateLogFileLatestNodeIds`);
- Kratos: the down migrations and those of other databases. Where a version has
  both a Postgres file and a generic one, the Postgres file is taken, as Kratos's
  own migrator does. 21 of the 336 files hold no SQL;
- Supabase Storage: `migrations/vector_store`;
- pgwatch: `init_sql`, and the 2 metrics of 78 whose newest SQL is empty or only
  a comment (`change_events`, `server_log_event_counts`).

**Splitting.** Chronicle did not split the files, so that its own mistakes could
not shape the corpus. The scanner of Postgres itself did, through
[libpg_query](https://github.com/pganalyze/libpg_query) 17-6.2.5
(`c2c27b1e5b13584b594e5dee082f9d007b5e721b`), function
`pg_query_split_with_scanner`, on 22 December 2026. It ran outside the repository
and no crate depends on it. Each case is the exact text of one statement, its
comments included, without the closing `;` and the whitespace around it. A piece
with no SQL is not a case. As a check on the splitting, libpg_query's parser then
read every statement: all 1,945 parse as Postgres 17. That check selected and
changed nothing.

`corpus_report --dialect postgres` prints the parse rate overall and per source,
with the hand-written cases apart and the upstream Postgres rate beside it.

## Running

```sh
cargo test --manifest-path rust/Cargo.toml -p chronicle-benchmark --offline
cargo run --manifest-path rust/Cargo.toml -p chronicle-benchmark --bin corpus_report --offline
cargo run --manifest-path rust/Cargo.toml -p chronicle-benchmark --bin corpus_report --offline -- --dialect postgres
cargo check --manifest-path rust/Cargo.toml -p chronicle-benchmark --benches --offline
cargo bench --manifest-path rust/Cargo.toml -p chronicle-benchmark --bench corpus
```

Bazel builds the bench with the pinned toolchain. `corpus_bench_test` runs
each benchmark once as a check, and `corpus_bench` runs the full benchmark:

```sh
bazel test //rust/crates/chronicle-benchmark/...
bazel run -c opt //rust/crates/chronicle-benchmark:corpus_bench
```

On macOS, criterion's `alloca` compiles C with `-flto`, which Apple's `ld` can
link only if Apple's clang built it. `rust/.cargo/config.toml` sets
`CC_<target>` to `/usr/bin/clang` for macOS targets, so `cargo bench` links even
when `CC=clang` resolves to a newer Homebrew LLVM. Bazel uses its own pinned
toolchain.

The tests assert a small ANSI SQL and Snowflake smoke set, and guard the
Postgres corpus and the upstream corpus with their accepted-lists (below). The separate
`corpus_report` command is informational and non-gating: it lists accepted
examples and rejected case IDs with byte offsets and expectations, then how many
cases of each upstream file are accepted (`upstream_coverage`). For the frozen
Postgres corpus it leaves out the SQL and the accepted IDs, and prints the parse
rate (`postgres_coverage`). `--dialect ansi`, `postgres` or `snowflake` prints one
dialect's part. It does not
assert that the full corpus passes. Other dialect examples are counted as
unrun until Chronicle has configurations for them.

The upstream corpus is a ratchet, not a parity target. Every upstream case is
parsed (Postgres with `chronicle_dialects::postgres::dialect()`, Snowflake with
`chronicle_dialects::snowflake::dialect()`, and BigQuery, Databricks and Hive with
`chronicle_dialects::ansi::dialect()` until they have dialects), and the accepted IDs must
match `accepted.txt` exactly. A case in the list that stops parsing is a
regression and fails the test. A case that starts parsing also fails the test
until it is added, so every gain is protected from then on. After a change
that makes more cases parse, refresh the list and commit it:

```sh
CHRONICLE_UPDATE_UPSTREAM_BASELINE=1 cargo test --manifest-path rust/Cargo.toml -p chronicle-benchmark upstream
```

The Postgres corpus is a ratchet too: every case is parsed with
`chronicle_dialects::postgres::dialect()`, and the accepted IDs must match
`corpus/postgres_accepted.txt` exactly, in both directions. After a change that makes more
Postgres cases parse, refresh the list and commit it:

```sh
CHRONICLE_UPDATE_POSTGRES_BASELINE=1 cargo test --manifest-path rust/Cargo.toml -p chronicle-benchmark postgres
```

The Criterion target
measures lexer throughput for configured cases and parser throughput for cases
accepted during benchmark setup. Of the Postgres cases it measures only the
hand-written ones.
