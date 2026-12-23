# Hardening-09 The workspace holds only what Chronicle uses

Type: task
Status: resolved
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

## Answer

Built on 23 December 2026.

**Part 1, the root package.** `rust/Cargo.toml` is a virtual workspace. The package, its `src/lib.rs` and `build.rs`, `rust/bindings` and `default-members` are deleted. Of the shared dependencies, the six a crate inherits stay: `clap`, `serde`, `serde_json`, `stacker`, `tempfile` and `unicode-width`. The profile settings are as they were, without the other project's comments.

- `Cargo.lock` went from 255 packages to 125. No package that stays changed its version, source or checksum.
- `cargo test --locked` in `rust/` now runs `chronicle-types` too.

**Part 2, Bazel leftovers.** Deleted: the empty root `WORKSPACE` and `rust/Cargo.bazel.lock`, the `crate_index` repository, and the commented-out Rust blocks in `MODULE.bazel` and `rust/BUILD.bazel`, which keeps its `exports_files`. Nothing named `crate_index`. `bazel query //...` lists the same targets before and after; only the Rust ones were built.

Seen and left, as the ticket does not name them: the `gazelle:rust_cargo_lockfile` line in the root `BUILD.bazel` (there is no root `Cargo.lock`), and a commented-out `":WORKSPACE"` in `go/BUILD`.

**Part 3, shared settings.** `[workspace.package]` states the version, edition, `rust-version`, licence and `publish = false` once, and `[workspace.dependencies]` holds every dependency, the path crates included. `Cargo.lock` is unchanged.

- **Licence:** the user chose LGPL 3.0 for Chronicle only (D92). The texts are `rust/COPYING.LESSER` and `rust/COPYING`.
- **`rust-version`** is the pinned toolchain's: no older one is tested.
- **`publish = false`** now covers every crate, as none is published. So the audit can reject wildcard versions (`wildcards = "deny"`), which waited for it.
- **The audit checks licences.** Its list has no copyleft licence, to keep Apache-2.0 open for later (D92). Seen failing with MIT taken off the list.
- The sqlparser-rs corpus had no licence text beside it, as the other sources do. It has one now.
- **Tests**, asked for by the user: every crate takes the workspace's licence, both licence texts are whole (`chronicle/tests/licence.rs`), and every source of copied SQL has its licence text (`chronicle-benchmark`). A new crate cannot be missed, as the list is compared with `Cargo.lock`. Each was seen failing first.

**Part 3, the lint line.** `unwrap_used` and `expect_used` are workspace lints (`rust/Cargo.toml`), and the line is gone from all 18 `lib.rs` files.

- **Binaries are checked now.** Before, clippy accepted an `unwrap` in the `chronicle` binary; tried before and after. A new crate cannot forget the line.
- **Tests:** `rust/clippy.toml` exempts `#[test]` functions and `#[cfg(test)]` modules, but not the helper functions of a file in `tests/` or `benches/`. 18 such files have one `#![allow]` line each (the user's decision, with its reason in R4).
- **Bazel** does not find `clippy.toml` by itself: `.bazelrc` names it. Without that, clippy fails on the unit tests.
