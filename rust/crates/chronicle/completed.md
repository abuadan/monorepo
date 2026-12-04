# Chronicle completed checkpoint

Checkpoint updated 27 November 2026. This file records implemented work and settled decisions verified against the source. Open work is listed separately in plan.md.

## Purpose and product direction

Chronicle is a clean-slate Rust SQL frontend and future SQL project analyzer under rust/crates. Parsing produces a lossless Rowan CST with source spans; later semantic/project structures are derived from that CST for planning, execution integration, dependency validation, column lineage, formatting, linting, and LSP support. The CST is not a persistence or interchange requirement.

The intended project-level outcome is to detect when an upstream output column is dropped or renamed while downstream SQL still refers to it. Analysis must preserve source identity/spans and report partial or unresolved results when dynamic SQL, ambiguous stars, dialect semantics, or missing metadata prevent a sound answer.

## Settled design decisions

- Parsing is CST-first using Rowan and a handwritten recursive-descent grammar with Rust-analyzer-style event streaming. Semantic structures can be added later without replacing the CST.
- The caller selects the dialect. The raw scanner does not own dialect policy; lexical classification and grammar extension are separate boundaries.
- Preserve whitespace, comments, token spelling, and byte spans. Chronicle spans are half-open UTF-8 byte ranges. Borrow token text from the source.
- Keep raw lexer categories independent of Rowan SyntaxKind. Use generic operator tokens while retaining their exact spelling.
- Use concise SQL-local names: Rowan language marker Sql, syntax inventory SyntaxKind. Do not add redundant Sql prefixes.
- Do not treat the prototype SyntaxKind inventory or grammar as complete SQL or as proof of SQL-standard conformance.
- Keep CLI rendering outside the parser error model. Miette carries structured diagnostic facts; the caller attaches a named source and renders the report.
- Do not make all upstream corpus examples pass as a goal. The corpus has only id and sql; unsupported cases remain useful baseline data, not parity failures.

## Implemented crates and structure

- chronicle-lexer exposes a two-stage API: `Scanner` emits raw `RawToken` extents (`RawKind`, UTF-8 byte length, error facts), and `Lexer` classifies candidate slices into `Token` values with `TokenKind`, borrowed text, absolute byte spans, and error facts. The shared cursor and scanner functions remain internal.
- chronicle-parser owns Dialect configuration and keyword interpretation, LexerSource, TokenSource, parser events, recursive-descent grammar, parser errors, and the Rowan tree-sink boundary.
- chronicle-syntax owns the Rowan Language implementation, SyntaxKind, and syntax tree aliases.
- chronicle is the facade and CLI. chronicle-benchmark contains SQL corpus fixtures, reporting, tests, and Criterion benchmarks.
- Parser modules are divided by meaningful productions: grammar.rs has parser state/root setup/helpers; grammar/query.rs handles query-level structure; grammar/select.rs handles SELECT productions.
- Query module documentation explains the SQL query-expression concept, Chronicle's smaller query grammar, and the distinction between query expressions and general SQL statements.
- `chronicle-syntax::Sql::kind_from_raw` uses an explicit match for all current `SyntaxKind` discriminants and panics on unknown raw values; it no longer uses `transmute`.
- BUILD.bazel files now define library/test targets for chronicle-syntax, chronicle-lexer, chronicle-parser, and chronicle; chronicle also defines library and binary targets. `chronicle-benchmark` has a BUILD file. Bazel execution/coverage is not recorded as verified here.

## Lexer, token, span, and CST work

- Raw scanning emits extent/kind/length/error facts without dialect or absolute-source concerns. Lexer classification attaches borrowed source text and absolute half-open byte spans without changing the extent. Parser `LexerSource` handles dialect overlays and maps token error facts to span-bearing diagnostics.
- Parser-facing TokenSource defines current/bump, keyword and identifier checks, and SyntaxKind mapping. Parser methods can also consume a caller-provided TokenSource.
- Parser events retain token spans and feed a separate TreeSink. RowanSink builds the Rowan CST; Rowan derives TextRange from the emitted token widths.
- Initial longest-match operator inventory: +, -, /, %, ^, =, <, <=, <>, >, >=, !=, ||, and ::. This is not a complete SQL/dialect operator inventory.
- The current parser supports a small SELECT slice, optional FROM, simple select items, a demonstration QUALIFY clause and Snowflake @stage token, WITH/CTEs, parenthesized/derived queries, and flat UNION/INTERSECT/EXCEPT sequences with optional ALL or DISTINCT.
- The root parser entry is explicitly named parse_query_statement. It accepts WITH, SELECT, or a parenthesized query; CREATE, ALTER, UPDATE, and other statement families are not implemented. A semicolon is accepted only at the top-level query statement, not inside nested queries.
- The current query-expression CST preserves set-operation order but does not model standard set-operator precedence or associativity. Expressions, joins, and expression subqueries are not implemented.
- `Parser::is_name` no longer rejects every item from the generated keyword enum; it currently uses a clause-reserved check plus quoted identifiers. This is an initial grammar-position distinction only, not a complete or dialect-configurable reserved/non-reserved/contextual keyword model.
- `parse_with_recovery` and `parse_events_with_recovery` return a partial CST/event stream plus a vector of errors. On the first parser failure, current recovery consumes the remaining input under one `SyntaxKind::Error` node; it does not yet resynchronize to report later independent syntax errors.
- The shared raw scanner recognizes scientific notation numbers, Unicode alphabetic identifier starts and alphanumeric continuations, backtick-quoted identifiers, and bracket-quoted identifiers with doubled closing brackets. These quote forms are currently unconditional, and dialect-specific backslash escaping is not implemented.
- The scanner/classifier split is explicit and documented in `chronicle-lexer/LEXING.md`: scanner extent selection, context-free lexer classification, and parser grammar acceptance are separate responsibilities. The current lexical rules remain provisional rather than proven SQL conformance. Tests cover `1eg3`, `1e3`, `1e+`, `12.5x`, `$ign`, dollar-delimited forms, quoted identifiers, and an unterminated quote. Selecting an authoritative SQL lexical reference and validating boundaries/classification remain open; see plan.md.
- Parser phrases such as `NOT LIKE` remain a parser concern and are not merged into a lexical candidate. Raw scanner unit tests assert candidate kind and full length separately from lexer classification tests.
- The rustc_lexer comparison established only a design lesson: rustc_lexer emits token kinds, lengths, and validity facts, while rustc's parser can use an expected-identifier context and numeric-literal suffix metadata to diagnose/recover from `let 12d`. Rust's literal suffix behavior is Rust-specific and is not adopted as a Chronicle SQL rule.

## SQL reserved-word baseline and LakeSail investigation

- data/keywords.txt contains 376 reserved-word spellings attributed to ISO/IEC 9075-2:2023 clause 5.2, valid from SQL:2023. This is the reserved-word set, not every contextual/non-reserved grammar word.
- The list was transcribed from Modern SQL's SQL:2023 page, not extracted from ISO's copyrighted full standard text. The updater scripts/update_keywords.py discovers the latest SQL year on Modern SQL's standards index and refreshes the checked-in data file. Review generated diffs against the applicable standard/corrigenda; the updater is not an official ISO source.
- ISO/IEC 9075-2:2023 remains the base edition as of this checkpoint. Technical Corrigendum 1:2026 was checked; its clause 5.2 change concerns truncating whitespace and does not change the reserved-word list.
- build.rs reads data/keywords.txt and emits for_all_keywords! into OUT_DIR. src/keywords.rs invokes that generated callback macro to define public Keyword enum values, spelling access, and case-insensitive lookup. The dialect's additional_keywords overlay remains separate.
- LakeSail's current sail-sql-parser uses a similar data-file/build-script/macro pattern: build.rs reads data/keywords.txt and generates for_all_keywords! and keyword_map!; token.rs uses callbacks to define Keyword and its lookup map. Chronicle uses the enum-generating callback and a sorted lookup table.
- LakeSail's 2025 parser article describes the TreeParser procedural macro and per-keyword grammar types; it does not describe the keyword-enum generator. The source code, rather than an assumption based on the article, was inspected.

## Grammar and statement distinctions

Chronicle's implemented query subset is:

    query_statement     = query [";"]
    query               = [with_clause] query_expression
    with_clause         = "WITH" ["RECURSIVE"] cte ("," cte)*
    cte                 = name "AS" "(" query ")"
    query_expression    = query_primary (set_operator ["ALL" | "DISTINCT"] query_primary)*
    query_primary       = select_statement | parenthesized_query
    parenthesized_query = "(" query ")"
    set_operator        = "UNION" | "INTERSECT" | "EXCEPT"

This is a limited Chronicle grammar, not the complete SQL-standard query grammar. CREATE, ALTER, UPDATE, and similar commands are SQL statements but not query operands. A future general statement dispatcher should route among query, DDL, and data-change productions.

## Diagnostics and CLI

- Parse and lexer errors carry byte spans, expected/found details where applicable, stable labels, and optional help; ParseError implements Miette Diagnostic.
- The chronicle facade renders named-source reports. Existing coverage includes unexpected tokens, missing-at-EOF, invalid characters, unterminated strings/comments, and Unicode prefixes before errors.
- The command-line binary accepts --query for raw SQL and --compile for a file or recursive directory scan, with --dialect for standard or the current Snowflake POC. It prints CST output on success and source-labelled diagnostics on failure.
- Directory mode currently parses files independently. It is not project dependency or lineage validation.

## Lexical facts and grammar acceptance

- Replaced Chronicle's custom `Span { start: usize, end: usize }` with Rowan `TextRange` and Rowan `TextSize` for token starts/ends and parser EOF positions. Source slicing and Miette offsets explicitly convert to `usize`; offsets are byte-based, including for non-ASCII SQL.
- Replaced the lexer candidate classifier's `(TokenKind, Option<LexErrorKind>)` return with `TokenClassification::{Token, TokenWithError}` and made that enum the token's stored classification. `Token::kind()` and `Token::error()` expose the two facts without representing an error state as an optional tuple. Raw scanner helper tuples are unchanged because the raw scanner reports a distinct raw kind plus optional scanning error.
- Focused verification after the Rowan span and classification change: `cargo test -p chronicle-lexer -p chronicle-parser -p chronicle` passed (11 lexer, 14 parser, 8 facade/CLI tests; doc-test suites empty). Rowan's `TextSize` has a `u32` range; oversized source offsets currently fail explicitly during conversion and need a boundary policy/test.

- Word-like fallback classification, provisional unquoted-name shape, and grammar-position acceptance are separate. `chronicle_lexer::Token::has_unquoted_name_shape` reports the current name shape without changing token text or span. `TokenSource::is_identifier` uses that shape; parser `is_name` combines it with the current clause-reserved policy and still accepts quoted identifiers.
- The current shape is intentionally provisional: Unicode alphabetic/underscore start, Unicode alphanumeric/underscore/dollar continuation. It is not asserted to match any selected ISO SQL edition or every dialect.
- Regression coverage verifies that `1eg3` and `1e+` remain whole `Word` candidates yet are rejected as unquoted SELECT names; ordinary and Unicode words remain name-shaped, while `$ign` remains scanner-preserved but is not treated as an unquoted name by this provisional rule.
- Diagnostic design follows the useful architectural lesson from rustc: retain lexical facts and exact source extents, then let parser expectations/context produce diagnostics. Rust-specific numeric suffix inference is not imported into SQL.
- The test plan is layered across raw scanner extents/progress, lexer classification and spans, parser acceptance/diagnostics, generated or property-based invariants, and optional differential checks. External engines are supplementary test evidence, not required to know whether Chronicle's own grammar accepted a construct.
- Focused verification after this boundary change: `cargo test --manifest-path rust/Cargo.toml -p chronicle-lexer -p chronicle-parser -p chronicle --offline` passed (11 lexer, 14 parser, 8 facade/CLI tests; doc tests empty).

## Corpus and benchmark

- chronicle-benchmark uses corpus entries containing only id and sql, separated into dialect files.
- Smoke tests cover only a small supported set. corpus_report is informational and lists accept/reject outcomes; it is not a parity test. Criterion benchmarks cover configured lexer and currently accepted parse cases.
- A previously recorded corpus report was 7/29 accepted standard examples and 1/1 Snowflake POC example, with 22 standard examples rejected. This report predates the SQL reserved-word integration in this checkpoint and should be rerun before quoting as current.
- Lexer tests cover scientific notation, backtick/bracket/Unicode identifiers, malformed multi-dot numbers, longest-match operators, malformed token error facts, and byte-preserving reconstruction on representative input.
- After candidate-boundary changes, focused verification passed: `cargo test --manifest-path rust/Cargo.toml -p chronicle-lexer -p chronicle-parser -p chronicle --offline` (10 lexer tests, 13 parser tests, 8 facade/CLI tests, plus empty doc-test suites). `git diff --check` passed for the edited files. Workspace-wide formatting check reported a pre-existing formatting diff in `rust/tests/upstream_starter_corpus.rs`; edited lexer files were formatted directly.

## Verification recorded for this checkpoint

- cargo test -p chronicle-parser --offline: 11 passed, 0 failed; doc tests had 0 tests.
- cargo check -p chronicle -p chronicle-parser -p chronicle-benchmark --offline: passed.
- Python AST parsing of scripts/update_keywords.py: passed.
- Checked-in keyword data audit: 376 entries, sorted and unique.
- git diff --check: passed.
- These focused checks do not indicate full SQL support or a workspace-wide test run.

## M0 safety checkpoint (4 December 2026)

Implemented on branch `chronicle-m0-safety` (uncommitted when written). Design and rationale: W1, W2, W16 and W19 group A in [plan-implementation.md](plan-implementation.md).

- **Lexer panic fixed.** Words starting with a non-ASCII letter (`élan`) no longer panic in classification; `is_dollar_quoted` is replaced by `dollar_delimiter`, which requires a leading `$`, so `ab$ab$` is a `Word`, not a string.
- **New lexical error.** An unterminated dollar-quoted string now carries `LexErrorKind::UnterminatedDollarString` (previously it had no error fact).
- **No bytes lost in recovery.** A token with a lexical error (and an unrecognised dialect punctuation token) now stays in the CST as a `SyntaxKind::Error` token. Previously `LexerSource` consumed it without emitting it, so `SELECT 'oops` produced a tree containing only `SELECT `. `LexerSource` no longer fails; errors travel on the token and `Parser::peek` reports each once.
- **Source size is a type.** `SourceText` (in `chronicle-lexer`) proves a source fits Rowan's `u32` offsets. `Lexer::new` and `LexerSource::new` take it, so the lexer no longer panics on oversized input. A source over `SourceText::MAX_LEN` yields an empty `Root` plus one error from `parse_with_recovery`.
- **Error traits.** `LexErrorKind`, `LexError` and `SourceTooLarge` implement `Display`; `LexError` and `SourceTooLarge` implement `std::error::Error`. Error types are asserted `Send + Sync + 'static`.
- **Invariant tests.** `chronicle/tests/invariants.rs` enumerates every concatenation of up to 3 atoms (about 40,000 inputs, both dialects) and checks that the lexer is lossless, ordered and always makes progress, that `parse_with_recovery` is lossless and agrees with `parse`, and that every error span is in bounds, on character boundaries and on token edges. `CHRONICLE_INVARIANT_DEPTH=4` runs about 1.3 million inputs per check. Both depths pass.
- **Deleted:** `green_tree`, `parse_events_with_source`, the fail-fast `Parser::parse` driver (`parse_events` now takes the first error from the recovery driver), `Parser::bump_as_current`, `chronicle_syntax::to_raw` (use `Sql::kind_to_raw`; `chronicle-syntax` re-exports `Language`), the duplicate `TextRange`/`TextSize` re-exports from `chronicle-syntax`, the duplicated parenthesised-body code in `parse_cte`, and a silently discarded `Result` in `bump_as`.
- **Lints added** to `chronicle-lexer`, `chronicle-parser`, `chronicle-syntax` and `chronicle`: `#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]`, with reasoned `#[allow]`s at the four remaining invariant `expect`s.
- **Docs fixed:** the `chronicle-parser` README no longer claims recovery is unimplemented; `LEXING.md` records the dollar-quote and `SourceText` rules.

**Verification.** `cargo test --offline --no-fail-fast` over the five `chronicle-*` crates: 49 passed, 0 failed (lexer 17, parser 16, chronicle 6 + 2 + 3 invariant tests, benchmark 3). `cargo build --all-targets` has no warnings. `rustfmt --check --edition 2024` is clean on the edited Rust files. The full repository workspace was not used, because it includes unrelated crates with a git dependency that was not available offline. The runs used a scratch workspace outside the repository containing only symlinks to the five chronicle crates, with the repository's lockfile versions.

**Not verified:** `cargo clippy` (the installed clippy is for Rust 1.79 and cannot build the dependencies, so the new lint attributes were not run); Bazel (never run, by decision), including the hand edit adding `@crates//:serde_json` to the `chronicle-benchmark` library target.

**Deferred from M0:** the full W1c redesign (infallible `peek`, no `Result` on helpers) moves to W3; `parse_text` moves to W11; W19 A8 became a W10 feature (leading-dot numbers), A9 is superseded by B1, and A10 waits for W8a.

## M1 foundations checkpoint (4 December 2026)

Branch `chronicle-roadmap`, one commit per item. Design: W18 and W3 in [plan-implementation.md](plan-implementation.md).

- **W18 (parser layout).** `chronicle-parser/src/lib.rs` is split into `dialect`, `error`, `event`, `sink`, `tests`, `token_source` modules (move-only); the `Parser` machinery moved from `grammar.rs` into `parser.rs`; `query.rs` productions are free functions like `select.rs`.
- **W3 (trivia in the sink).** `Input` lexes the whole source once, applies dialect punctuation rules, and exposes only significant tokens. The grammar no longer handles whitespace or comments: `bump_trivia` and its 27 call sites are gone, and `peek`, `at_keyword` and `at_kind` return plain values. Events carry only a kind; the sink places trivia once. Trivia before a node belongs to the parent, a node never ends in trivia, and leading and trailing trivia belong to the root.
- **CST change.** Whitespace between `SELECT` and the first item is now a child of `SelectCore` before `SelectList`, not the first child of `SelectList`. The three snapshot tests were updated deliberately.
- **Lexer.** `Lexer` and `Scanner` implement `Iterator` and `FusedIterator`.
- **Errors.** A token with a lexical error stays significant (even an unterminated comment). When the grammar fails on such a token, the lexical error is reported, once, with the token's full extent. Recovery no longer creates an empty `Error` node when nothing remains.
- **Deleted:** `TokenSource`, `LexerSource`, `bump_trivia`, `Parser`'s lookahead/`eof` state and generic parameter, `consume_remaining_as_error`'s method form, the lifetime on `Event`.
- **Tests added:** trivia never at node edges, leading/trailing trivia belong to the root, no empty `Error` node, each lexical error reported exactly once, `Lexer`/`Scanner` fused.

**Verification.** `cargo test --offline --no-fail-fast` over the five `chronicle-*` crates: 102 passed, 0 failed after the dialect builder (including the generator sweeps at the default depth). `cargo build --all-targets` has no warnings. `rustfmt --check --edition 2024` is clean on edited files. Same scratch workspace as M0.

**Not verified:** `cargo clippy`; Bazel (never run, by decision), so the `chronicle-benchmark` and any new-module BUILD wiring is untested.

- **W4 (part).** A name is always an `Identifier` or `QuotedIdentifier` token, even when its spelling is on the SQL reserved list (`SELECT date FROM value`); `Keyword` appears only for tokens parsed as keywords. The reserved-as-name list moved from the parser into `dialect.rs` (`STRUCTURAL`) and a dialect adds its own keywords, so `SELECT qualify FROM t` is accepted under STANDARD and rejected under SNOWFLAKE_POC; `is_clause_reserved` is deleted. `Keyword` implements `FromStr` (error `UnknownKeyword`), `Display`, `AsRef<str>` and has `iter()`. `KeywordClass`/`classify` with `data/non_reserved.txt` (330 words; PostgreSQL docs SQL:2023 column unioned with the SQL:2016 grammar, unverified against ISO; see `KEYWORDS.md`). Open: the quote-it hint (W5), the W9a word table.

- **W5 step 1 (typed errors).** `ParseError` is now a typed `ParseErrorKind` plus a span and an optional `Help`; fields are private and read through `kind()`, `span()`, `expected()`, `found()`, `help()` and `code()`. Expectations are an enum (`Expectation`, `NamePosition`), so `expect_keyword` takes a `Keyword` and the message says "expected keyword `AS`". `FoundToken` never stores literal contents (strings, numbers, quoted identifiers). Spans come from constructors, and a missing-syntax error is zero-width right after the last significant token, not after trailing trivia. A reserved word where a name is needed is `ReservedWordAsName` with the hint "quote it as \"SELECT\"". Codes are per kind (`chronicle::parse::unexpected_token`, `chronicle::lex::unterminated_string`, ...) and appear in the miette diagnostic. `From<LexError>` and `From<SourceTooLarge>` replace `ParseError::lexical` and `source_too_large`. Open: `ParseErrors` (many errors as one value), `UnclosedDelimiter`.

- **W5 step 2 (many errors, delimiters).** `parse` and `parse_events` return `ParseErrors`, a never-empty error value with `first()`, `iter()`, by-value and by-reference `IntoIterator`, `TryFrom<Vec<ParseError>>` (error `EmptyErrorList`) and `Display` "{first} (and N more)". `Parser::delimited` parses `( ... )`: input ending early is `UnclosedDelimiter` with the opening `(` as a related span (`related_spans()`, a secondary miette label); a stray token is an unexpected-token error that still points at the `(`. New code `chronicle::parse::unclosed_delimiter`. The CLI renders every error (`render_parse_errors`). **Rendering fix found on the way:** miette draws nothing for a zero-width label, so every end-of-input diagnostic had no caret. A zero-width error keeps its exact position as the primary label (so the reported location is unchanged) and a second label underlines the last token before the gap.

- **W11 step 1 (`chronicle-source`).** New crate with `FileId`, `Span`, `LineIndex`, `SourceMap`. `LineIndex::new` takes a `SourceText`, so it cannot fail or overflow; `line_col` (UTF-8 byte column), `to_utf16` and `offset` (LSP UTF-16 columns) are total and never panic. A line ends at `\n`, `\r\n` is one terminator, a lone `\r` is not. Tests: both line endings, empty text and offsets past the end, multi-byte and astral characters, the middle of a surrogate pair, and a round trip of every character boundary of a mixed string. Three mutations of the logic were each caught by the tests. It depends only on `chronicle-lexer` (for `TextSize`, `TextRange`, `SourceText`), so no new external dependency. Added to `default-members` in `rust/cargo.toml` and given a Bazel target (hand written, untested).

- **W11 step 2 (`Parse`).** `parse_with_recovery` returns `Parse`, which stores the immutable `GreenNode` (private fields), so it is `Send + Sync` (compile-time assertion plus a test that moves one to another thread). `syntax()` rebuilds a navigable tree with a reference-count increment; `errors()`, `into_result()` and `IntoIterator for &Parse` expose the diagnostics. `ParseOutput` and its public fields are deleted. The facade re-exports the `chronicle-source` types and adds `render_short`, one `file:line:col: code: message` line per error with positions from a `LineIndex` (UTF-8 byte columns, one-based). **Repository follow-up:** `rust/Cargo.lock` has not been regenerated for the new crate (the scratch workspace was used); the next `cargo` run in the real workspace will add `chronicle-source`, and any Bazel crate-universe lock needs the same.

- **W18 step 4 (layout).** `from.rs` is split out of `select.rs` (move only, plus the `FROM` call now goes through `super::from`). Each grammar module documents its productions in EBNF at the top of the file, and `grammar.rs` carries the node-kind ownership table. `NODE_KIND_OWNERS` expresses it in code and a test compares it with the node kinds actually emitted by fixtures covering every production, a dialect clause and recovery; a deliberate removal of one entry was caught. The new modules the plan lists (`expr`, `name`, `statement`, `ddl`) are not created yet: each arrives with the work that fills it (W6 to W8).

**M1 is complete** (W18, W3, W4 in part, W5, W11). W4 leaves the per-dialect word table to W9a and `KeywordClass` is not yet used for name acceptance.

## W9a step 1: open `SyntaxKind` (4 December 2026)

- `SyntaxKind` in `chronicle-syntax` is a `u16` newtype instead of a closed enum. `Sql::kind_from_raw` is total, so an unknown kind can no longer panic (it was an R4 break). Core kinds are associated constants with their old spelling (`SyntaxKind::Root`), generated by one macro that fixes each constant, number and name together, so no call site or pattern changed. Numbers `0..=32` are unchanged; dialect kinds are allocated at or above `CORE_END` (1024) with `SyntaxKind::from_raw`. `Debug` prints a core name or `Ext(n)`, so the existing snapshot tests are unchanged.
- Tests: core numbers, names and order; total round trip of raw kinds including `u16::MAX`; core/non-core marking; a dialect kind surviving a round trip through a real Rowan tree; kinds used in `match` patterns.
- Decision recorded: CamelCase constants (with a scoped `allow`) rather than renaming about 100 call sites to `UPPER_CASE`. Revisit if the convention matters more than the churn.
- **Still to do for W9a:** the `KindRegistry` (names for dialect kinds, allocated per dialect), the `chronicle-dialect` crate, `KeywordClass` in the word table, and the builder.

## W9a steps 2 and 3: `chronicle-dialect` and `Dialect` as data (4 December 2026)

- **New crate `chronicle-dialect`** (what a dialect author depends on; it does not depend on the parser). The keyword baseline (build script, `keywords.txt`, `non_reserved.txt`, updater script, `KEYWORDS.md`, `keywords` module) moved into it with `git mv`; the parser re-exports `keywords`.
- **`Dialect` is data.** `Dialect(Arc<..>)` is cheap to clone and `Send + Sync` (no `Box::leak`). `Dialect::builder(name)` takes `extends`, `reserve`, `non_reserved`, `unreserve` and `parameter_prefix`, and `build()` returns `Result<Dialect, DialectError>`: an empty name, an invalid word spelling, a word listed twice across the three lists and a bad prefix are all rejected with a message naming the problem. Lookups are ASCII case-insensitive and allocation-free. `keyword_class(word)` and `is_reserved_as_name(word)` replace the old `additional_keywords` slice and the hardcoded name list. `FromStr` (case-insensitive), `Display`, `Default` and `UnknownDialect` ("unknown dialect `oracle`; expected one of: standard, snowflake-poc") give one parsing path for the CLI.
- **Built-ins use the public builder.** `Dialect::standard()` and `Dialect::snowflake_poc()` (the latter is `standard` extended with `reserve(["QUALIFY"])` and `parameter_prefix("@")`), so the built-ins are the worked examples.
- **Parser.** `Input` holds a `Dialect` and asks it for keyword class, name reservation and word prefixes; the parser has no dialect list of its own. `parse`, `parse_with_recovery` and `parse_events` take `&Dialect`. A test shows a dialect built at runtime changes what parses: `unreserve(["set"])` makes `SELECT set FROM t` valid, `reserve(["QUALIFY"])` makes the `QUALIFY` clause parse and `qualify` stop being a name, and `parameter_prefix("@")` enables stage references.
- **CLI.** `--dialect` parses through `FromStr`; the `ValueEnum` wrapper is deleted.
- **Behaviour is unchanged for the two built-in dialects.** The reserved-as-name baseline is still the small structural list, not the 376-word SQL list (open decision).
- **Not yet:** the grammar extension API (`Seam`, `Extension`, `ParserApi`), which is next and will be reviewed before it is implemented; the SQLite example waits until the Snowflake POC has proved that API.

**Next:** W7 (qualified names, function calls, joins, aliases, multi-word predicates), then W8; W9a-B steps 6 to 8 follow.

## Research references

- SQL:2023 ISO page: https://www.iso.org/standard/76584.html
- ISO/IEC 9075-2:2023/Cor 1:2026: https://webstore.iec.ch/en/publication/115544
- Modern SQL reserved words: https://modern-sql.com/standard/2023/reserved-words
- LakeSail build generator: https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/build.rs
- LakeSail keyword data: https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/data/keywords.txt
- LakeSail keyword enum use: https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/src/token.rs
- sqlparser-rs tokenizer organization: https://github.com/apache/datafusion-sqlparser-rs/blob/main/src/tokenizer.rs
- sqlparser-rs parser organization: https://github.com/apache/datafusion-sqlparser-rs/blob/main/src/parser/mod.rs


- W9a-B step 2 addendum: `Rule::try_walk` is the one rule traversal; validation uses it.

- W9a-B step 3: clause engine in the parser; `QUALIFY` now comes from the dialect spec (role `WindowFilter`), reserving a word no longer implies a clause, `DuplicateClause` and `ClauseOutOfOrder` errors.

- W9a-B step 4: table sources and token forms through the spec; `StageReference` and `CustomToken` removed from the core kinds; `Parse` carries its dialect and names private kinds; `parameter_prefix` replaced by `token_form`.

- `parse()` returns `Result<Parse, ParseErrors>` so a successful parse keeps its dialect.
- W6 / W9a-B step 5: Pratt expression parser reading the operator table from the dialect spec; expression node kinds; NonAssociativeOperator error; checkpoint-based wrapping instead of forward parents.
- Tidy before W7; nesting depth limit (`NestingTooDeep`); dialect authoring API re-exported from the facade.
- W7 slice 1: `Path`, `NameRef`, `Name`, `ColumnRef`, `Alias`, `QualifiedStar`; aliases on select items and tables; core clauses carry dispatch keys. **Next:** function calls, multi-word predicates, data types, core clauses from the spec, joins.
- W7 slice 2: function calls, rows, standard predicates (`IS NULL`, `IN`, `LIKE`, `BETWEEN`) as operator-table entries, three-operand operators, data types for `::`. **Next:** core clauses from the spec, joins, CTE column list.
- Plan files refreshed: `plan-precedence.md` now documents the operator table, the level order and why it differs from the first plan; `plan-implementation.md` lists the W7 deferred items with reasons and the order from here.
- W7 slice 3: core clauses (`WHERE`, `GROUP BY`, `HAVING`, `ORDER BY`, `LIMIT`) declared by the standard dialect and interpreted by the clause engine; `Rule::Node`; `SortItem`; `SELECT DISTINCT/ALL`. **Next:** rule-described expression forms, then joins.
- W7 slice 4: expression forms as spec data (`CAST`, `CASE`, `EXTRACT`), `Rule::Many`, optional third operand (`LIKE ... ESCAPE`), `IS TRUE/FALSE/UNKNOWN`, `SIMILAR TO`. **Next:** joins, CTE column list, set-operator precedence.
- W7 slices 5 and 6: joins and comma-separated tables declared by the dialect spec; CTE column lists and `[NOT] MATERIALIZED`.
- W8: the root is a list of statements; dialect-declared statements (`CREATE ... AS`); `Parser::guard` recovery at select-item, clause and statement boundaries; `consume_remaining_as_error` deleted.
- W19 groups B and C: `Query > Select` tree shape, `SetOperation` with `INTERSECT` tighter than `UNION`, one `ParenthesizedQuery`.
- **M2 Grammar complete.** **Next:** M3 (W9 dialect as data, W10 lexer capabilities), including the W9a-B steps 6 to 8 (named extensions, TOML loader, SQLite dialect).
- M2.5 step 1 (`c288158`): exhaustive spec enums, `catalog!` for `Role` and `Primitive`, wildcard arms removed from the engine. The M2.5 plan, the later roadmap (`chronicle-catalog`, `chronicle-lineage`, `chronicle-auth`, connectors) and the decision record are written into the plan files. **Next:** M2.5 step 2 (typed names and positions).
- Milestones renumbered: M6 catalog and lineage, M7 auth and connectors, M8 lint and LSP (was M6 tooling).
- Plan: M2.6 Grammar completion added after M2.5 (window functions, `ANY`/`ALL`, string forms, set-operation `ORDER BY`/`LIMIT`, DML, richer DDL, recovery, name policy).
- M2.5 step 2: `Rule::Name(NameSpec { shape, role, position })` replaces the four name primitives, so a dialect chooses the position its errors report; `NamePosition` moved to `chronicle-dialect`; `Expectation::{Literal, TypeSize, OneOf}` replace string descriptions.
- M2.5 step 3: `CoreClause` (one catalog list: name, words, grammar, order) replaces `CORE_SELECT_CLAUSES` and the by-name `core_clause`; `ClauseSlot::core` replaces the `== "from"` comparison. Scoped down, with reasons: level lookup by name is the dialect-facing API for relative placement (`TighterThan("additive")`), so only the typed id in step 4 changes it; rule leaves stay strings because they are checked against the declared words at build and a newtype without a validating constructor would add nothing; `NODE_KIND_OWNERS` stays a table checked by a test.
- M2.5 step 4: `Operator { position: Position, form, node }` with `Position::{Prefix, Postfix, Infix(Operand)}` and `Operand::{Expression, Primitive, Ternary { separator, optional }}` replaces the `kind`/`then`/`then_optional`/`right` flags, so a prefix operator with a third operand cannot be written; builders `Operator::ternary`, `ternary_optional` and `typed`. Levels are still referenced by name (the dialect-facing placement API); an opaque level id is left out because nothing needs it yet.
- M2.5 step 5: set operators are dialect data (`SetOperators`, `SetPlacement`, `DialectBuilder::set_operator`), so a dialect can add `MINUS` or place an operator on its own level; the parser's hard-coded table is gone. Scoped down, with the reason: `SELECT`, `WITH`, `RECURSIVE`, `AS`, `DISTINCT`/`ALL` and `[NOT] MATERIALIZED` stay as the core's structural words. The earlier claim that the parser holds no SQL words was wrong; the accurate rule is that it holds only structural words and everything a dialect may extend (clauses, forms, joins, statements, operators, set operators) is data. Dialect select modifiers (`DISTINCT ON`, `AS STRUCT`) move to M3 when a dialect needs them.
- M2.5 step 6 (decision, no code): `SyntaxKind` stays an open `u16` newtype. Checked: no code matches on `SyntaxKind` exhaustively (the matches are on `TokenKind` or map roles to kinds), so an `enum { Core(CoreKind), Dialect(u16) }` would buy nothing today and cost a raw-number mapping table and every `SyntaxKind::X` site. The names, numbers and list of core kinds come from one macro, so they cannot disagree. The exhaustive view of the tree is the typed AST's closed enums (step 7). Revisit if a pass that must handle every core kind is written.
- M2.5 step 7: new `chronicle-ast` crate (re-exported as `chronicle::ast`): `AstNode` (`can_cast`, `cast`, `syntax`), a typed struct per core node kind that queries need (`Root`, `Query`, `Select`, `SetOperation`, CTEs, `FromClause`, `TableReference`, `Path`/`Name`/`NameRef`, expressions, `CreateStatement`, and others), closed enums `Statement`, `QueryBody` and `Expr` with an `Other` variant for dialect kinds, and `Operand` (an expression or a literal token). Not yet typed: `SortItem`, `WhenBranch`, `JoinOn`, `JoinUsing`, `WindowFilterClause`, `TableSource`, `DataType` accessors. `ParserExtension` (object-safe) moves to M3 with the named extensions it serves (W9a-B step 6), since the parser's internals must be exposed to it there. `rust/Cargo.lock` is still not regenerated for the new crate.
- M2.5 step 8: data types. `chronicle-types` holds the logical `DataType` ADT (no parser dependency); the dialect declares spellings as `TypeSpec { words, form: TypeForm }` (`Fixed`, `Decimal`, `Text`, `Array`, `Struct`; `DialectBuilder::data_type`, standard catalog in `type_catalog`); the parser matches the longest catalog spelling (multi-word such as `DOUBLE PRECISION`, `TIMESTAMP WITH TIME ZONE`), reads `(n, m)` sizes and nested `ARRAY<...>` / `STRUCT<name T, ...>` (a catalog word is a `Keyword` token, an unknown type is still a `Path`); `chronicle_ast::DataType::logical(&dialect)` converts to the logical type. Known limits: no `T[]` array suffix; a struct field named like a one-word type followed by another name reads as named.
- **M2.5 complete** (steps 1 to 10; outcomes and measurements in `plan-precedence.md`). **Next:** M2.6 grammar completion.
- M2.6 items 1 to 4: window functions (`OVER name | (PARTITION BY ... ORDER BY ... frame)` as an infix operator whose right side is a rule, `Operand::Rule`; the `WINDOW name AS (...)` clause; frames with `ROWS|RANGE|GROUPS`, `BETWEEN`, `UNBOUNDED`, `CURRENT ROW`), `ANY`/`ALL`/`SOME` as an expression form, `TRIM`/`SUBSTRING`/`POSITION`/`OVERLAY` as forms, and `ORDER BY`/`LIMIT` after a parenthesised query or a set operation ending in one (they belong to the `Query`; after a bare `SELECT` the select keeps them, as before). Seven new core kinds (`SpecialCallExpr`, `QuantifiedExpr`, `WindowCallExpr`, `WindowSpec`, `WindowFrame`, `WindowClause`, `NamedWindow`), seven new roles, `Place::Operator`, and typed AST views for them. Known limit: `OVER` is an operator, so it parses after any expression, not only a call; a semantic check should reject `a OVER w` on a non-function.
- M2.6 items 5 and 6: DML (`INSERT ... VALUES | query | DEFAULT VALUES`, `UPDATE ... SET ... FROM ... WHERE`, `DELETE ... USING ... WHERE`, `MERGE ... USING ... ON ... WHEN [NOT] MATCHED ...`, `RETURNING`) and DDL (`CREATE TABLE` with columns, column and table constraints, `IF NOT EXISTS`, `AS query`; `DROP`; `ALTER TABLE` with add, drop, rename and type change) as dialect-declared statements; 15 new core kinds and roles; typed AST views (`Statement::{Insert, Update, Delete, Merge, Alter, Drop}`, `ColumnDef`, `SetClause`, ...). Known limits: `INSERT INTO t (SELECT ...)` needs the column list omitted or the query unparenthesised; a column definition without a type (`a PRIMARY KEY`) reads `PRIMARY` as a type name; `MERGE` actions have no `INSERT ... VALUES` default values and no `UPDATE` per-column `DEFAULT`; `UPDATE` aliases need `AS`.
- M2.6 items 7 and 8: a failed parenthesised or argument list also reports the missing `)` (`Parser::delimited`, test `a_failed_parenthesised_expression_also_reports_the_missing_closer`). Name policy decided: keep the small `NAME_RESERVED` default; dialects tighten it with `reserve`; the full 376-word list becomes an M8 lint. **M2.6 complete, so M2 is complete.** Next: M3 (a dependency such as serde or toml needs approval).
- Grammar limits closed (before M3): `OVER` now applies only to a call (`Operator::after_call`, `LeftOperand`, error `OperatorNeedsCall`; `1 OVER w` is rejected); `a PRIMARY KEY` has no type (a data type starts only at a catalog spelling or a name the standard does not reserve); `UPDATE`/`DELETE` aliases work without `AS` (`RETURNING` is now reserved as a name); `INSERT INTO t (SELECT ...)` parses (a `(` before a column list needs a name after it); `DEFAULT` is accepted in `SET` and `VALUES`, and `INSERT DEFAULT VALUES` in `MERGE`; typed views added for `SortItem` (direction, nulls), `WhenBranch`, `JoinOn`, `JoinUsing`, `WindowFilterClause`, `TableSource`, `OrderByClause::items`. **Not closed:** the `T[]` suffix. The parser and `DataType::logical` handle it, but the lexer reads `[...]` as a bracket-quoted identifier in every dialect, so it cannot be reached until W10 makes quoting a dialect option. Moved to M3 with that work.
- M3 slice 1 (W10, brackets): `LexicalConfig { brackets: BracketMode::{QuotedIdentifier, Subscript} }` in `chronicle-lexer`, chosen per dialect with `DialectBuilder::brackets` and read through `Dialect::lexical()`; new tokens `LBracket`/`RBracket` (core kinds 81 and 82). STANDARD keeps `[name]` as a quoted identifier (T-SQL), so the `T[]` array suffix works in a dialect that chooses `Subscript` (`int[]`, `text[][]`, `numeric(10, 2)[3]`; `DataType::logical` gives nested `Array`). This closes the last M2 grammar limit. Not yet in W10: string prefixes, backslash escapes, nested comments, parameters, extra operators.
- Parked: TOML dialect loading and JSON output for `chronicle check` (see `plan.md`). No `toml` dependency is added.
- M3 slice 2 (W10 lexical options): `LexicalConfig` also has backslash escapes, nested block comments, string prefixes (`E'..'`, `X'..'`), parameter styles (`$1`, `:name`, `?`; new `TokenKind::Parameter` and core kind 83, treated as a literal) and extra operators; builder methods `backslash_escapes`, `nested_block_comments`, `string_prefixes`, `parameters`.
- Operators as types (user request): an operator's form is `Form`, a list of `Part::{Word(Word), Symbol(Symbol)}` (`chronicle_dialect::operator_form`). `Word` is a standard `Keyword` or a dialect's own word; `Symbol` is a closed enum of the common spellings (`Plus`, `Concat`, `Cast`, `Arrow`, `PipeForward`, ...) plus `Custom`, which only `Symbol::custom` validates. `Operator::infix(Symbol::Plus)`, `Operator::infix(Form::words([Keyword::Is, Keyword::Distinct, Keyword::From]))`. A symbol the scanner does not read by default is added to the dialect's lexing automatically when an operator uses it, so the separate `extra_operators` builder method is gone and there is one place to declare an operator. Still strings: set-operator words (`SetOperators`, `set_operator`) and the `Word`/`Symbol` leaves of grammar `Rule`s.
- `Symbol` moved into `chronicle-lexer` (it is what the scanner recognises); `LexicalConfig.extra_operators` is now `Vec<Symbol>`, and `chronicle_dialect::operator_form` re-exports `Symbol` and `InvalidSymbol`. A lexer test checks that the scanner reads every default symbol as one token. Grammar rule leaves are typed too: `Rule::Word(Word)`, `Rule::Symbol(Symbol)`, list separators are `Symbol`, and a malformed separator is now unrepresentable.
- Names as types (section 2 of the strings survey): `chronicle_dialect::names` has `Name` (`lower_snake_case`) and `NodeName` (`CamelCase`), checked on construction and, for literals, at compile time through the `name!` and `node_name!` macros; `StandardLevel` and `LevelKey::{Standard, Custom}` for precedence levels; `ClauseKey::{Core(CoreClause), Custom}` for clauses (a name that spells a standard level or core clause becomes that variant, so one thing has one key). `Anchor`, `LevelPlacement`, `Level`, `ClauseSlot::key`, `ClauseSpec`, `FormSpec`, `SourceSpec`, `TokenForm`, `Rule::Token`, `Rule::Extension` and `NodeRef::Private` use them. Malformed-name build errors are now unrepresentable and their tests became constructor tests. Also typed: `SetOperators` and `set_operator` take `Word`; `reserve`, `non_reserved`, `unreserve` take `Word`; `TypeSpec.words` is `Vec<Word>`; `CoreClause::words` returns `Vec<Word>`; `Expectation::{Word, Symbol}` and `FoundToken::{Keyword, Symbol, Parameter}`; `TokenForm.prefix` is `char`; string prefixes are `StringPrefix`. Still strings: the `DialectError` and parser-error payload fields (section 3).
- M4 diagnostics: new `chronicle-diagnostics` crate (no SQL knowledge): `Diagnostic{code,severity,message,labels,notes,suggestions}`, `Suggestion` of `Edit`s with `Applicability`, `closest_match`, and a Rust-style multi-label renderer (`render`, `render_short`). `ParseError::to_diagnostic(source)` adds suggestions: misspelt keyword (also one read as an alias), missing `)`/`]`/`>`, quoted reserved word, trailing comma, unterminated string. miette is removed from the parser and facade; `ErrorCode` is now `Code`. `chronicle --check PATH [--short]` reports every diagnostic in every `.sql` file and exits non-zero on any; JSON output stays parked.
- M3 literals: standard expression forms for `INTERVAL lit [unit [TO unit]]`, typed literals (`DATE`/`TIME`/`TIMESTAMP`/`DATETIME` lit), `ARRAY[..]` and `STRUCT(.. [AS name])`, with new roles/kinds (`IntervalExpr`, `TypedLiteralExpr`, `ArrayExpr`, `StructExpr`) and AST nodes. New `Terminal::Literal` lets a form be chosen by a keyword plus a literal, so a column named `date` or `interval` still parses as a column. `ARRAY[..]` needs `BracketMode::Subscript`; standard keeps `[name]` as a quoted identifier.
