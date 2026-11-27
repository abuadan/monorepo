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

## Research references

- SQL:2023 ISO page: https://www.iso.org/standard/76584.html
- ISO/IEC 9075-2:2023/Cor 1:2026: https://webstore.iec.ch/en/publication/115544
- Modern SQL reserved words: https://modern-sql.com/standard/2023/reserved-words
- LakeSail build generator: https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/build.rs
- LakeSail keyword data: https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/data/keywords.txt
- LakeSail keyword enum use: https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/src/token.rs
- sqlparser-rs tokenizer organization: https://github.com/apache/datafusion-sqlparser-rs/blob/main/src/tokenizer.rs
- sqlparser-rs parser organization: https://github.com/apache/datafusion-sqlparser-rs/blob/main/src/parser/mod.rs

