# M20-06 Owned AST shape for core queries and expressions, and visitors

Type: task
Status: resolved
Blocked by: chronicle-m20-base/15 (15 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/15-no-stack-overflow.md`)

## Goal

Every core query and expression construct has a place in the owned AST, with nothing that changes a result dropped (D2; conventions R15; design.md, planner constraint 1). The shape is complete before binding grows (M22); unanalysed parts are `Unknown(NotChecked)` with a reason. Statements beyond queries (DML, DDL, access, descriptions) and their effects are 17.

## Slice

A library user lowers any core query to the owned AST, walks it with `Visit` and rewrites it with `VisitMut`.

## Touches

- every core query construct: select list, `WHERE`, joins with kind and condition, `GROUP BY`, `HAVING`, set operations with `ALL`/`DISTINCT`, windows and frames, `ORDER BY` with null ordering, `LIMIT`/`OFFSET`, `DISTINCT`/`DISTINCT ON`, casts as written, and expressions, with same-level chains as flat n-ary nodes (15)
- `Wildcard { qualifier, except, replace }`, the one node for `*` and its dialect spellings; the CST and AST keep `*` as written, and binding expands it later (D42, M22-08)
- operator identity (`BinaryOp::Add`); written equality and hashing that ignore spans and redundant parentheses (D24)
- `Visit` and `VisitMut`

## Notes

- Blocked by 15 because flat n-ary chains are part of the AST shape; the no-panic check over the Postgres corpus needs 08's corpus, and runs on it once 08 is resolved.
- Each `NotCheckedReason` for a missing *shape* disappears here. Parts that have a place but are not analysed yet stay `Unknown(NotChecked)` until the M22 slice that binds them; dialect syntax stays `DialectSyntax` until 07.
- `Statement::Error` already keeps text between statements that is no statement (D78).

## Done when

Tests first (conventions.md).

- lowering every case of the ANSI and Postgres corpora never panics (the Postgres corpus once 08 is resolved)
- `SELECT a + b ... GROUP BY a + b`: the two expressions are equal under written equality (meaning equality is M23)
- a visitor renames every column in a query, and a second visit finds only the new names
- `SELECT * EXCEPT (a)` and `SELECT t.*` lower to `Wildcard` with the qualifier and exceptions kept

## Out of scope

- statements beyond queries, constraints and effects (17); dialect lowering hooks (07); binding (M22); typing (M23)
- printing the AST back as SQL (`Display`): moved to later, until a front end needs it
- `PIVOT`, `UNPIVOT`, array-to-rows and path access: added when a dialect lowers them

## Docs

- design.md, the structures (owned AST), if the shape differs; `chronicle-ast` `//!` docs

## Comments

- 22 December 2026: a subquery inside an expression is not an operand in the views. The grammar parses `x IN (SELECT 1)` and `(SELECT 1) + 1` as a `BinaryExpression` with a `ParenthesizedQuery` child. `ParenthesizedQuery` is not an `Expr` in `chronicle-views`, so `Operand::cast` skips it. `BinaryExpr::operands` then gives one operand while `BinaryExpr::operators` gives one operator (15's J2 fix keeps the operator). The views' `BinaryExpr::lhs`/`rhs` had the same gap before 15. The cause is that the CST uses one kind, `ParenthesizedQuery`, for both a query term (`(SELECT 1) UNION (SELECT 2)`) and a scalar subquery in expression position. The clean fix belongs here, with the owned AST's subquery shape: the parser emits a distinct core kind for a subquery in expression position, with its own shape contract (D90). The views gain an `Expr` variant for it, the invariant in `chronicle/tests/invariants.rs` tightens back to operands equal to parts where the only other part is a subquery, and the tree snapshots change. Rejected for now: accepting `ParenthesizedQuery` itself as an `Expr` in the views, because every accessor that looks for an `Expr` among a node's children would then also find query-term parentheses (the M20-16/15/08 review, 22 December 2026).

## Answer

Every core query and expression construct lowers to a place in the owned AST. `chronicle-ast` has three new modules: `query.rs` (`Query`, `QueryBody`, `Select`, `Wildcard`, `Join`, `WindowSpec` and the rest), `expr.rs` (`Expr`, `ExprKind`, `BinaryOp`, the flat `Chain`) and `visit.rs` (`Visit`, `VisitMut`, both from one macro so they cannot drift apart). Lowering is split into `lower.rs` (statements), `lower/query.rs`, `lower/expr.rs` and `lower/cursor.rs`.

- **Nothing is dropped.** Lowering reads each node through a `Cursor` and must use it up. An unexpected word or node makes that part `NotChecked(Other)` at its own location.
- **The honest count moved to the binder.** Lowering no longer decides what is analysed, so 13's `unlowered_clauses` is gone. `Found` in `chronicle-binder/src/bind.rs` takes `Query` and `Select` apart without `..` and reports every clause it does not bind, so a new clause does not compile until it is bound or reported. A one-off comparison of 13 alone against 13 with 06, over every accepted case of the ANSI, Postgres, Snowflake and upstream corpora, gave identical references and not-checked parts.
- **Subqueries in expressions** follow the ruling in Comments: the new core kind `SubqueryExpr`, emitted only by `prefix_or_atom`, and `Expr::Subquery` in the views. `ParenthesizedQuery` stays for query terms, CTE bodies and `FROM`. `binary_parts` in `chronicle/tests/invariants.rs` now lets only a data type be a part that is not an operand.
- **Wildcards.** No built-in dialect parses `* EXCEPT (a)` yet. The building block exists: the roles `Wildcard`, `WildcardExcept` and `WildcardReplace`, with core kinds of the same names. A dialect declares an expression form that starts with `*`; `parse_item` tries it before the bare `*`, and it wins only if it matches in full.
- **Written equality.** Redundant parentheses are dropped: `(a + b) - c` equals `a + b - c`, and `a - (b - c)` keeps its nesting. `ORDER BY` and `LIMIT` after a set operation belong to the whole `Query`.

Shape contracts of the new kinds (trivia apart):

- `SubqueryExpr`: `(`, one `Query`, `)`. All required, nothing else allowed.
- `Wildcard`: `*`, then at most one `WildcardExcept`, then at most one `WildcardReplace`; at least one of the two.
- `WildcardExcept`: one or more `NameRef`, with the dialect's words and punctuation.
- `WildcardReplace`: one or more pairs of an expression (or literal token) and then a `NameRef`, with the dialect's words and punctuation.

Tests for each "Done when", with their red runs:

- Corpora: `every_corpus_case_lowers` (`chronicle-benchmark/src/lib.rs`) lowers and visits every ANSI, Postgres and upstream case, and requires no `Other` part in an accepted case. Red with the `BinaryExpression` arm made to panic, and again with it made to return `None`.
- `a + b`: `the_same_expression_in_two_clauses_is_equal` and `written_equality_ignores_spacing_and_redundant_parentheses_only` (`chronicle-ast/src/lower/query_tests.rs`). Red with parentheses kept.
- Visitor: `a_visitor_renames_every_column_and_a_second_visit_finds_only_the_new_names`, with a column in 41 places. Red with `HAVING` left out of the walk.
- Wildcards: `wildcards_keep_their_qualifier_and_exceptions`. Red with the exceptions dropped, and with the qualifier dropped.
- New kinds: `a_subquery_in_an_expression_has_a_kind_of_its_own`, `a_dialect_form_that_begins_with_a_star_wins_over_the_bare_star` (parser) and `a_subquery_in_an_expression_is_an_operand_that_gives_its_query` (views) were red as compile errors. `an_operator_beside_a_subquery_or_a_data_type_is_kept_in_every_dialect` was red with 1 operand for 2 parts.
- Depth: `a_long_chain_needs_no_deep_stack` (200,000 terms) and `a_query_as_deep_as_the_parser_allows_lowers`. The second overflowed the stack for real in Bazel's unoptimised build, so lowering is split into small methods and large values are boxed. The deepest shape measured now needs under 1.5 MB of the 2 MB test-thread stack without optimisation.

Lowering was written before its tests in `query_tests.rs`, so those were shown red by temporary mutations, all reverted, rather than by a first failing run. The place tests still found a bug: `(SELECT 1)` lowered to `Other`.

No snapshot file changed. Tests that pinned `NotChecked` results of lowering were rewritten, or moved to the binder's tests, where the count now lives. 13's binder, CLI and token tests pass with their expectations unchanged.

Counts: `cargo fmt --check` clean; `cargo test --locked` 650 passed, 0 failed, 0 ignored, in 44 test binaries; `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 33 of 33 pass (the new one is `chronicle_ast_doc_test`).

Deviations:

- `TRUE`, `NULL` and `CURRENT_DATE` lower to `ExprKind::Column`, because the grammar reads them as names. This needs a ruling before M22 binds columns.
- `t.* EXCEPT (a)` cannot be declared: D90 lists no place after a qualified star.
- `SelectQuantifier::DistinctOn` has a place, but no grammar produces it yet.
- `WithClause`, `SetOperation`, `SubqueryInFrom` and `SubqueryInExpression` stay as reasons, because their parts have a place but are not bound yet; only the binder makes them.
- `invariants_test` has `timeout = "long"` in `chronicle/BUILD.bazel`. It passed in 267 s of the default 300 s; with Cargo it takes 32 s, against 25 s with 13 alone, because lowering, equality, hashing and printing now do real work on the 200,000-term chains.

### Changes at the merge with 11 (22 December 2026)

- 11 added query-term hooks, which lowering did not know: a dialect's query term became `Other`, and it took the `Query` around it with it. `query_operand` now lowers it to a not-checked body with the dialect's name for it, at its own location, so the rest of a `UNION` stays. Test: `a_dialects_query_term_is_reported_wherever_a_query_stands`, red first with `SERIES 3: [Other]`.
- the shape contracts of this ticket's kinds are in 11's `contract`.

### Changes after the review (22 December 2026)

The round 1 panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-round1-panel/judge.md`) found these; each was fixed test first.

- **Two different not-checked parts were equal (J1).** `NotChecked` keeps the part's tokens and compares them; the binder reports parts as its own `ReportedPart`, which holds a reason and a span. Test: `parts_not_checked_are_equal_only_when_they_are_written_the_same_way`.
- **A table source that holds another dialect construct was reported only in part (J3).** The whole source is reported. Test: `every_token_a_hook_parses_is_reported_at_every_place`.
- **A second clause of one kind replaced the first (J8).** It is kept as a not-checked part. Test: `a_second_clause_of_one_kind_does_not_replace_the_first`.
- **The case of a type's keywords counted (J13).** `CAST(x AS INT)` equals `CAST(x AS int)`; the case of a type's name still counts. Test: `the_case_of_a_types_keywords_does_not_count`.
- **The token check covered only `SELECT`s of the built-in dialects (J9).** It now starts at every query, and a dialect with a hook at each place is checked too.
- Rulings on the deviations above: `NULL`, `TRUE` and `CURRENT_DATE` are 12's; `t.* EXCEPT (a)` and Snowflake's `EXCLUDE` are 03's, so "Done when" is met here by a test dialect.
