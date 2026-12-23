# monorepo

## Agent skills

### Issue tracker

Issues are tracked as local markdown files under `.scratch/<feature>/` (committed to git), not on GitHub. See `docs/agents/issue-tracker.md`.

### Domain docs

Multi-context: the root `GLOSSARY-MAP.md` points to a `GLOSSARY.md` for each context. The first context is Chronicle (`rust/crates/chronicle`). See `docs/agents/domain.md`.

## Repo layout

- Multi-language Bazel monorepo (`MODULE.bazel`): `rust/`, `go/`, `jvm/`, `python/`, Swift (`Package.swift`), with pnpm for JS tooling.
- Rust Cargo workspace root is `rust/` (`rust/Cargo.toml`); members are `crates/*`.
- Rust toolchain is pinned in two places that must match: `rust/rust-toolchain.toml` (cargo/rustup) and `rust.toolchain(versions = ...)` in `MODULE.bazel`. Renovate updates both together.
- Git hooks live in `githooks/` (enable with `git config core.hooksPath githooks`): pre-commit formats via `bazel run //bazel/tools/format` and lints staged files with `//bazel/tools/lint:*`; pre-push builds `//rust/...` with clippy and runs its tests, except those with a `long` timeout. CI (`.github/workflows/ci.yml`) runs what `rust/crates/chronicle/conventions.md` "Verify" names. `bazel build --config=lint //...` runs the lint aspects in `bazel/tools/lint/linters.bzl` over target sources (off by default, on in `--config=ci`). All tools are pinned in Bazel (`bazel/tools/tools.lock.json` for native binaries, `bazel/tools/jvm_tools_install.json` for JVM) — don't add hooks that need globally installed tools.
- Chronicle (SQL tooling, `rust/crates/chronicle*`): docs live in `rust/crates/chronicle/`. `decisions.md` is the current record of every decision (D1 to D91; cite by number), `design.md` holds the crate map and architecture, `roadmap.md` the milestones (M20 to M31) and state, plus `README.md`, `GLOSSARY.md` and `conventions.md`. Tickets are in `.scratch/chronicle-mNN-*/`; resolved ones are in `.scratch/chronicle-archive/`.
