# Hardening-05 The command line: subcommands, exit codes, closed pipes

Type: task
Status: open
Blocked by: none

## Goal

The CLI does what its arguments say, exits with a code a script can trust, and never panics on its output (R4, R12).

## Slice

`chronicle check PATH..`, `chronicle parse` and `chronicle project`, each taking a path or `--sql TEXT`, replace `--compile`, `--query`, `--check` and `--project` (ruling, spec.md). Exit 0 is clean, 1 SQL problems, 2 usage, unknown dialect or file errors; a run with both exits 2.

## Touches

- `println!` and `eprint!` (`chronicle-cli/src/lib.rs`) panic on a closed pipe (reproduced for `println!`). One locked writer, `writeln!`, and `BrokenPipe` as a clean exit
- reproduced: `--project` guesses path or SQL from whitespace. Separate arguments
- reproduced: a directory scan skips `.SQL` files silently. The extension is compared without case
- an unreadable subdirectory aborts the run while an unreadable file is skipped. Both are reported, the run goes on, and it ends with exit 2
- `Result<bool, CliError>`, `short: bool` and the flags checked at run time become an `Outcome` enum and clap subcommands; "no input" is then clap's own message (today's omits `--check` and `--project`, reproduced)
- `CliError` (`error.rs`): the unknown-dialect help prints a source-tree path; say what to do instead. `io::Error` becomes text; keep it as `source` with path and operation (R2). R3 asks for `Clone + Eq` errors, which `io::Error` is not: settle this in the change
- `impl From<Registry> for Result<..>` (`chronicle-dialects/src/registry.rs`) exists only for `run(impl Into<..>)`. `run(Registry)`
- `FileId(0)` in `check_project` becomes the id `SourceMap` gives

## Parts

1. Closed pipes, `.SQL` files and unreadable directories
2. Subcommands, `Outcome` and exit codes
3. `CliError`, `run(Registry)` and the file id

## Done when

Tests first (conventions.md), run against the real binary.

- a closed standard output or error ends the process with no panic
- each exit code has a test, with one for SQL problems beside an unreadable file
- no old flag is left in code, README.md or open tickets (M20-05, M20's and M21's specs, M21-01, M21-03)

## Out of scope

- a project of several files (`chronicle-m21-project/01`); `--format` (M25)

## Docs

- README.md ("Today"), roadmap.md; D74 where it describes `chronicle_cli::run`
