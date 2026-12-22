# Chronicle corpus and benchmark harness

This package is a home for SQL examples and a quick way to see what Chronicle
currently parses. Each case has exactly two fields: `id` and `sql`.

## Corpus layout

- `corpus/ansi.jsonl`: examples parsed with `chronicle_dialects::ansi::dialect()`.
- `corpus/postgres.jsonl`: examples parsed with `chronicle_dialects::postgres::dialect()`. It is
  guarded by `corpus/postgres_accepted.txt`, a generated list of the case IDs the dialect accepts
  (see the ratchet below).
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
style, malformed input, or relative complexity. We do not record origins,
expected outcomes, implementation status, or legacy parser verdicts in the
cases. These examples are a language test corpus, not a parity target
(decisions.md D86): the corpus is a baseline, the upstream corpus a ratchet, and
reference engines, when used, optional test oracles.

Add cases by adding an `id` and the exact `sql` to the relevant JSONL file. For
new dialects, add the examples to that dialect's file; once Chronicle exposes
that dialect, wire its file into the parse baseline test and benchmark.

## Running

```sh
cargo test --manifest-path rust/Cargo.toml -p chronicle-benchmark --offline
cargo run --manifest-path rust/Cargo.toml -p chronicle-benchmark --bin corpus_report --offline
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
cases of each upstream file are accepted (`upstream_coverage`). It does not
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
accepted during benchmark setup.
