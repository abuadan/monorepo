# Hardening-08 CI runs what a contributor runs

Type: task
Status: in progress (built; to be seen failing in CI on a branch the user pushes)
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

## Answer

Built on 23 December 2026. **Open:** the four failures have not been seen in CI, and nothing has run on Linux. Both need a branch the user pushes.

- **CI** (`.github/workflows/ci.yml`) has three jobs on every push and pull request, on `ubuntu-24.04`: Cargo (formatting, clippy with `-D warnings`, tests with doc tests, `cargo doc` with `RUSTDOCFLAGS=-D warnings`), Bazel (`bazel test --config=ci //...`) and the audit. The only actions are GitHub's own `actions/checkout` and `actions/cache`, pinned by commit; Bazelisk is downloaded and checked against its sha256; Rust is the `rust-toolchain.toml` pin. `permissions: contents: read`, no secrets.
- **Cache:** the Bazel job keeps Bazel's downloads (toolchains, tools, crates) in GitHub's cache, under a key made of the lock files, and nothing it built. Bazel checks a cached file against its pinned checksum when it reads it (tried with an altered file: it downloaded it again). Unpacked repositories are not kept, because nothing checks those. The Cargo job has no cache: Cargo built an altered cached crate without a word, and its crates are under 60 MB. Pushes save the cache, pull requests only read it. Build results come later, if timed runs show the need.
- **Lint levels** in `rust/Cargo.toml` are all `warn` or `allow`: `[lints.rust] warnings = "deny"` is gone, and clippy's `all` and the six named lints moved from `deny` to `warn`, because a toolchain update can make any of them fire in new places. `.bazelrc` passes `-Dwarnings` to every Bazel clippy action, so Bazel is as strict as before. Without that line a rustc warning passes a Bazel build.
- **Rustdoc** read the old `warnings = "deny"` too: without `RUSTDOCFLAGS`, a broken doc link is now only a warning.
- **Audit:** cargo-deny 0.22.3, pinned in `tools.lock.json` (macOS arm64, Linux arm64 and x86_64; there is no x86_64 macOS release), configured in `rust/deny.toml`: advisories, bans and sources. No licence check, since no licence policy is decided. Wildcard versions are not denied: the path dependencies between crates count as wildcards while the crates are publishable.
- **`pre-push`** builds `//rust/...` and runs its tests, without `chronicle_cli_lib_test` (about 90 s) and tests with a `long` timeout (`long_chains_test`, about 170 s). The next slowest is `invariants_test`, about 12 s.
- **`commit-msg`** is deleted. **`.bazelignore`** lists `.claude/worktrees`, so `bazel query //...` no longer walks into nested checkouts.

**The audit's first finding:** `serde` 1.0.229 was yanked, with no security advisory. `Cargo.lock` now has 1.0.230, and the audit passes.

**To see CI fail**, push each of these on a branch of its own, with `git commit --no-verify` and `git push --no-verify`, since the hooks stop some of them:

1. formatting, appended to `rust/crates/acme-dialect/src/lib.rs`:

   ```rust
   /// Probe.
   pub fn probe( ) {}
   ```

2. a lint, appended to the same file:

   ```rust
   /// Probe.
   pub fn probe(bytes: &[u8]) -> bool {
       bytes.len() == 0
   }
   ```

3. a failing test, appended to `rust/crates/acme-dialect/tests/check_command.rs`:

   ```rust
   #[test]
   fn probe_fails() {
       assert_eq!(1 + 1, 3);
   }
   ```

4. a failing doc test, appended to `rust/crates/acme-dialect/src/lib.rs` (only the Cargo job sees it: the crate has no `rust_doc_test`):

   ````rust
   /// ```
   /// assert_eq!(1 + 1, 3);
   /// ```
   pub fn probe() {}
   ````
