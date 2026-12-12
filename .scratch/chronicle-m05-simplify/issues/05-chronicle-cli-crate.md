# M5-05 Move the binary into chronicle-cli

Type: task
Status: open
Blocked by: chronicle-m05-simplify/02

## Goal

The CLI will depend on catalog, lineage, migrate and lint; nothing may depend on it. Move the binary out of the facade now so every slice from M7 lands its user-visible part in `chronicle-cli`.

## Slice

`cargo run -p chronicle-cli -- --check path/to/sql --dialect standard` prints the same diagnostics and exit code as today's `chronicle --check`.

## Touches

- new crate `chronicle-cli`
- `chronicle` becomes library-only
- workspace members
- `BUILD.bazel` (mirror the Cargo targets with `lint_config`; verify with `bazel test`)

## Done when

Tests first (conventions.md).

- an integration test runs the `chronicle-cli` binary on a fixture with a syntax error and asserts the output and non-zero exit
- `chronicle` has no `main`; R12: the binary prints through a small `CliError`

## Out of scope

- dialect registry (M6-01)
- `--project` (M7-01)

## Docs

- README.md crates table and "Try it"
- roadmap.md M5
