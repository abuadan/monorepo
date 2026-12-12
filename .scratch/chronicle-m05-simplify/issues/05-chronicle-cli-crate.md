# M5-05 Move the binary into chronicle-cli

Type: task
Status: resolved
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

## Comments

New crate `chronicle-cli` holds the command line; `chronicle` is now library-only. The binary keeps the name `chronicle` (`[[bin]] name = "chronicle"`, `doc = false` so its docs do not collide with the `chronicle` library's), so users still type `chronicle --check`. The package is the library `chronicle_cli` (`run()`, `CliError`) plus a three-line `main.rs`; `run()` is where M6-05's `run(registry)` will grow. `chronicle/src/main.rs`, its `rust_binary` and binary test target, and the `clap` and `tempfile` dependencies of `chronicle` are deleted (R14). No other file referenced the old `chronicle_bin` target. The crate is added to the workspace `default-members`, so plain `cargo test` and `cargo clippy` cover it.

`CliError` (R1, R2, R3, R7, R12) is one enum named after the problem: `NoInput`, `PathNotFound { path }`, `NoSqlFiles { path }`, `ReadDirectory { path, kind, reason }`, `ReadFile { path, kind, reason }`. I/O errors carry the operation (variant) and the path, plus the `ErrorKind` for matching and the OS text as a `String`, so the type stays `Clone + PartialEq + Eq` and wraps no dependency error. `Display` is lowercase, has no trailing period and does not chain the cause; `reason()` exposes the OS text and only the binary's `report` appends it, so the printed lines are unchanged. Library crates still never print. Unreadable files found during `--check` are counted and reported, not fatal, as before.

Tests first: `tests/check_command.rs` runs the real binary (syntax error: exit 1 with the diagnostic and the summary; valid SQL: exit 0; missing path; no `--compile`/`--query`). It failed against an empty `main` (4 failures) before the code was moved. Cargo finds the binary through `CARGO_BIN_EXE_chronicle`; Bazel runs it through `data = [":chronicle"]` and `env = {"CHRONICLE_BIN": "$(rootpath :chronicle)"}`. Unit tests moved from `main.rs` (2) and gained three (`NoSqlFiles`, `PathNotFound` and the `Display` text), all asserting variants.

Before and after: I ran the old binary and the new one on 12 argument sets (`--check` on a directory, file and `--short`, `--dialect standard` and `snowflake-poc`, an unreadable file, an empty directory, a missing path, `--compile` of good and bad files, `--query`, no mode) and compared stdout, stderr and exit codes. They are identical.

What ran: `cargo test --locked` (from `rust/`): 276 passed, 0 failed, in 30 binaries (the M5-02 count was 271 in 29); `cargo clippy --locked --all-targets -- -D warnings`: clean; `cargo doc --locked --no-deps`: no warnings; `bazel test //rust/crates/...`: 19 of 19 targets pass (two new: `chronicle_cli_lib_test`, `check_command_test`; `chronicle_bin_test` is gone).
