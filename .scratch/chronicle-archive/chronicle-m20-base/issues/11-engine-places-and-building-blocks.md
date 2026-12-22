# M20-11 Engine places and building blocks

Type: task
Status: resolved
Blocked by: chronicle-m20-base/16 (10 and 16 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`, `chronicle-archive/chronicle-m20-base/issues/16-harden-hooks.md`)

## Goal

A dialect can add syntax at every place the parser engine offers, with the same guarantees 02 proved for statements, and hooks can call the engine's building blocks (D90). This is what 12 needs to write ANSI as hooks and 03 to port the other dialects.

## Slice

A test dialect adds a hook at each place: a clause in `SELECT`'s slot set, an expression atom, a prefix form, an infix form the table cannot express, a table factor, a join and a query term; each uses `p.expr()`, `p.query()`, `p.name_path()` or `p.data_type()` where its construct contains one.

## Touches

- `chronicle-parser`: the places of D90 (clause slot, expression atom and prefix, infix and postfix, table factor, join, query term) beside the existing statement place; a slot set keyed by the hook type that owns it (`.clause::<H>(slot, After(..))`), with no names
- `ParserApi`: `expr()`, `query()`, `data_type()` as entry points whose content the dialect supplies; emitting core node kinds as well as `node::<H>()`
- statement separators and terminators as typed values a dialect enables; recovery's stop set built from them
- `chronicle-dialect-testing`: a shape contract per core node kind, checked on every dialect the harness runs
- build checks per place, as 02 does for statements: undeclared first words, ambiguity, a type registered twice

## Done when

Tests first (conventions.md).

- for each place, the engine's guarantees (D90) are tested with test hooks: progress at the hook's calls to its parser, balanced events, nesting bounded by the nesting limit through `wrap`, node kinds the dialect allocated, word kinds the grammar chooses (D91), exact spans, recovery on the hook's first words
- an expression hook that recurses through `p.expr()` on deeply nested input ends with `NestingTooDeep`, not a stack overflow, in a test thread with the default stack (design.md, "The parser engine", leaves this recursion to this ticket)
- a test dialect enables `GO` as a batch separator, and recovery stops at it
- a test hook that emits a malformed core node (a `WhereClause` with no expression) is reported by the shape contract
- every built-in dialect's harness and corpus results are unchanged

## Out of scope

- moving ANSI to hooks (12); porting the other dialects (03)

## Docs

- design.md "The parser engine" and "Where the code is today"

## Answer

Built test first. Red runs: `place_tests.rs` did not compile without the API (67 errors: no `.clause`, `.expression`, `.query_term`, `expr`, `query`, `Separator`, ...); the shape-contract test failed with `left: Ok(())` before `check_invariants` used the contracts; the lowering test gave a third statement, an `Error` for `GO`. The guarantees were then checked by temporary mutations, each reverted: without its nesting, `wrap`, `p.expr()`, `p.table_reference()` or an infix hook chain overflows the stack and aborts; an unlimited budget times out; and dropping the no-progress check, the closing of nodes after a failed building block, the check on `wrap`'s kind, the left operand's node, associativity, `FROM`'s stop at a join, the batch line, the declared-word check, the one-registration check, the slot-owner check or the ambiguity check fails its test.

- **Places.** `HookPlace` in `chronicle-parser/src/hook/place.rs`; builder methods `.statement`, `.clause::<Owner>(H, First | After(..) | Before(..))`, `.expression`, `.prefix(level, H)`, `.infix(level, H)`, `.postfix(level, H)`, `.table_factor`, `.join`, `.query_term` on `SyntaxBuilder` and `DialectBuilder`. `Syntax::hooks` replaces `Syntax::statement_hooks`. A slot set is keyed by its owner's type and a clause by its hook's type; `SELECT`'s set belongs to the scaffold marker `ansi::Select` until M20-12. A hook that owns a set parses it with `p.clauses()`.
- **Building blocks.** `ParserApi::expr`, `query`, `data_type`, beside `name_path`; also `operand`, `table_reference` and `clauses` (deviations below). `wrap` takes core kinds and refuses a number the dialect did not allocate.
- **Guarantees at every place** (`place_tests.rs`, each test loops over all nine places): `a_hook_that_consumes_nothing_is_reported_at_every_place_and_the_parse_ends`, `a_hook_that_loops_in_place_ends_at_every_place`, `a_hook_that_skips_to_a_closer_that_never_comes_ends_at_every_place`, `a_hook_that_recurses_through_wrap_hits_the_nesting_limit_at_every_place`, `a_hook_cannot_build_a_node_of_a_kind_the_dialect_did_not_allocate_at_any_place`, `a_hook_chooses_a_words_kind_at_every_place`, `a_hooks_errors_carry_exact_spans_and_its_nodes_close_at_every_place`, `a_building_block_that_fails_leaves_no_node_open_at_any_place`, `recovery_resumes_at_a_hooks_first_words_at_every_place`. Every parse in the file also checks that events balance and the tree is lossless.
- **Recursion through `p.expr()`.** `a_hook_that_recurses_through_a_building_block_ends_with_the_nesting_error` and `an_expression_hook_nested_through_its_node_and_parentheses_ends_with_the_nesting_error`, 100,000 levels, on a thread with the default stack, also under Bazel's unoptimised build.
- **Separators.** `spec::Separator::{Terminator(Symbol), BatchLine(Word)}`, enabled with `.separator(..)`; ANSI enables `;`, and a dialect with no base has none until it enables one. Tests: `recovery_stops_at_a_batch_separator`, `a_batch_separator_stands_between_statements`, `a_batch_word_is_a_name_unless_it_is_alone_on_its_line`, `a_hook_cannot_run_past_a_batch_separator`. `Expectation::StatementEnd` now holds the dialect's separators, so the message names them; ANSI's wording is unchanged. Lowering asks `Parse::is_separator` instead of testing for `;`.
- **Shape contracts.** `contract` in `chronicle-dialect-testing/src/contracts.rs`, applied by `check_invariants` to every parse without errors. Tests: `a_hook_that_emits_a_where_clause_with_no_expression_is_reported`, `every_core_kind_has_a_contract`, `the_ansi_grammar_meets_the_contract_of_every_node_kind_it_emits`. A one-off run over all 652 corpus statements with the four built-in dialects (361 parses without errors) found no violation.
- **Build checks per place.** Undeclared first words, two hooks alike, a hook like a form or operator of its place, a query term hidden by a statement, an unknown level, an unknown neighbour, an unregistered slot owner (new `UnknownSlotOwner`), and a type registered twice.
- **Snapshots.** None changed; no corpus or ratchet file changed.
- **Docs.** design.md "The parser engine" and its "Where the code is today"; two sentences of `chronicle-parser/README.md`.

Deviations, with reasons:

- `ParserApi::operand` (an infix or prefix hook must parse its operand at its own level, which `p.expr()` cannot), `table_reference` (a join hook needs the table it joins) and `clauses` (a slot set needs something to run it) are not named in the ticket.
- An infix or postfix hook's first `wrap` holds the operand on its left; one that opens no node is reported as the new `HookMadeNoNode` (every hook since the review, below).
- `FROM`'s tables and joins are now recovered one by one, as select items are, so that recovery reaches a table factor or join hook. Valid SQL parses as before; after an error in `FROM`, more of the clause is kept.
- An error inside an expression or a table factor is recovered at the item that holds it, not at the next expression hook's first word, which is no safe place to resume.
- A batch word separates only when it is alone on its line, so `go` stays usable as a name. The repeat count of `GO 5` is not read.
- The contracts check which children a node has and how many, not their order.
- The error for an unknown neighbour now reads "there is no clause `x` to place another beside", since a slot set need not be `SELECT`'s.
- First words are still words only: a hook cannot begin with a symbol or a prefixed word. M20-12 adds that, for `[`, `(` and `@stage`.

Counts: `cargo fmt --check` clean; `cargo test --locked` 676 passed, 0 failed, 0 ignored (629 before; 47 new); `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 31 of 31 pass.

### Changes at the merge with 13 and 06 (22 December 2026)

- `contract` has arms for 06's kinds (`SubqueryExpr`, `Wildcard`, `WildcardExcept`, `WildcardReplace`), and `is_expression` no longer lists `ParenthesizedQuery`. No built-in dialect emits the wildcard kinds, so `a_wildcard_has_at_least_one_of_its_parts` checks them with a test dialect.
- a hook's query term in an expression's brackets, `(SERIES 3)`, is a `SubqueryExpr`, like `(SELECT 1)`; `a_query_term_hook_stands_wherever_a_query_does` expects it.
- rulings: hooks that begin with a symbol are 12's; `GO` alone on its line is enough until a T-SQL dialect exists.

### Changes after the review (22 December 2026)

The round 1 panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-round1-panel/judge.md`) found these; each was fixed test first.

- **A hook could leave SQL outside its node (J2).** It was then neither lowered nor reported. A hook must now put everything it consumes in one outermost node it opens itself, at every place, or it is `HookMadeNoNode`. Tests: `a_hook_that_leaves_sql_outside_its_node_is_reported_at_every_place`, `a_building_blocks_node_does_not_stand_for_the_hooks_own`.
- **Two contracts refused valid SQL (J4).** `Query` allows `ORDER BY` and `LIMIT` after brackets, and a literal may be a parameter. Tests: `the_ansi_grammar_meets_the_contract_of_every_node_kind_it_emits`, `a_literal_may_be_a_parameter`.
- **One mistake in brackets in `FROM` gave up to 5 errors (J5).** A comma or a join inside a bracket that the failed item opened is no longer a stop; a clause word is. The select list follows the same rule. Tests: `a_mistake_in_brackets_does_not_resume_at_the_commas_and_joins_inside_them`, `a_clause_after_an_unclosed_bracket_still_parses`.
- **Two more build checks (J6, J7).** A join or clause hook cannot take over a clause or a set operator, and a query term must begin with a reserved word (new `QueryTermNotReserved`). Tests: `a_join_or_clause_hook_cannot_take_over_a_clause_or_a_set_operator`, `a_query_term_must_begin_with_a_reserved_word`.
- D90 now names the three extra entry points (R4) and the place after a star, which 03 builds (R2).
- **After the second judge** (`judge-2.md`, beside `judge.md`): square brackets follow the same recovery rule as round ones (K1); two recovery rules that no test held now have one, `a_mistake_in_a_subquery_is_skipped_up_to_its_end` and a case in the brackets test (K2); a hook that retries after a failed `wrap` is told to wrap everything in the first node it opens (K4, `a_hook_that_opens_a_second_node_after_a_failed_one_is_told_to_use_the_first`); the set-operator check covers the clause hooks of a dialect's query term (K5).
- **After the final doc review** (`.scratch/chronicle-reviews/2026-12-22-docs/findings-m20-round1-final.md`, G1): the reserved-word check asked whether the standard reserves the word, so a query term on `TABLE` built and `(table)` stopped parsing. It asks whether the word can be a name in the dialect. Test: `a_query_term_cannot_begin_with_a_keyword_that_can_be_a_name`.
