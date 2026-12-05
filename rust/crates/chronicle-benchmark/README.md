# Chronicle corpus and benchmark harness

This package is a home for SQL examples and a quick way to see what Chronicle
currently parses. Each case has exactly two fields: `id` and `sql`.

## Corpus layout

- `corpus/standard.jsonl`: examples parsed with `Dialect::standard()`.
- `corpus/snowflake_poc.jsonl`: examples parsed with `Dialect::snowflake_poc()`, the Snowflake POC
  configuration.
- `corpus/{bigquery,databricks,hive,postgres,snowflake}.jsonl`: examples for
  dialects that do not yet have Chronicle configurations. These stay as
  examples until those configurations can be selected by the parser.

The ID carries any useful human grouping, such as query shape, expression
style, malformed input, or relative complexity. We do not record origins,
expected outcomes, implementation status, or legacy parser verdicts in the
cases. These examples are a language test corpus, not a parity target.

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

The tests assert a small standard-SQL and Snowflake-POC smoke set. The separate
`corpus_report` command is informational and non-gating: it lists accepted
examples and rejected case IDs with byte offsets and expectations. It does not
assert that the full corpus passes. Other dialect examples are counted as
unrun until Chronicle has configurations for them. The Criterion target
measures lexer throughput for configured cases and parser throughput for cases
accepted during benchmark setup.
