# Hardening-05 The command line: subcommands, exit codes, closed pipes

Type: task
Status: resolved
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

## Answer

**Part 1.** One `Console` holds both locked streams. A closed pipe ends the run quietly, with the exit code of the worst problem met so far; any other write failure is `CliError::WriteOutput`. The `.sql` extension is compared without case. `SourceSet::list` returns a `Listing` of what it found and what it could not read, so one unreadable directory no longer hides the rest.

**Part 2.** `chronicle check PATH..`, `chronicle parse` and `chronicle project`, each with `--sql TEXT` in place of a path. `Outcome` is 0, 1 or 2 as ruled, and the worst one met wins. The bare command is a usage error (exit 2), free for M21.

**Part 3.** `io::Error` is neither `Clone` nor `Eq`, so R2 and R3 meet in `chronicle_source::IoCause`, which shares the error and compares its kind and text; it is the `source` of `CliError` and `SourceSetError`. `run` takes a `Registry`; a refused registration is returned by the binary's own `main` (D74), and `impl From<Registry> for Result<..>` is gone. The unknown-dialect help names no source file.

**Not real.** `FileId(0)` in `check_project`: M20-05 had replaced it.

**Known.** `--sql` accepts text that starts with `-`, because SQL often starts with a comment, so `--sql --short` reads `--short` as SQL. A path whose parent folder cannot be entered is still reported as not being a file or directory.

**Checks**, with 04 on top of `2524c0d`: 887 Cargo tests, clippy, docs and formatting clean, 41 of 41 Bazel targets. Parts 1 and 2 also pass alone.
