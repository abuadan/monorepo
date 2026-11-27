# Chronicle remaining work plan

This file lists unfinished work only. Verified implementation and settled decisions are recorded in [completed.md](completed.md).

## Objective

Continue Chronicle as a lossless, span-preserving SQL CST parser and derive independent semantic/project structures from its CST for planning, execution integration, lineage, validation, formatting, linting, and an LSP. Keep claims aligned with implemented grammar and report unsupported analysis as partial or unresolved.

## Carry-forward constraints

- The caller selects a dialect. The raw scanner stays independent of dialect policy; dialect lexical behavior and grammar extensions have explicit boundaries.
- Rowan CST is the source-preserving parse result. Derive semantic/project structures from it; CST persistence/export is not a product requirement.
- Preserve comments, whitespace, spelling, and half-open UTF-8 byte spans. Keep source identity and spans in diagnostics and later semantic references.
- Keep raw token categories distinct from parser/CST categories. Keep the scanner cursor small and organize grammar around productions rather than one function/file per keyword.
- A keyword inventory is not a conformance claim. Track the SQL edition and keyword class precisely.
- Do not silently treat missing metadata, unsupported syntax, or ambiguous resolution as successful validation.

## Next milestone: finish dialect and keyword boundaries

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

- Decide whether quote styles and escape rules are raw-scanner configuration or dialect-selected lexer behavior. Current backtick and bracket identifiers are unconditional; backslash escape behavior is not implemented.
- Define Unicode identifier start/continuation rules against the chosen SQL/dialect references; current `char::is_alphabetic`/`is_alphanumeric` behavior needs review and focused coverage.
- Audit numeric edge cases beyond the implemented decimal/scientific forms, including leading-dot numbers and malformed exponents, against chosen lexical rules.
- Document supported punctuation/operators and dialect extensions. Expand table-driven tests for operators, overlaps, adjacency, and comment/operator boundaries.
- Rowan `TextSize`/`TextRange` now carry lexer tokens, lexer errors, parser events, parser errors, and parser EOF positions. Byte-index conversions are explicit at source slicing and Miette boundaries. Add overflow-boundary handling/tests for source offsets beyond Rowan's `u32` range; current conversion fails loudly rather than wrapping.
- Verify lossless reconstruction and progress for valid and malformed input, including every scanner family and adapter error path.

## Parser and grammar expansion

- Keep the documented query grammar and exact CST fixtures synchronized with implementation. Add focused span and diagnostic tests with each grammar slice.
- Implement expressions with a documented Pratt or precedence-climbing design: literals, qualified names, calls, parentheses, unary/binary operators, and subqueries; define precedence and associativity.
- Model set-operation precedence and parentheses explicitly when replacing the current flat set-operation sequence.
- Expand table references incrementally: qualification, aliases, joins, derived tables, and dialect-specific forms.
- Add a general statement dispatcher for query, DDL, and data-change statements such as `CREATE`, `ALTER`, and `UPDATE`; these are statements, not query operands.
- Revisit `SyntaxKind` as implemented grammar grows; keep it compact and representative.
- Continue exact ordered Rowan snapshots for small inputs rather than kind-presence assertions.

## Error recovery and diagnostics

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

- Evolve recursive file parsing into project analysis while retaining raw-query and single-file parsing.
- Define project configuration for file discovery, dialect selection, SQL units/models, declared sources, and external metadata.
- Derive source-spanned table/column references, projections, output schemas, relation dependencies, and lineage structures independently of Rowan node types.
- Validate downstream references when upstream columns are removed or renamed; report consumer and producer locations when resolvable.
- Define a metadata-provider boundary, starting with project-local or caller-provided metadata and later supporting warehouse/database catalogs and blob/object storage. Specify cache freshness/version rules if state is cached.
- Mark analysis complete, partial, or unresolved when dynamic SQL, ambiguous stars, dialect behavior, or missing/stale metadata prevents sound conclusions.
- Add CLI integration examples for files, directories, and raw queries, then project dependency and lineage scenarios.

## Later tooling and build integration

- Derive formatting, linting, and LSP features from the lossless CST and source spans.
- Add multi-file source identity and cross-file diagnostic labels when project analysis needs them.
- Verify existing Bazel library, binary, and test targets for all Chronicle crates, including the benchmark target, against the repository's actual build setup; add/fix targets or generated-source wiring as needed.
- Keep reference engines optional as differential test oracles; Chronicle's parser remains responsible for its own result.

## Working conventions

- Reconcile this file with `completed.md` and source before resuming.
- Keep changes within `rust/crates/chronicle*` and necessary workspace metadata unless the task explicitly broadens scope.
- After code changes, run focused Chronicle checks and report exact scope. Passing prototype checks do not imply broad SQL support.
