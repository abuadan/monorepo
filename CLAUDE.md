# monorepo

## Agent skills

### Issue tracker

Issues are tracked as local markdown files under `.scratch/<feature>/` (committed to git), not on GitHub. See `docs/agents/issue-tracker.md`.

### Domain docs

Multi-context: the root `GLOSSARY-MAP.md` points to a `GLOSSARY.md` for each context. The first context is Chronicle (`rust/crates/chronicle`). See `docs/agents/domain.md`.

## Repo layout

- Multi-language Bazel monorepo (`MODULE.bazel`, `WORKSPACE`): `rust/`, `go/`, `jvm/`, `python/`, Swift (`Package.swift`), with pnpm for JS tooling.
- Rust Cargo workspace root is `rust/` (`rust/Cargo.toml`); members are `crates/*` and `bindings/*`.
- Rust toolchain is pinned in two places that must match: `rust/rust-toolchain.toml` (cargo/rustup) and `rust.toolchain(versions = ...)` in `MODULE.bazel`. Renovate updates both together.
- Chronicle (SQL tooling, `rust/crates/chronicle*`): docs live in `rust/crates/chronicle/` — `README.md`, `roadmap.md`, `design.md`, `decisions.md`, `conventions.md`.
