# Chronicle hardening

A review of the whole Rust workspace at `526b3a9` found bugs, band-aids (code that hides a problem instead of reporting it) and anti-patterns. This effort fixes them beside the milestones. Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md). Paths in the tickets are under `rust/crates/`.

## Goal

What a user sees is right (errors, fixes, exit codes, speed), nothing is dropped or guessed without saying so (R15, D10), and CI, tests and lints keep it that way.

## Done when

- every ticket is resolved, or closed with the reason its finding was not real
- doubling the input of any CLI command roughly doubles its time
- no input within the source size limit panics or aborts, and none is rejected for nesting that a real query could have
- a fix marked `MachineApplicable` always gives text that parses
- CI runs formatting, clippy, tests, doc tests, the Bazel build and the dependency audit
- the lints in 27 are on for the workspace

## Baseline

22 December 2026, at `52b8ccd`, in a new worktree: `cargo test --locked` 752 passed, 0 failed; `cargo clippy --locked --all-targets -- -D warnings`, `cargo doc --locked --no-deps` and `cargo fmt --check` clean; `bazel test //rust/crates/...` 40 of 40 pass. The Cargo commands ran over `default-members`, which leaves out `chronicle-types` (09); its 2 tests make the baseline over every crate 754.

## Rulings

22 December 2026:

- **Nesting (03).** Valid SQL must parse, however deep. One limit for every dialect, there only so that no input overflows the stack, and set as high as the measured stack allows. Discouraging deep nesting is a lint's job (M26), not the parser's.
- **Exit codes (05).** 0 clean; 1 SQL problems; 2 usage, unknown dialect and file errors. A run with both SQL problems and an unreadable file exits 2, because the check is incomplete.
- **Command line (05).** `chronicle check`, `chronicle parse` and `chronicle project` replace the exclusive flags, with no shims (R14). A bare `chronicle --env dev` stays free for M21.
- **M20-12.** Its code has landed; the M20 work closes its ticket. Nothing here waits for that.

## Notes

- **Marks.** *Reproduced* means the review ran it. Everything else was only read: confirm it with a failing test first, and if it is not real, say so in the Answer and drop it.
- **Commits.** One commit per ticket. A ticket too large for that lists its *Parts*, and each part is one commit.
- **Order.** 01 to 07 (bugs a user sees), 08 to 10 (safety net), 11 to 15 (independent cleanup), 16 to 18 (lexer, language, dialect construction), 19 to 21 (lowering and AST, with M20-17 and M20-29), 22 to 26 (grammar engine, after M20-03), 27 (lints), 28 (speed). 01 to 10 wait for no open M20 ticket. Each ticket's `Blocked by` line is the source of truth.
- **Overlap with the milestones.** Where a milestone ticket already owns a finding, the ticket here links to it and does not repeat the work.
- **Approvals still needed** (conventions.md, "Dependencies need approval"), asked for when the ticket starts: a property-testing crate (10) and a pinned dependency-audit tool (08). Approved on 22 December 2026: `unicode-width` (04) and `stacker` (03).
- **Rulings still needed**, asked for when the ticket starts: surrogate pairs in `U&` strings, which D91 calls an error (16).

## Tickets

- [Hardening-01 Time grows with the input, not its square](issues/01-quadratic-paths.md)
- [Hardening-02 Suggested fixes that are wrong](issues/02-wrong-suggested-fixes.md)
- [Hardening-03 Nesting: valid SQL parses, however deep](issues/03-nesting-limit.md)
- [Hardening-04 The renderer never panics and points at the right column](issues/04-diagnostics-renderer.md)
- [Hardening-05 The command line: subcommands, exit codes, closed pipes](issues/05-cli.md)
- [Hardening-06 No statement is skipped silently](issues/06-silent-statements.md)
- [Hardening-07 Wrong type sizes and unclear errors](issues/07-wrong-results-and-messages.md)
- [Hardening-08 CI runs what a contributor runs](issues/08-ci-and-hooks.md)
- [Hardening-09 The workspace holds only what Chronicle uses](issues/09-workspace-cleanup.md)
- [Hardening-10 Tests that would have caught these](issues/10-tests.md)
- [Hardening-11 One error type per mistake](issues/11-error-types.md)
- [Hardening-12 The binder and catalog say when they do not know](issues/12-binder-and-catalog.md)
- [Hardening-13 Source ids, offsets and decimal types](issues/13-source-and-types.md)
- [Hardening-14 Each fact is written once](issues/14-duplicated-definitions.md)
- [Hardening-15 A smaller public API and smaller files](issues/15-public-api-and-files.md)
- [Hardening-16 Lexer types that cannot be wrong](issues/16-lexer-types.md)
- [Hardening-17 Words and symbols with one representation](issues/17-words-and-symbols.md)
- [Hardening-18 Built-in dialects are valid without `unreachable!`](issues/18-dialect-construction.md)
- [Hardening-19 AST types without impossible states](issues/19-ast-types.md)
- [Hardening-20 Lowering reads kinds, not text](issues/20-lowering-code.md)
- [Hardening-21 Dropped or misread syntax that milestones own](issues/21-dropped-syntax-pointers.md)
- [Hardening-22 `compile.rs` as one method per check](issues/22-compile-rs.md)
- [Hardening-23 One grammar engine](issues/23-one-engine.md)
- [Hardening-24 Dialect mistakes fail when the dialect is built](issues/24-names-resolved-at-build.md)
- [Hardening-25 Parser state that cannot be half-built](issues/25-parser-state-types.md)
- [Hardening-26 Parser invariants hold in release too](issues/26-parser-invariants.md)
- [Hardening-27 Turn the lints on](issues/27-lints.md)
- [Hardening-28 Benchmark, then decide](issues/28-benchmark-then-decide.md)
