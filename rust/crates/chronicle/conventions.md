# Chronicle conventions

Rules every change follows. The API and error rules come from Roman Kashitsyn's [Designing error types in Rust](https://mmapped.blog/posts/12-rust-error-handling.html) (*be empathetic to the caller*) plus the standard-library traits that make types feel native, and serve one aim: **a full tree, and errors that point at exactly where the problem is.** Code comments and tickets cite them as `conventions.md R4` and so on; like decision numbers, R-numbers never change. Decisions are cited as D-numbers from [decisions.md](decisions.md).

## Working rules

- **Tests first.** Every item that changes code starts with a failing test and ends with a stated "done when". A research ticket ends with a written answer instead.
- **Which core aim needs this?** (D22.) The core exists to understand, bind and type SQL, check its correctness, and expose the results as public building blocks. Work no core aim needs goes in a crate on top.
- **No back doors.** Crates on top, Chronicle's own included (`chronicle-lint`, `chronicle-inspect`, `chronicle-migrations`, the CLI and the language server), use only public API; the core never depends on them; side crates depend on no Chronicle layer (D35). Which crate owns what is fixed in the [crate map](design.md#crate-map) (D27): a row comes before a crate.
- **Cargo first, Bazel kept in step** (D83). Develop with Cargo. Every crate's `BUILD.bazel` mirrors its Cargo targets: library, binaries, unit tests, each `tests/*.rs` integration test as its own `rust_test`, and a `rust_doc_test` where the crate has doc tests. Every Rust target sets `lint_config = ":lints"` (an `extract_cargo_lints` target), so Bazel compiles and runs clippy with the same `[workspace.lints]` as Cargo. Every Chronicle `Cargo.toml` has `[lints] workspace = true`.
- **Verify** with both, and say exactly what ran. CI (`.github/workflows/ci.yml`) runs these on every push and pull request. Lint levels in `rust/Cargo.toml` are `warn`, so that a toolchain update does not break a local build; a warning fails the check through the flags below. From the Cargo workspace root (`rust/`), over the `chronicle` facade crate and every `chronicle-*` crate:
  - `cargo fmt --all -- --check`
  - `cargo clippy --locked --all-targets -- -D warnings`
  - `cargo test --locked`, doc tests included
  - `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps`. Bazel does not build docs, so this is the only check of doc links (a public doc linking to a private item fails it)

  From the repository root:
  - `bazel test //rust/crates/...`. Clippy runs with `-Dwarnings` on every Bazel build (`.bazelrc`). CI runs `bazel test --config=ci //...`, which adds the formatting and lint checks over the whole repository
  - after a dependency change, the audit CI runs (`rust/deny.toml`): `bazel run --run_under="cd $PWD/rust &&" //bazel/tools/lint:cargo_deny -- --locked check advisories bans licenses sources`

  Passing checks do not imply broad SQL support; `cargo run -p chronicle-benchmark --bin corpus_report`, from `rust/`, measures the coverage that README.md and roadmap.md state.
- **One ticket, or one part of a ticket, per commit**, so that each can be read, checked and reverted on its own.
- **Dependencies need approval.** Do not add a third-party crate without explicit approval. Approved so far, beyond what the workspace already uses: `rayon` (D84), `toml` with `serde` (D52), `serde_json`, `parquet` and `arrow` behind a `chronicle-cli` feature flag (D59), `unicode-properties` with only its `general-category` feature, for the standard's name repertoire (D91, M20-22), `unicode-width`, for markers that stand under wide and combining characters (Hardening-04), and `stacker`, for a stack that grows with the nesting (Hardening-03).
- **Scope.** Keep changes inside `rust/crates/chronicle*` and the workspace metadata they need, unless the task says otherwise.
- **Claims match the code.** A keyword list is not a conformance claim; analysis Chronicle does not do yet is reported as `Unknown(NotChecked)`, never as checked.
- **Keep the documents current in the same change:** [roadmap.md](roadmap.md) for state, [decisions.md](decisions.md) for a new or changed decision, the crate map in [design.md](design.md) for crate responsibilities, and [GLOSSARY.md](GLOSSARY.md) for a new or changed term.
- **Review the code for debt at the end of every milestone**, before the next one starts, with the `chronicle-debt-review` skill. Each review counts the same signs as the one before it, so that growth shows, and what the user accepts becomes tickets.

## Fallbacks

These are not rules but fallbacks, used to check that a change stays consistent with the approach. They are applied in every review of the documents (the `chronicle-doc-review` skill). Where one seems to conflict with a decision, the decision wins and the conflict is raised.

- **Separation of responsibilities.** Each stage answers one question. A later stage does not redo a decision an earlier stage made.
- **No stage knows a dialect; it is handed one.** No layer holds a fact about a particular dialect or branches on which dialect it has (D90). Each needs a dialect to do anything useful, and receives the part it reads as data: the lexer its `LexicalConfig`, the parser the dialect's words and syntax.
- **What a symbol or a prefix is, is defined by the common lexical set or by the dialect, and nowhere else** (D91).
- **When the dialect does not say what something is, say so.** Flag it rather than guess at it, default it or pass it on to a later stage. A gap shows that the dialect is missing information.

## Writing documents and tickets

- **Cite decisions by number** (D1 to D93), not by date.
- **Point at code by name, never by line number.** Cite the function, struct, enum, trait or impl (`lower_select` in `chronicle-ast/src/lower.rs`, `impl PartialEq for Syntax`), and a document by its section (README.md, "Today"). Line numbers shift with every edit, so a `file:line` in a document or ticket goes stale. Example diagnostic output, which prints locations, is not a citation.
- **One purpose per document.** decisions.md says what is decided, design.md how it is built and why, roadmap.md when and what state (verification results included), GLOSSARY.md what words mean, the README what Chronicle is and what runs today. A crate doc (`chronicle-lexer/LEXING.md`, a crate README) explains how that crate applies the decisions. It records no decisions and no open work, and its "Where the code is today" points to tickets. Only the roadmap and tickets say what is open.
- **Rewrite, don't patch** (D44): a document that has drifted from the decisions is rewritten from them, not corrected section by section. There are no length targets; remove what is stale or wrong.
- **Diagrams show structures**, with the step that builds each on the arrow (`text ──lex──► tokens ──parse──► CST`).
- **Tickets** follow `docs/agents/issue-tracker.md`: one folder per milestone under `.scratch/`, a `spec.md` and `issues/NN-slug.md` with `Blocked by` lines, citing D-numbers (D69).

## API and error rules

**R1. One specific error enum per layer; no umbrella error.** `LexError`, `ParseError`, `SourceTooLarge`, `DialectError`, `BindError`, `CatalogError`, `CliError`. No `ChronicleError`, no `anyhow` or `Box<dyn Error>` in libraries.

**R2. Describe the SQL problem, not the tool.** Variants are named `UnterminatedString`, `UnknownColumn`, never after the component that noticed. No public error wraps a dependency's error; `std::io::Error` only, with operation and path. Rowan's `TextRange`, `TextSize` and `SyntaxNode` are public API on purpose (the tree is the product); bumping Rowan is a breaking change.

**R3. Embed, do not wrap.** Flatten what callers match on (`ParseError: From<LexError>`). Errors hold plain data and are `Clone + PartialEq + Eq + Send + Sync + 'static`. An `io::Error` (R2) is held as `chronicle_source::IoCause`, which has those traits.

**R4. Panics only for our own bugs.** Caller data (source, files, configuration) never reaches `unwrap`, `expect` or an unchecked slice. Clippy's `unwrap_used` and `expect_used` are on for the whole workspace (`rust/Cargo.toml`), so a new crate or binary is checked without doing anything.

- **The default is to handle the error:** return it (R1), or make the bad value impossible (R5).
- **`expect` in shipped code** is only for a documented invariant of our own, with an `#[allow]` that gives the reason.
- **`unwrap` is allowed in test and benchmark code only.** There a panic is the right result: it stops the test at the step that broke and prints the error with its file and line, which a returned error does not. No user's input reaches it. `rust/clippy.toml` exempts `#[test]` functions and `#[cfg(test)]` modules; a file in `tests/` or `benches/` whose helper functions need it says so in one `#![allow]` line at its top. This is an exception for tests, not a pattern to copy into shipped code.

**R5. Parse, don't validate.** Validate input once into a type (`SourceText`, `Keyword`, `Name`, `Words`, `NameRules`, `TypeSpellings`) through `FromStr`, `TryFrom` or a builder's `build`; code downstream cannot see an invalid value.

**R6. Standard traits where they mean something.** `Display`, `Error`, `FromStr`, `From`, `TryFrom`, `Iterator`, `IntoIterator`, `FromIterator`, `Extend`, `Default`, `Hash`, `Ord`: implement when the type has that meaning, not for completeness.

**R7. `Display`.** Formats lazily from fields; lowercase start, no trailing period, no chained cause; never shows literal contents (R10). Context the error does not own (file, line) comes through a display adapter.

**R8. Errors point at exact locations.** Error fields are private; constructors take the tokens involved and derive the span. Span rules: an unexpected token covers the token; a missing token is zero-width at the end of the last significant token (not after trivia); an unclosed delimiter is zero-width where the closer was expected plus a label on the opener. Every span lies in the source, on character and token boundaries (checked by the invariant tests). One exception: an invalid escape inside a literal (`U&'\00zz'`) covers the escape itself, which lies inside its token, on character boundaries. Text produced from other text points back through mapped spans (D72).

**R9. Errors carry data to act on.** Typed fields (`Expectation`, `FoundToken`, names with related spans) rather than strings; a `reason: String` only beside typed fields.

**R10. No sensitive data.** SQL literals may hold customer data. Errors and diagnostics record *what kind* of token was found, never the contents of string or number literals; an invalid literal is reported by its type and the rule it breaks (D5). Object descriptions (`COMMENT ON`, `OPTIONS(description=...)`) are never quoted (D17). Names may appear: they are schema, not data. One exception: SQL inside a dynamic-SQL string is code, so diagnostics may show it, but literals inside that SQL stay hidden (D81).

**R11. Test errors by kind and span.** Assert `kind()` and `span()`; keep rendered-text snapshots few and in the facade. Each public error enum has an exhaustive test helper so a new variant breaks the build until handled.

**R12. Libraries return, the binary prints.** Library crates never print. The binary uses a small `CliError`, not `anyhow`.

**R13. API hygiene.** `#[must_use]` on results and collections of errors. Results that may be uncertain are values that force the caller to handle `Unknown` and `Conflicting`, with no shortcut that reads them as known (D10). Compile-time `Send + Sync + 'static` checks on error types and `Parse`. Public enums, specification enums included, are exhaustive inside the workspace, so a new variant is a compile error at every match; `#[non_exhaustive]` is revisited at the first external release. A public struct may be `#[non_exhaustive]`, so that other crates must use its constructor (R5). Recoverable errors are values collected during recovery.

**R14. Delete as you go.** A change that adds a replacement deletes what it replaces in the same change: no deprecated shims, no commented-out or `#[allow(dead_code)]` code. Temporary code is marked `// SCAFFOLD(Mn): remove when ...`. Before deleting a public item, check every consumer. A type that admits a state the code calls impossible is split, not guarded with `unreachable!`.

**R15. Nothing is dropped.** Every part of a statement is kept in the owned AST; a part not analysed yet is `Unknown(NotChecked)`, owned by Chronicle or by the dialect that added the syntax, and counted, never an error, until it is (D2, D10).

**R16. No amplification.** Nothing Chronicle writes holds more than its inputs: built from the repository, nothing the repository lacks; fetched from a database, only what the defined properties ask for (D15, D31). Principals, privileges, ownership and policies are neither stored nor computed (D15). Statistics are aggregates, never values; minimum, maximum and histogram bounds only on explicit request and marked sensitive (D16). Sensitive property values are never committed (D33).

## Code style

- Table-driven code and exhaustive `match` over `if`/`else` ladders; small single-purpose functions with early returns.
- No `unsafe`; `///` docs on public items; `clippy` clean.
- Short SQL-local names (`Sql`, `SyntaxKind`), no redundant `Sql` prefixes.
- Grammar is organised by production family (`grammar/expr.rs`, `grammar/query.rs`, ...), each module documenting the productions it owns in EBNF.

## Testing

- Exact ordered tree snapshots for small inputs, not "contains a node of kind X".
- Generated inputs for invariants: lossless, ordered spans, progress.
- The facade's invariant tests run over every built-in dialect and lex with the dialect under test.
- Errors are tested by kind and span (R11).
- Dialects are tested with fixture files through `chronicle-dialect-testing`.
- The corpus is a baseline, the sqlparser-rs corpus a ratchet, and reference engines optional oracles (D86).
