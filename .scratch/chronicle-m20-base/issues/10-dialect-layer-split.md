# M20-10 Split the dialect layer: `chronicle-language`, the hook API in the parser, `Dialect` in authoring

Type: task
Status: open
Blocked by: chronicle-m20-base/09

## Goal

Put each part of a dialect with the layer that reads it (D90). `chronicle-dialect` holds language data every layer reads and grammar only the parser reads, and `Dialect` sits below the parser; that forced `HookEngine`, `hook::run` and `ErrorId` into the public API and lets the binder branch on which dialect it has. After this ticket no crate below `chronicle-authoring` names a dialect: each takes its part, and `Dialect` is assembled in authoring, the toolkit for defining a dialect (D21, D74). Behaviour does not change.

## Slice

A dialect is built with `chronicle_authoring::Dialect::builder("acme", acme_lexical()).extends(ansi::dialect())` (the whole `LexicalConfig`, since 22); the parser is called as `parse(source, &syntax)`; SQLite's `PRAGMA` hook compiles unchanged apart from its imports; a dialect built with no base has none of ANSI's parts.

## Touches

- `chronicle-language` (its crate map row exists, D27): the vocabulary (`Word`, `Keyword`, `Name`) and the keyword list (`build.rs`, `KEYWORDS.md`); `Words`, `NameRules` (folding, quoting, name parts; `default_schema` until M21-03 removes it) and `TypeSpellings` as separate validated types (R5)
- `chronicle-parser`: the grammar half of `chronicle-dialect` (`spec.rs`, `syntax.rs`, operator levels, set operators, extensions) becomes `Syntax`, validated by the parser with its own error type; the hook API moves here and `ParserApi` wraps `&mut Parser`; `HookEngine`, `hook::run` and `ErrorId` are deleted; `parse(source, &syntax) -> Parse`, and `Parse` keeps its `Syntax` to name kinds. `Syntax` is built from the dialect's `Words` and `LexicalConfig` and holds both (shared, not copied), because dispatch and the reserved-word checks need the words and lexing needs the config; so `parse` takes nothing else, and `Dialect` hands the same `Words` to the layers above
- `chronicle-authoring`: `Dialect` (name, language data, `Syntax`, a place for declarations), its one builder, and one `DialectError` that flattens each layer's errors into its own variants (R3: embed, not wrap); `dialect.parse(..)`, `chronicle_authoring::parse(source, &dialect)`; re-exports of the hook traits and language data
- no default base: `chronicle-dialects` gets `ansi::dialect()`, built through authoring, and Postgres and Snowflake name it with `.extends(..)`; SQLite does too until 12 makes it register ANSI's constructs one by one (D74); a dialect with no base has none of ANSI's words, operator levels or statement forms. ANSI's query grammar (`SELECT`, `WITH`, `FROM`) itself stays hard-coded in the parser until 12, so a dialect with no base still parses a query until then
- `chronicle-views` takes `&TypeSpellings`; `chronicle-ast` takes `&NameRules` (`lower(&parse, &name_rules)`; `Lowering` comes with 07); `chronicle-catalog` and `chronicle-binder` take `&NameRules` (folding, name parts, quoting with the identifier quote characters, and `default_schema` until M21-03) and `&Words` (whether a suggested name needs quotes), never a dialect. Where a message names the dialect (`postgres allows at most 3 name parts`), they take a `DialectLabel` from `chronicle-language` that implements `Display` and nothing else (no `PartialEq`, no `as_str`), so the name can be shown but not branched on (D21)
- tests below authoring that parse SQL: views and ast tests become integration tests (`tests/*.rs`, each its own Bazel `rust_test`, D83) with a dev-dependency on `chronicle-dialects`, or build the parts they need; parser tests use the parser's own syntax value until 12. The binder and catalog sit above authoring (D90), so they depend on it and their unit tests may use `chronicle-dialects` directly
- `chronicle-cli`, `chronicle`, `chronicle-benchmark`, `chronicle-dialect-testing`: use authoring's `Dialect`
- `chronicle-dialect` is deleted (R14); `BUILD.bazel` files mirror the new crate and dependencies (D83)

## Notes

- Large but mechanical: do it in steps that each leave every test passing (language data out first, then the hook API into the parser, then the assembly in authoring), and verify after each.
- `BindingOptions` is not created here: M21-03 creates it in `chronicle-language` with its first option, the schemas an engine always searches (D50).
- `ParserApi` keeps the API 02 built (`at`, `eat`, `expect`, `wrap`, `node::<H>()`, `name_path`, `expected`); 11 adds the rest.
- **R13:** remove `#[non_exhaustive]` from the public enums `Expectation` (moved here), `Delimiter` and `RelatedKind` (`chronicle-parser/src/error.rs`), and delete the `_ =>` arms it forced in other crates. Structs keep it to force their constructors (R13, R5)

## Done when

Tests first (conventions.md).

- `chronicle-dialect`, `HookEngine`, `hook::run` and `ErrorId` no longer exist
- no crate below `chronicle-authoring`, and neither the binder nor the catalog, has `Dialect` in its non-test code; `chronicle-views`' normal dependencies are `chronicle-language`, `chronicle-syntax` and `chronicle-types` only (it reads type spellings without gaining the parser)
- `Words`, `NameRules` and `TypeSpellings` each have tests that build one without the others and reject invalid input with a typed error (R5)
- a test builds a dialect with no `.extends` and shows its parts hold none of ANSI's words, operator levels or statement forms; the same dialect with `.extends(ansi::dialect())` has them (that it then parses no query is 12's check)
- the binder's and catalog's messages still name the dialect, through `DialectLabel`, tested by message
- an error from the parser's validation (a duplicate hook) and one from authoring come out as variants of the one `DialectError`, tested by variant
- the conformance harness, corpus results and every other test are unchanged
- no public enum in the workspace is `#[non_exhaustive]` (R13)

## Out of scope

- new places for hooks (11); moving ANSI's grammar out of the parser (12); lowering hooks and `Lowering` (07); declarations' content (07, 21, M23, M24)

## Docs

- design.md crate map statuses, the dependency diagram and "Where the code is today"; GLOSSARY.md if a term moved
- README.md documents table (`KEYWORDS.md` path); conventions.md (`build.rs` path)

## Comments

- 18 December 2026: R13 is clarified and the three `#[non_exhaustive]` enums are added here, since `Expectation` moves in this ticket.
