# M20-10 Split the dialect layer: `chronicle-language`, the hook API in the parser, `Dialect` in authoring

Type: task
Status: resolved
Blocked by: chronicle-m20-base/09

## Goal

Put each part of a dialect with the layer that reads it (D90). `chronicle-dialect` holds language data every layer reads and grammar only the parser reads, and `Dialect` sits below the parser; that forced `HookEngine`, `hook::run` and `ErrorId` into the public API and lets the binder branch on which dialect it has. After this ticket no crate below `chronicle-authoring` names a dialect: each takes its part, and `Dialect` is assembled in authoring, the toolkit for defining a dialect (D21, D74). Behaviour does not change.

## Slice

A dialect is built with `chronicle_authoring::Dialect::builder("acme", acme_lexical()).extends(ansi::dialect())` (the whole `LexicalConfig`, since 22); the parser is called as `parse(source, &syntax)`; SQLite's `PRAGMA` hook compiles unchanged apart from its imports; a dialect built with no base has only what it registers, and one that registers no statement fails to build (D74).

## Touches

- `chronicle-lexer`: the lexer validates its own configuration. `LexicalConfig::check() -> Result<(), LexicalConfigError>` runs the two checks `chronicle-dialect/src/syntax.rs` runs today through lexer functions: each word prefix (`check_word_prefix`, today's `DialectError::InvalidWordPrefix`) and each string prefix (`StringPrefix::check`, today's `InvalidStringPrefix`, M20-26)
- `chronicle-language` (its crate map row exists, D27): the vocabulary (`Word`, `Keyword`, `KeywordClass`, `Name` with `name!`) and the keyword list (`build.rs`, `KEYWORDS.md`); `Words`, `NameRules` (`Fold`, `QuotedName`, name parts, quoted paths; `default_schema` until M21-03 removes it) and `TypeSpellings` as separate validated types (R5), each with its own error (today's `InvalidWord`, `ConflictingWord`, `InvalidNameParts`, and the type-spelling name and duplicate errors); `DialectLabel`. **No word fallback** (D82): `Words` holds only the words it is given, so `keywords::classify` and `NAME_RESERVED` are no longer defaults in `keyword_class` and `is_reserved_as_name`; they become ANSI's explicit word data (below)
- `chronicle-parser`: the grammar half of `chronicle-dialect` becomes `Syntax`, validated by the parser with its own `SyntaxError`:
  - moves in: `spec.rs`, `syntax.rs`, operator levels, set operators, `type_catalog.rs`'s grammar use, and `extension.rs` (`ParserExtension`, `ExtensionContext`, the same inversion as `HookEngine`, kept until 03 deletes the interpreter); from `names.rs` and `operator_form.rs`, `Form`, `Part`, `NodeName` with `node_name!`, `ClauseKey`, `LevelKey` and `AnsiLevel`; `Construct`, for the parser's errors
  - the hook API moves here and `ParserApi` wraps `&mut Parser`; `HookEngine`, `hook::run` and `ErrorId` are deleted
  - `Syntax` is built from the dialect's `Words`, `LexicalConfig`, `TypeSpellings` and `DialectLabel` and holds them (shared, not copied): dispatch and the reserved-word checks need the words, lexing needs the config, the `data_type` grammar needs the type spellings, and a parse names its dialect. So `parse(source, &syntax) -> Parse` takes nothing else, and `Dialect` hands the same `Words` to the layers above
  - building `Syntax` runs `LexicalConfig::check`, and `SyntaxError` flattens `LexicalConfigError`'s variants into its own (R3); it checks grammar against lexing itself: a token form's prefix that is not a declared word prefix (`UndeclaredWordPrefix`), an operator symbol neither in the common set nor declared (`UndeclaredSymbol`), and a word the dialect does not declare (`UndeclaredWord`)
  - `Parse` keeps its `Syntax`: it names kinds, `Parse::shape` re-lexes a token with the `LexicalConfig` the `Syntax` holds, and `Parse::dialect()` returns the `DialectLabel`, so tools can say which dialect produced a tree (D90)
  - `SCAFFOLD(M20-12)`: a `chronicle_parser::ansi` module holds every ANSI part 12 moves out: its lexing (`ansi/lexical.rs`), its words (the SQL:2023 keyword lists and the structural reserved list, D82), name rules, type spellings and grammar tables, with `ansi::syntax()` for the parser's tests and `added_constructs`; authoring re-exports its lexing as `ansi_lexical` for `chronicle_dialects::ansi`. Each scaffold item is marked `SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into chronicle-dialects` (R14). The crate map already lets the parser hold ANSI's grammar until 12
- `chronicle-authoring`: `Dialect` (name, language data, `Syntax`, a place for declarations), its one builder, and one `DialectError` that flattens each layer's errors into its own variants (R3: embed, not wrap): `LexicalConfigError` (through `SyntaxError`), `SyntaxError`, the three language errors, and its own:
  - `EmptyName`;
  - `QuotedPathForUndeclaredQuote`, since only the assembly sees name rules and lexing together;
  - `NoStatements`: a dialect that extends nothing and registers no statement has nothing to parse (D74).

  Also: `dialect.parse(..)`, `chronicle_authoring::parse(source, &dialect)`; re-exports of the hook traits and language data; and a `SCAFFOLD(M20-12)` builder step, `.ansi_grammar()`, that adds the parser's ANSI parts, called only by `chronicle_dialects::ansi`
- no default base: `chronicle-dialects` gets `ansi::dialect()`, built through authoring with `.ansi_grammar()`, and Postgres and Snowflake name it with `.extends(..)`; SQLite does too until 12 makes it register ANSI's constructs one by one (D74). A dialect with no base has none of ANSI's words, operator levels or statement forms. ANSI's query grammar (`SELECT`, `WITH`, `FROM`) stays hard-coded in the parser until 12, but it is not a registered statement, and with no ANSI words its keywords are not reserved: a dialect with no base parses no query, and one that registers nothing fails with `NoStatements`
- `chronicle-views` takes `&TypeSpellings`; `chronicle-ast` takes `&NameRules` and reads the label from the `Parse` for `NotCheckedReason::DialectSyntax` (`lower(&parse, &name_rules, file)`; `Lowering` comes with 07); `chronicle-catalog` and `chronicle-binder` take `&NameRules` (folding, name parts, quoting with the identifier quote characters, and `default_schema` until M21-03) and `&Words` (whether a suggested name needs quotes), never a dialect. Where a message names the dialect (`postgres allows at most 3 name parts`), they take a `DialectLabel` from `chronicle-language`, which implements `Display` and nothing else (no `PartialEq`, no `as_str`), so the name can be shown but not branched on (D21). The binder and catalog depend on `chronicle-language` for now, not on authoring: they read no declaration yet (see Comments)
- tests below authoring that parse SQL: views and ast tests become integration tests (`tests/*.rs`, each its own Bazel `rust_test`, D83) with a dev-dependency on `chronicle-dialects`, or build the parts they need; parser tests use `chronicle_parser::ansi::syntax()` until 12. The binder and catalog may use `chronicle-dialects` in their unit tests
- `chronicle-cli`, `chronicle`, `chronicle-benchmark`, `chronicle-dialect-testing`: use authoring's `Dialect`
- `chronicle-dialect` is deleted (R14); `BUILD.bazel` files mirror the new crate and dependencies (D83), including the `cargo_build_script` for the keyword list

## Notes

- Large but mechanical: do it in steps that each leave every test passing (language data out first, then the hook API into the parser, then the assembly in authoring), and verify after each.
- `BindingOptions` is not created here: M21-03 creates it in `chronicle-language` with its first option, the schemas an engine always searches (D50).
- `ParserApi` keeps the API 02 built (`at`, `eat`, `expect`, `wrap`, `node::<H>()`, `name_path`, `expected`); 11 adds the rest.
- **R13:** remove `#[non_exhaustive]` from the public enums `Expectation` (moved here), `Delimiter` and `RelatedKind` (`chronicle-parser/src/error.rs`), and delete the `_ =>` arms it forced in other crates. Structs keep it to force their constructors (R13, R5).
- Error messages stay as they are today: each flattened variant keeps its `Display` text.
- Verification covers the whole workspace, `chronicle-benchmark` included. A command that links its criterion bench needs `CC=/usr/bin/clang` where `CC` is Homebrew's clang (`alloca` builds with `-flto`); `bazel test //rust/crates/...` builds it with the pinned toolchain.

## Done when

Tests first (conventions.md).

- `chronicle-dialect`, `HookEngine`, `hook::run` and `ErrorId` no longer exist
- no crate below `chronicle-authoring`, and neither the binder nor the catalog, has `Dialect` in its non-test code; `chronicle-views`' normal dependencies are `chronicle-language`, `chronicle-syntax` and `chronicle-types` only (it reads type spellings without gaining the parser)
- `Words`, `NameRules` and `TypeSpellings` each have tests that build one without the others and reject invalid input with a typed error (R5); `LexicalConfig::check` rejects an invalid word prefix and an invalid string prefix, tested by variant
- a dialect with no `.extends` that registers one statement hook and the words it uses holds exactly those, and none of ANSI's words, operator levels or statement forms; the same dialect with `.extends(ansi::dialect())` has ANSI's too; a dialect with no `.extends` that registers no statement fails with `DialectError::NoStatements`
- `Parse::dialect()` shows the label of the dialect it was parsed with; `DialectLabel` cannot be compared (a `compile_fail` doc test)
- the binder's and catalog's messages still name the dialect, through `DialectLabel`, tested by message
- an error from the parser's validation (a duplicate hook), one from the lexer's (an invalid word prefix) and one from authoring come out as variants of the one `DialectError`, tested by variant
- the conformance harness, corpus results and every other test are unchanged
- no public enum in the workspace is `#[non_exhaustive]` (R13)

## Out of scope

- new places for hooks (11); moving ANSI's grammar and the scaffold `ansi` module out of the parser (12); lowering hooks and `Lowering` (07); declarations' content (07, 21, M23, M24); the binder's and catalog's dependency on authoring (when they first read a declaration)

## Docs

- design.md crate map rows (lexer, language, parser, authoring), statuses, the dependency diagram and "Where the code is today"; GLOSSARY.md where a term's crate is named; `chronicle-lexer/LEXING.md` (who validates the lexical configuration, and `Dialect::builder`'s crate)
- README.md documents table (`KEYWORDS.md` path); conventions.md (`build.rs` path, R5's example types)
- roadmap.md M20 state and the verification counts, re-run

## Comments

- 18 December 2026: R13 is clarified and the three `#[non_exhaustive]` enums are added here, since `Expectation` moves in this ticket.
- 21 December 2026: checked against the code after 22 to 26. Rulings:
  - ANSI's parts sit in a `SCAFFOLD(M20-12)` `chronicle_parser::ansi` module, with `.ansi_grammar()` in authoring, until 12;
  - the lexer validates its own configuration (`LexicalConfigError`); `UndeclaredWordPrefix` and `UndeclaredSymbol` are the parser's, because they compare grammar with lexing, and `QuotedPathForUndeclaredQuote` is authoring's;
  - `Parse` carries the `DialectLabel`, so `lower` needs no label argument;
  - D74 now says a dialect that extends nothing must register a statement (`NoStatements`), and the word fallbacks go here rather than in 12;
  - the binder and catalog depend on `chronicle-language` until they read declarations, and the crate map develops as lexing, parsing and authoring settle;
  - `extension.rs` and the split of `names.rs` and `operator_form.rs`, missing before, are listed.

## Answer

Built 21 December 2026; awaiting review. Verified with `cargo test --locked` (595 tests in 43 binaries), `cargo clippy --locked --all-targets -- -D warnings`, `cargo doc --locked --no-deps` and `bazel test //rust/crates/...` (30 targets). Rulings and choices made while building:

- `Syntax` holds `TypeSpellings` too (D90 amended), since the parser's `data_type` grammar reads them; `Dialect` hands the same value to the layers above.
- `Parse` has no public `&Syntax` accessor: `Parse::syntax()` stays the tree root, and a narrow `Parse::added_constructs()` sits beside the free `added_constructs(&Syntax)`.
- `ParserApi` is lent the parser itself for the length of a construct (it holds the `Parser`, moved out and back), because a `&mut Parser<'a>` cannot be narrowed to the one lifetime a hook's signature names; `Reported` carries the boxed `ParseError`.
- The views and AST tests build the parts they need from the parser's scaffold `ansi` module rather than becoming integration tests; the binder and catalog tests use `chronicle-dialects`.
- R13: removing `#[non_exhaustive]` from `Expectation`, `Delimiter` and `RelatedKind` left no `_ =>` arm to delete; no crate outside the parser matched them with a wildcard.
- Open, out of scope: a dialect with no base cannot add an operator level, since every placement is relative to an existing level.
- Review (`.scratch/chronicle-reviews/2026-12-21-docs/m20-10-panel/judge.md`), 21 December 2026: J1 to J6 and J8 to J14 are applied. J1 restored six parser messages and the code `chronicle::dialect::hook_made_no_progress` that the build had reworded, now pinned by tests; `DialectError`'s text is pinned to each source error's; `Syntax` equality ignores the label; `DialectBuilder::extends` takes `&Dialect`. J7, J8's remainder and J16 are in 12, J15 in 07.
