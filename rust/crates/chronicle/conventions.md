# Chronicle conventions

Rules every change follows. Code comments cite them as `conventions.md R4` and so on. They come from Roman Kashitsyn's [Designing error types in Rust](https://mmapped.blog/posts/12-rust-error-handling.html) (*be empathetic to the caller*) plus the standard-library traits that make types feel native, and serve one aim: **a full tree, and errors that point at exactly where the problem is.**

## Working rules

- **Tests first.** Every item that changes code starts with a failing test and ends with a stated "done when". A research ticket ends with a written answer instead.
- **Which core aim needs this?** (decisions.md, 13 December 2026, D22.) The core exists to understand, bind and type SQL, check its correctness, and expose the results as public building blocks. Work no core aim needs goes in a crate on top.
- **No back doors.** Crates on top, Chronicle's own included (lineage, the relational IR, rule families, the CLI and LSP), use only public API; the core never depends on them.
- **Cargo first, Bazel kept in step.** Develop with Cargo. Every crate's `BUILD.bazel` mirrors its Cargo targets: library, binaries, unit tests, each `tests/*.rs` integration test as its own `rust_test`, and a `rust_doc_test` where the crate has doc tests. Every Rust target sets `lint_config = ":lints"` (an `extract_cargo_lints` target), so Bazel compiles and runs clippy with the same `[workspace.lints]` as Cargo. Every Chronicle `Cargo.toml` has `[lints] workspace = true`.
- **Verify** with both, and say exactly what ran. From the Cargo workspace root (`rust/`): `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo doc --locked --no-deps` over the `chronicle` facade crate and every `chronicle-*` crate. Bazel does not build docs, so `cargo doc` is the only check of doc links (a public doc linking to a private item fails it). From the repository root: `bazel test //rust/crates/...` (clippy runs on every Bazel build, `.bazelrc`). Passing checks do not imply broad SQL support.
- **Dependencies need approval.** Do not add a third-party crate without explicit approval.
- **Scope.** Keep changes inside `rust/crates/chronicle*` and the workspace metadata they need, unless the task says otherwise.
- **Claims match the code.** A keyword list is not a conformance claim; analysis Chronicle does not do yet is reported as `Unknown(NotChecked)`, never as checked.
- Keep [roadmap.md](roadmap.md) and [decisions.md](decisions.md) up to date in the same change.

## Current state

The verification rule above is met (12 December 2026, ticket M5-01), in the real repository workspace with Rust 1.100.1:

- `cargo build --locked --all-targets`: no warnings; `rust/Cargo.lock` is current.
- `cargo test --locked`: 450 tests in 42 test binaries (unit, integration and doc tests) pass (14 December 2026, after the M7-01 follow-ups).
- `cargo clippy --locked --all-targets -- -D warnings`: clean, with the workspace lints inherited.
- `cargo doc --locked --no-deps`: no warnings (added to the rule after M5-02, 12 December 2026).
- `bazel test //rust/crates/...`: 26 test targets pass (14 December 2026), with clippy and the same lints. They cover everything Cargo runs (unit, integration and doc tests).

Known gap: Bazel's clippy check does not cover `cargo_build_script` targets (`chronicle-dialect/build.rs`); `cargo clippy` does.

## API and error rules

**R1. One specific error enum per layer; no umbrella error.** `LexError`, `ParseError`, `SourceTooLarge`, `DialectError`, analysis errors, `CatalogError`, `CliError`. No `ChronicleError`, no `anyhow` or `Box<dyn Error>` in libraries.

**R2. Describe the SQL problem, not the tool.** Variants are named `UnterminatedString`, `UnknownColumn`, never after the component that noticed. No public error wraps a dependency's error; `std::io::Error` only, with operation and path. Rowan's `TextRange`, `TextSize` and `SyntaxNode` are public API on purpose (the tree is the product); bumping Rowan is a breaking change.

**R3. Embed, do not wrap.** Flatten what callers match on (`ParseError: From<LexError>`). Errors hold plain data and are `Clone + PartialEq + Eq + Send + Sync + 'static`.

**R4. Panics only for our own bugs.** Caller data (source, files, config) never reaches `unwrap`, `expect` or an unchecked slice. Library crates carry `#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]` with a reasoned `#[allow]` at each documented invariant.

**R5. Parse, don't validate.** Validate input once into a type (`SourceText`, `Keyword`, `Dialect`, `Name`) through `FromStr` or `TryFrom`; code downstream cannot see an invalid value.

**R6. Standard traits where they mean something.** `Display`, `Error`, `FromStr`, `From`, `TryFrom`, `Iterator`, `IntoIterator`, `FromIterator`, `Extend`, `Default`, `Hash`, `Ord`: implement when the type has that meaning, not for completeness.

**R7. `Display`.** Formats lazily from fields; lowercase start, no trailing period, no chained cause; never shows literal contents (R10). Context the error does not own (file, line) comes through a display adapter.

**R8. Errors point at exact locations.** Error fields are private; constructors take the tokens involved and derive the span. Span rules: an unexpected token covers the token; a missing token is zero-width at the end of the last significant token (not after trivia); an unclosed delimiter is zero-width where the closer was expected plus a label on the opener. Every span lies in the source, on character and token boundaries (checked by the invariant tests).

**R9. Errors carry data to act on.** Typed fields (`Expectation`, `FoundToken`, names with related spans) rather than strings; a `reason: String` only beside typed fields.

**R10. No sensitive data.** SQL literals may hold customer data. Errors and diagnostics record *what kind* of token was found, never the contents of string or number literals. Names may appear (they are schema, not data). One exception: SQL inside a dynamic-SQL string (`EXECUTE`, `EXECUTE IMMEDIATE`) is code, so diagnostics may show it, but literals inside that SQL stay hidden.

**R11. Test errors by kind and span.** Assert `kind()` and `span()`; keep rendered-text snapshots few and in the facade. Each public error enum has an exhaustive test helper so a new variant breaks the build until handled.

**R12. Libraries return, the binary prints.** Library crates never print. The binary uses a small `CliError`, not `anyhow`.

**R13. API hygiene.** `#[must_use]` on results and collections of errors; results that may be uncertain are values that force the caller to handle `Unknown` and `Conflicting` (decisions.md D10; no shortcut that reads them as known); compile-time `Send + Sync + 'static` checks on error types and `Parse`; public enums exhaustive inside the workspace (revisit `#[non_exhaustive]` at the first external release); recoverable errors are values collected during recovery.

**R14. Delete as you go.** A change that adds a replacement deletes what it replaces in the same change: no deprecated shims, no commented-out or `#[allow(dead_code)]` code. Temporary code is marked `// SCAFFOLD(Mn): remove when ...`. Before deleting a public item, check every consumer. A type that admits a state the code calls impossible is split, not guarded with `unreachable!`.

**R15. Nothing is dropped.** Every part of a statement is kept in the owned AST; a part not analysed yet is `Unknown(NotChecked)`, owned by Chronicle or by the dialect that added the syntax, and counted, never an error, until it is (decisions.md D2, D10).

**R16. No amplification.** An artifact Chronicle writes holds nothing its inputs did not: built from the repository, nothing the repository lacks; fetched from a live database, only what Chronicle needs. No access information is fetched or stored; statistics are aggregates only, never values (decisions.md D15, D16). Derived security answers are computed in memory and never written.

## Code style

- Table-driven code and exhaustive `match` over `if`/`else` ladders; small single-purpose functions with early returns.
- No `unsafe`; `///` docs on public items; `clippy` clean.
- Grammar is organised by production family (`grammar/expr.rs`, `grammar/query.rs`, ...), each module documenting the productions it owns in EBNF.
- Tests: exact ordered tree snapshots for small inputs, not "contains a node of kind X"; generated inputs for invariants (lossless, ordered spans, progress).
