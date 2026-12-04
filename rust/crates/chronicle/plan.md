# Chronicle remaining work plan

This file lists unfinished work only. Verified implementation and settled decisions are recorded in [completed.md](completed.md).

Implementable designs with pseudocode, tests-first and done-when criteria for each item below live in [plan-implementation.md](plan-implementation.md) (work items **W1 to W17**). Keyword and expression precedence tables live in [plan-precedence.md](plan-precedence.md). This file keeps the objective, constraints and milestone order; the implementation file holds the detail.

## Objective

Continue Chronicle as a lossless, span-preserving SQL CST parser and derive independent semantic/project structures from its CST for planning, execution integration, lineage, validation, formatting, linting, and an LSP. Keep claims aligned with implemented grammar and report unsupported analysis as partial or unresolved.

## Carry-forward constraints

- The caller selects a dialect. The raw scanner stays independent of dialect policy; dialect lexical behavior and grammar extensions have explicit boundaries.
- Rowan CST is the source-preserving parse result. Derive semantic/project structures from it; CST persistence/export is not a product requirement.
- Preserve comments, whitespace, spelling, and half-open UTF-8 byte spans. Keep source identity and spans in diagnostics and later semantic references.
- Keep raw token categories distinct from parser/CST categories. Keep the scanner cursor small and organize grammar around productions rather than one function/file per keyword.
- A keyword inventory is not a conformance claim. Track the SQL edition and keyword class precisely.
- Do not silently treat missing metadata, unsupported syntax, or ambiguous resolution as successful validation.
- Clarification (W10): the scanner may take a `LexicalConfig` of lexical capabilities (which quote, escape, comment, operator and parameter forms exist). That is data about token shapes, not parser policy, so it does not break "the raw scanner stays independent of dialect policy". Keyword classes, name folding and grammar extensions stay above the scanner.
- Error and API design follows rules R1 to R13 in [plan-implementation.md](plan-implementation.md), based on [Designing error types in Rust](https://mmapped.blog/posts/12-rust-error-handling.html): one specific enum per layer, errors describe the SQL problem and not the tool, embed rather than wrap, panics only for our own bugs, input validated once by types (`FromStr`/`TryFrom`), standard traits (`Display`, `Error`, `FromStr`, `From`, `Iterator`, `IntoIterator`, `FromIterator`) where the type has that meaning, and error spans derived by constructors from tokens so every diagnostic points at the exact place.
- Errors and diagnostics never contain the contents of string or number literals (R10).
- Diagnostics are one shared model (W13) used by lexer, parser, semantic and lint stages. `miette` is a render-time detail, not a dependency of the parser crate.
- Semantic results are `Complete`, `Partial` or `Unresolved` (W14). Unknown metadata is never an error; only a definite miss against complete metadata is.

## Review findings, 4 December 2026

A review of all `chronicle-*` crates against the project goals (Rust-style diagnostics, lossless CST with spans, LSP and lint foundation, project validation of tables, columns and CTE names) found the following. Detail and fixes are in plan-implementation.md.

**Bugs**

- `is_dollar_quoted` slices `text[1..]` and panics on a word starting with a multibyte character such as `élan`. Reproduced on a copy of the function in isolation, not yet through the crate. It also classifies `ab$ab$` as a string. (W1a)
- An unterminated dollar-quoted string produces no lexer error fact. (W1b)
- Lexer-error tokens were dropped from the CST during recovery. Fixed in M0 and made structural in M1/W3: they are significant tokens that end up in an `Error` node. (W1c)
- Source larger than `u32::MAX` panics through `expect` in the lexer. (W1d)

**Structural gaps**

- Trivia placement was a call in each production (`bump_trivia`, 27 sites). Resolved in M1/W3: the sink places trivia under one policy and `bump_trivia` is deleted.
- `grammar.rs` mixes the parser machinery with the grammar entry points, `query.rs` writes productions as `impl Parser` methods while `select.rs` uses free functions, every production repeats a `TokenSource` generic that has one implementation, and `lib.rs` (787 lines, over half tests) mixes seven concerns. (W18)
- Redundant, dead and illogical code is catalogued in a removal ledger: for example `parse_cte` repeats `parse_parenthesized_query`, the lexer re-scans quoted text the scanner already scanned (the source of the W1a and W1b bugs), an `unreachable!` guards a state the lexer's own enum allows, and `QueryPrimary` is a single-child wrapper node. (W19)
- Name tokens parsed in name position can still get `SyntaxKind::Keyword`, and `is_clause_reserved` duplicates the generated keyword table. (W4)
- `ParseError` is a struct of strings that flattens `LexErrorKind`, with one constant diagnostic code. (W5)
- Events cannot wrap an already-emitted node, which the planned Pratt parser needs. (W6)
- The grammar cannot express what validation must resolve: no qualified names, aliases, expressions, joins, `WHERE`, or CTE column lists, and no `Name`/`NameRef` distinction between definitions and uses. (W7)
- The root parses exactly one statement, and recovery consumes the rest of the input after the first error. (W8)
- `Dialect` is `Copy` with `&'static` slices and cannot be built from project config. Brackets, operators, string prefixes, escapes, parameters and nested comments are not configurable. (W9, W9a, W10) Dialects must be authorable outside this repository: today `SyntaxKind` is a closed enum whose `kind_from_raw` panics on unknown values, `Parser` is crate-private, and the grammar sees a dialect only as "is this word a keyword" (`STANDARD` even rejects `SELECT qualify FROM t` through a hardcoded `is_clause_reserved`). (W9a)
- `ParseOutput` holds a `SyntaxNode`, which is not `Send`, so files cannot be parsed in parallel. There is no `FileId` and no `LineIndex` for line/column and UTF-16 positions. (W11)
- No typed AST layer, and `kind_from_raw` is a hand-numbered match. (W12)
- The CLI uses first-error `parse()` and only prints a CST; there is no `check` command or exit-code policy. (W15) There is also no serialised, kind-named tree for people testing the tool from the CLI. (W9a, W15)
- No semantic crate, catalog boundary or scope model. (W14)

**Housekeeping**

- `chronicle-benchmark/BUILD.bazel` library lists `serde` but not `serde_json`, which `src/lib.rs` uses outside tests. From reading; Bazel is never run here (cargo only), so the fix is reviewed against `Cargo.toml` and reported as untested. (W16)
- `chronicle-parser/README.md` still says recovery is not implemented. (W16)

## Milestones

| Milestone | Work items | Outcome |
|---|---|---|
| M0 Safety | W1, W2, W16, W19 group A | No known panics; losslessness enforced over generated inputs, including malformed input; behaviour-preserving dead code removed |
| M1 Foundations | W18, W3, W4, W5, W11 | Parser split into machinery and productions, one trivia policy with `bump_trivia` deleted, correct name tokens, typed errors, `Send` parse results, `LineIndex` |
| M2 Grammar | W6, W7, W8, W19 groups B and C | Expressions, qualified names, joins, multi-statement files, resilient recovery, simplified CST shape |
| M2.5 Typed foundations | W12 (moved here), steps in "M2.5 Typed foundations" below | Exhaustive spec enums, typed names and keys, sum-type operators, spec-driven query words, typed AST in `chronicle-ast`, a data-type model (`chronicle-types`) declared by the dialect and parsed including multi-word, array and struct types |
| M2.6 Grammar completion | `OVER`/`WINDOW`, `ANY`/`ALL`, `TRIM`/`SUBSTRING`/`POSITION`, `ORDER BY`/`LIMIT` on set operations, DML, richer DDL, missing-`)` recovery, strict name acceptance | The M2 known gaps closed as spec data after M2.5; `INTERVAL`, typed literals and dialect operators stay in M3 (they need W10) |
| M3 Dialects | W9, W9a, W10 | Dialects authored outside Chronicle, for dialect authors and for engine implementers who reuse the parser (the Rust builder, `Extension` trait, open `SyntaxKind`, conformance harness, SQLite example crate; TOML loading is parked); bracket, operator, escape and parameter differences |
| M4 Diagnostics | W13, W15 | Multi-label Rust-style diagnostics; `chronicle check` with human-readable output (JSON parked) |
| M5 Validation | W12, W14 | CTE validation, then table and column resolution, then project-level breakage detection |
| M6 Catalog and lineage | `chronicle-catalog`, `chronicle-lineage` | Catalog types and manifest format; statement-level then column-level lineage graphs over a workspace |
| M7 Auth and connectors | `chronicle-auth`, one connector crate per source | Credentials and authorisation in one crate; connectors collect DDL, coarse column statistics and lineage into the manifest |
| M8 Tooling | W17 | Lint rules, then LSP |

**Status (4 December 2026):** M0 to M4 are complete (M3 without TOML loading, M4 without JSON output, both parked), with identifier quoting and subscripts declared per dialect. M3 delivered the Rust builder, lexical options, `INTERVAL`, typed literals, `ARRAY[..]` and `STRUCT(..)`, `ParserExtension`, the `chronicle-dialect-testing` conformance harness and the `chronicle-sqlite` example dialect; M4 delivered the `chronicle-diagnostics` crate, suggested fixes, whole-statement error collection and `chronicle --check`. See [completed.md](completed.md). M5 to M8 are not started.

Start with M0. M2 and M3 can interleave. Do W3 before grammar growth in M2, because it touches nearly every grammar function.

## Dialect and keyword boundaries (milestones M1 and M3)

Designs: W4 (names and keyword classes), W9 (dialect as data), W9a (dialects authored outside Chronicle), W10 (lexer capabilities).

1. Replace `Dialect`'s flat keyword/punctuation slices with an explicit configuration or capability interface that separates lexical extensions from keyword classification and grammar extensions.
2. Remove `LexerSource`'s punctuation-plus-word assumption. Specify how dialects add complete token forms or supply/select a lexer implementation while keeping the shared raw scanner reusable.
3. Define and implement reserved, non-reserved, contextual, and dialect keyword behavior at grammar positions. The current clause-reserved-name check is a partial step; it is not yet dialect-configurable or a complete classification model.
4. Specify dialect quote styles, escaping, and token precedence/longest-match rules. Keep source text unchanged and spans byte-accurate.
5. Add contract tests for the same input under multiple dialects, custom operators/tokens, keyword-as-name positions, quoted identifiers, trivia, and exact spans.

## Scanner and token-classification boundary

- The stage boundary is now explicit in `chronicle-lexer`: `Scanner` emits `RawToken` extents and raw boundary/error facts; `Lexer` classifies candidate slices into `Token` with borrowed text, byte span, and lexical error facts. Neither stage has grammar position or dialect configuration. The parser adapter applies current dialect punctuation/keyword behavior; the grammar decides what a token may mean in a production.
- [chronicle-lexer/LEXING.md](../chronicle-lexer/LEXING.md) records the current scanner extent and classification rules as an implementation contract, not as proven SQL conformance. Keep those rules provisional until the lexical authority below is selected.
- Choose the authoritative lexical reference for the standard SQL baseline and a validation method for Chronicle's token boundaries and classifications. The SQL:2023 keyword inventory does not define number, identifier, quote, comment, and punctuation scanning rules. Vendor documentation/grammars should be consulted for dialect differences.
- Candidate extent, lexical category, unquoted-name shape, and grammar-position acceptance are separate facts. `Token::has_unquoted_name_shape` now records the current provisional name-shape check; the parser combines it with grammar-position policy. A `Word` fallback alone must never imply that a token is a valid SQL name.
- The current provisional unquoted-name shape uses Unicode alphabetic/underscore starts and Unicode alphanumeric/underscore/dollar continuations. This is an implementation boundary, not a SQL conformance claim. Replace or parameterize it only after selecting the SQL lexical authority and documenting dialect differences.
- Use the rustc_lexer comparison narrowly: preserve token text, extent, and lexical facts, then let grammar context shape diagnostics. Rust's literal-suffix rule for `let 12d` is not a SQL rule; Chronicle currently rejects digit-leading fallback words as names and does not invent a Rust-derived correction.
- Keep multiword grammar phrases such as `NOT LIKE` as separate tokens for the parser to recognize. Scanner grouping is for lexical extents, not phrase-level grammar.
- Add layered cases: (1) scanner extent and progress; (2) lexer category/name-shape facts and exact spans; (3) parser grammar acceptance and diagnostic spans; (4) generated/property checks for lossless reconstruction and ordered non-overlapping spans; and (5) optional differential checks against selected dialect engines as test evidence, not as a correctness dependency.
- After choosing the lexical authority, expand focused cases for `1eg3`, `1e3`, `1e+`, `12abc`, decimal forms, `$ign`, dollar-delimited text, quoted/unclosed forms, comments, Unicode, and symbol adjacency. Assert raw extent, classified kind/facts, exact spans, lossless reconstruction, and progress at each applicable layer.
- If a later stage splits or composes tokens, retain the original source and require derived spans to be exact, ordered, and non-overlapping.

## Lexer correctness and spans

Designs: W1 (bugs), W2 (invariant tests), W10 (dialect lexical capabilities).

- Decide whether quote styles and escape rules are raw-scanner configuration or dialect-selected lexer behavior. Current backtick and bracket identifiers are unconditional; backslash escape behavior is not implemented.
- Define Unicode identifier start/continuation rules against the chosen SQL/dialect references; current `char::is_alphabetic`/`is_alphanumeric` behavior needs review and focused coverage.
- Leading-dot and trailing-dot numbers (`.5`, `5.`, `.5E3`, `5.E3`) are **decided as supported**, following the `<exact numeric literal>` production in SQL:1999 and SQL:2016. A `.` before a digit is a qualifier, not a number, when it immediately follows an identifier character, closing quote, `)`, `]` or digit. Design and tests: W10 item 8 in plan-implementation.md. Still open: malformed exponents and other numeric edge cases against the chosen lexical authority.
- Document supported punctuation/operators and dialect extensions. Expand table-driven tests for operators, overlaps, adjacency, and comment/operator boundaries.
- Rowan `TextSize`/`TextRange` now carry lexer tokens, lexer errors, parser events, parser errors, and parser EOF positions. Byte-index conversions are explicit at source slicing and Miette boundaries. Add overflow-boundary handling/tests for source offsets beyond Rowan's `u32` range; current conversion fails loudly rather than wrapping.
- Verify lossless reconstruction and progress for valid and malformed input, including every scanner family and adapter error path.

## Parser and grammar expansion

Designs: W18 (module layout and grammar conventions), W3 (trivia in the sink), W6 (markers and Pratt), W7 (grammar for validation), W8a (statement list). Removals: W19 (ledger of redundant, dead and illogical code; rule R14 says each PR deletes what it supersedes).

Settled layout direction (W18): `parser.rs` holds machinery and `grammar/` holds productions as free functions grouped by production family, with each module's rustdoc listing the EBNF it owns. `grammar.rs` plus the `grammar/` folder is a single Rust module (a root file with child modules), which is the intended pattern; the fix is to stop mixing machinery into the root file.

- Keep the documented query grammar and exact CST fixtures synchronized with implementation. Add focused span and diagnostic tests with each grammar slice.
- Implement expressions with a documented Pratt or precedence-climbing design: literals, qualified names, calls, parentheses, unary/binary operators, and subqueries; define precedence and associativity.
- Model set-operation precedence and parentheses explicitly when replacing the current flat set-operation sequence.
- Expand table references incrementally: qualification, aliases, joins, derived tables, and dialect-specific forms.
- Add a general statement dispatcher for query, DDL, and data-change statements such as `CREATE`, `ALTER`, and `UPDATE`; these are statements, not query operands.
- Revisit `SyntaxKind` as implemented grammar grows; keep it compact and representative.
- Continue exact ordered Rowan snapshots for small inputs rather than kind-presence assertions.

## Error recovery and diagnostics

Designs: W1c (keep lexical-error tokens), W5 (typed errors), W8b (synchronisation points), W13 (diagnostics crate).

- Improve current fail-forward recovery. It produces a partial CST and an error list, but currently consumes the remaining input into one `Error` node after the first parser failure.
- Add synchronization at safe statement, delimiter, list, and clause boundaries. Recovery must advance or exit, preserve every source byte, and avoid synchronizing on a token owned by a nested query.
- Add missing-token/error-event representation where useful, and distinguish parser errors from lexer errors in accumulated diagnostics.
- Use parser expectations and retained lexical facts for focused recovery and diagnostics. The lexical/name-shape versus grammar-position boundary is implemented, but name-shape rules remain provisional pending the reference decision above. Add targeted suggestions only when SQL lexical evidence supports them; later column-name suggestions also require scope/schema candidates.
- Cover multiple independent errors, malformed lists/expressions, missing delimiters, invalid characters, and unterminated literals/comments with exact spans and reconstructed text.
- Add fuzzy column suggestions only after scope/schema resolution can constrain candidate names at the error site.

## Corpus, tests, and benchmarks

- Keep corpus cases limited to `id` and `sql`, with dialects separated by corpus file; preserve the corpus as a baseline rather than a parity target.
- Grow exact parser tests and corpus examples as grammar is implemented. Keep smoke tests, informational accept/reject reports, and Criterion benchmarks distinct.
- Rerun the standard corpus report after keyword integration before quoting acceptance counts as current. Report unsupported cases precisely.
- Add expressions of varying length/depth, nesting, operator precedence, and dialect token cases as those features land.

## CLI and project analysis

Designs: W11 (`Parse`, `FileId`, `LineIndex`), W12 (typed AST), W14 (semantic analysis, catalog, project layer), W15 (`check` command).

- Evolve recursive file parsing into project analysis while retaining raw-query and single-file parsing.
- Define project configuration for file discovery, dialect selection, SQL units/models, declared sources, and external metadata.
- Derive source-spanned table/column references, projections, output schemas, relation dependencies, and lineage structures independently of Rowan node types.
- Validate downstream references when upstream columns are removed or renamed; report consumer and producer locations when resolvable.
- Define a metadata-provider boundary, starting with project-local or caller-provided metadata and later supporting warehouse/database catalogs and blob/object storage. Specify cache freshness/version rules if state is cached.
- Mark analysis complete, partial, or unresolved when dynamic SQL, ambiguous stars, dialect behavior, or missing/stale metadata prevents sound conclusions.
- Add CLI integration examples for files, directories, and raw queries, then project dependency and lineage scenarios.

## Later tooling and build integration

Designs: W16 (build and doc housekeeping), W17 (lint framework and LSP mapping).

- Derive formatting, linting, and LSP features from the lossless CST and source spans.
- Add multi-file source identity and cross-file diagnostic labels when project analysis needs them.
- Review existing Bazel library, binary, and test targets for all Chronicle crates, including the benchmark target, against the repository's actual build setup by reading them; add/fix targets or generated-source wiring by hand as needed. **Never run Bazel here: all build and test verification uses cargo only**, so Bazel edits are reported as untested.
- Keep reference engines optional as differential test oracles; Chronicle's parser remains responsible for its own result.

## Working conventions

- Reconcile this file with `completed.md` and source before resuming.
- Keep changes within `rust/crates/chronicle*` and necessary workspace metadata unless the task explicitly broadens scope.
- After code changes, run focused Chronicle checks and report exact scope. Passing prototype checks do not imply broad SQL support.

## M6 and M7: catalog, lineage, auth and connectors (after a complete, working engine)

Decided 4 December 2026. Milestone order revised 4 December 2026: M6 is catalog and lineage, M7 is auth and connectors, M8 is lint and LSP. None of M6 and M7 starts until M0 to M5 and M2.5 are done and the engine is valid and complete; each item then adds a capability on top of it. Each is its own crate, and each new dependency or use of credentials needs the user's approval first.

| Crate | Purpose | Needs |
|---|---|---|
| `chronicle-catalog` | Types only, no I/O: statements, tables, columns, data types, DDL and coarse statistics, with a manifest format that serialises them | binder (W14), `chronicle-ast`, `chronicle-types` |
| `chronicle-lineage` | Lineage graphs and relationships between statements in a workspace; statement-level first, column-level once the binder resolves columns | binder, `chronicle-catalog` |
| `chronicle-auth` | Credentials, authentication and authorisation for sources; the only crate that handles secrets | none of the above |
| connector crates (one per source: Postgres, BigQuery, Athena, Iceberg over S3 or GCS, Bigtable) | Collect table DDL, some column statistics and lineage into the manifest, behind one trait so no core crate depends on a database driver | `chronicle-catalog`, `chronicle-auth` |

Constraints: the manifest holds schema and coarse aggregates (null fraction, distinct-count estimate) only, never row values; credentials are supplied by the user's environment and never read or printed by tooling; the BigQuery reusable-column-alias feature (resolution order as dialect data, left-to-right alias scope in the select list and `WHERE`, lint rules for its documented limits) is a binder item in W14.

**Known follow-ups after M4:** `ARRAY[..]` needs `subscripts` (on in standard); `STRUCT(..)` and `DATE`-style typed literals are in the standard forms although some are not standard SQL, so a dialect that must reject them has no way to remove a standard form yet; the SQLite dialect does not cover `INSERT OR REPLACE`, `ON CONFLICT`, `WITHOUT ROWID` or ``/`$name` parameters; clippy, Bazel and `Cargo.lock` have never been run.

**Parked (4 December 2026):** TOML (or any file-based) dialect loading and `chronicle check` JSON output. The Rust builder (`Dialect::builder`) stays the way to define a dialect. Reasons: a data-file dialect format has little precedent (sqlparser-rs and sqlglot define dialects in code, tree-sitter and ANTLR compile grammars), and the machine-readable output has no named consumer yet. Revisit when a real user needs either. The M3 items that do not depend on them (lexer options, `INTERVAL` and typed literals, `ParserExtension`, conformance harness, SQLite example) and the M4 diagnostics model with human-readable `chronicle check` stay.
