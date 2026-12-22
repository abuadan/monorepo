# Hardening-08 CI runs what a contributor runs

Type: task
Status: open
Blocked by: none

## Goal

Every push is checked by the commands conventions.md names.

## Touches

- `.github/workflows` does not exist. Formatting, clippy with `-D warnings`, tests, doc tests, `cargo doc`, the Bazel build with `--config=ci`, and a dependency audit, every tool pinned in Bazel
- `warnings = "deny"` in `rust/Cargo.toml` lets a toolchain update break a local build. It moves to CI, which passes `-D warnings`; Bazel reads the same lints (D83), so its clippy must stay as strict
- `githooks/pre-push` runs clippy and no tests. Add the fast ones
- `githooks/commit-msg` does nothing. Delete it
- conventions.md: one ticket, or one part of a ticket, per commit (`8cb308f` touched 108 files)

## Done when

- a pull request with a formatting error, a lint, a failing test or a failing doc test fails CI, each seen once on a branch the user pushes
- the hooks and CI need no globally installed tool

## Docs

- conventions.md ("Verify"), CLAUDE.md (hooks)
