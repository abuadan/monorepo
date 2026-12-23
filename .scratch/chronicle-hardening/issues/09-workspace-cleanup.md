# Hardening-09 The workspace holds only what Chronicle uses

Type: task
Status: in progress (parts 1 and 2 of 3 done)
Blocked by: none

## Goal

`rust/` is a virtual Cargo workspace whose settings are stated once.

## Touches

- `rust/Cargo.toml`: the root package is copied from another project (an empty `src/lib.rs`, a pyo3 `build.rs`, 32 dependencies, a git fork of `deepsize`, comments about its paths). Delete the package, `build.rs` and every workspace dependency no crate uses
- `rust/bindings/Cargo.toml`: `bindings/*` matches nothing and its dependencies are not declared. Delete, with the member pattern
- the empty `rust/Cargo.bazel.lock` and root `WORKSPACE`. Delete once Bazel builds without them
- `MODULE.bazel` declares a second crate repository, `crate_index`, over `rust/sqlinguist/Cargo.toml`, which does not exist. Delete it with the commented-out Rust blocks beside it
- `rust/BUILD.bazel` is mostly commented-out code. Keep `exports_files`
- `default-members` leaves out `chronicle-types`. Delete the list
- edition 2021 at the root and 2024 in the crates; no `rust-version`, licence or `[workspace.package]`; two crates set `publish = false`. State them once. The licence is the user's to name
- `rowan`, `criterion`, `unicode-properties` and the path crates move to `[workspace.dependencies]`
- 18 crates repeat the `unwrap_used` and `expect_used` line. Workspace lints, with the test exemptions in `clippy.toml`

## Parts

1. Delete the root package, `bindings` and the unused dependencies
2. Bazel leftovers
3. `[workspace.package]`, shared dependencies and lints

## Done when

- both builds and every check pass after each part, and `Cargo.lock` holds nothing only the deleted package used

## Out of scope

- `too_many_arguments` (22)

## Docs

- CLAUDE.md ("Repo layout" names `WORKSPACE` and `bindings/*`); R4 names the per-crate lint line

## Answer (parts 1 and 2; part 3 is open)

Built on 23 December 2026.

**Part 1, the root package.** `rust/Cargo.toml` is a virtual workspace. The package, its `src/lib.rs` and `build.rs`, `rust/bindings` and `default-members` are deleted. Of the shared dependencies, the six a crate inherits stay: `clap`, `serde`, `serde_json`, `stacker`, `tempfile` and `unicode-width`. The profile settings are as they were, without the other project's comments.

- `Cargo.lock` went from 255 packages to 125. No package that stays changed its version, source or checksum.
- `cargo test --locked` in `rust/` now runs `chronicle-types` too.

**Part 2, Bazel leftovers.** Deleted: the empty root `WORKSPACE` and `rust/Cargo.bazel.lock`, the `crate_index` repository, and the commented-out Rust blocks in `MODULE.bazel` and `rust/BUILD.bazel`, which keeps its `exports_files`. Nothing named `crate_index`. `bazel query //...` lists the same targets before and after; only the Rust ones were built.

Seen and left, as the ticket does not name them: the `gazelle:rust_cargo_lockfile` line in the root `BUILD.bazel` (there is no root `Cargo.lock`), and a commented-out `":WORKSPACE"` in `go/BUILD`.
