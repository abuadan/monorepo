# M20-15 No stack overflow on long input

Type: task
Status: resolved

## Goal

No input aborts the process (R4, D78). Today a `SELECT 1 + 1 + ...` with 50,000 terms aborts `chronicle --compile` with a stack overflow (exit 134), and 100,000 terms abort `--check` and `--project`. An abort cannot be caught, so it would take down the language server (M30). Nested parentheses and prefix chains are already stopped by the nesting limit (`MAX_DEPTH` in `chronicle-parser/src/parser.rs`); left-associative chains are not, because the tree they build is deep while the parse is not. Found by the review panel on 14 December 2026.

## Slice

The same 200,000-term input gives a result or a typed error under `--compile`, `--check` and `--project`, in a test thread with the default stack.

## Touches

- find every recursion over the tree's depth: CST printing (`--compile` fails first), views, lowering, the owned AST's `Drop`, equality, hashing and visitors, and the binder's walks
- **the rule:** a chain of same-level, left-associative operators (`a + b + c`, `x AND y AND z`, `s || t || u`) is one flat n-ary node in the CST and the owned AST, with its operands and operators in order, so its depth does not grow with its length; real nesting (parentheses, subqueries, prefix chains, mixed levels) stays bounded by `MAX_DEPTH` with the `nesting_too_deep` error. Record the rule in design.md's CST section
- every recursion found above stays recursive over the bounded depth; nothing needs an explicit stack
- `chronicle/tests/invariants.rs`: generated long chains for every binary operator level and every dialect

## Done when

Tests first (conventions.md).

- 200,000-term chains of `+`, `AND`, `||` and `=`-chains in parentheses run through every CLI mode and every library layer without aborting, in a test with the default test-thread stack
- `a + b + c` is one flat node with three operands at their exact spans, and nesting past `MAX_DEPTH` is `nesting_too_deep` at the exact span (R8)

## Out of scope

- fuzzing (later)

## Docs

- design.md CST section (the depth rule); roadmap.md known gaps (remove the row)

## Answer

Built test first. Red runs: the views tests and `invariants.rs` failed to compile before `BinaryExpr::operands`, `BinaryExpr::operators`, `SetOperation::operands` and `SetOperation::operators` existed; then, with the flattening in place, temporary mutations, each reverted: with `is_chain_operator` always false, 7 tests failed (3 parser tests, the CLI test, both new invariant tests, a views test; under 16's accounting a nested chain now ends in `nesting_too_deep`); with that and the per-operator nesting count also removed, the CLI test overflowed its stack and aborted (SIGABRT), which is the bug; with set operations never joining a chain, 3 tests failed; without the nesting count for postfix operators and array brackets, their 2 tests failed; with `MAX_DEPTH` at 254, the parenthesis test's exact span failed.

- **The rule.** A chain of same-level, left-associative infix operators is one flat `BinaryExpression` holding its operands and operators in order (`a + b - c` is one node with three operands). `operators_after` in `grammar/expr.rs` joins an operator to the node it built for the previous operator of the same level, through the new `Parser::reopen_last`; `is_chain_operator` says which operators chain (an expression on the right, no private node, neither non- nor right-associative). A tighter level is an operand of its own. Set operations follow the same rule in `parse_set_expression` (`grammar/query.rs`): `a UNION b EXCEPT c` is one flat `SetOperation`.
- **One nesting error.** Everything else that nests counts one level through `Parser::enter_nesting`, the one place `NestingTooDeep` is built, which 16's `ParserApi::wrap` and `Parser::nested` use too: each postfix operator and each non-chaining infix operator in `operators_after`, and each pair of array brackets in `array_brackets` (`grammar/name.rs`). These loops give their levels back with `Parser::leave_nesting_by`.
- **Every recursion stays recursive** over the bounded depth; nothing needed an explicit stack. CST printing, the views, lowering, the catalog's schema changes, the binder, and the owned AST's equality, hashing, `Debug` and `Drop` all run over the long inputs. The owned AST holds no expressions yet (they are `NotChecked` spans), so it had no chain to flatten.
- **Views.** `BinaryExpr::lhs`, `rhs` and `operator`, and `SetOperation::left`, `right` and `operator`, are replaced by `operands` and `operators` (a new `InfixOperator` holds one operator's tokens, so `IS DISTINCT FROM` is one operator); they read wrong on a flat chain, and nothing outside the views' own tests used them (R14). An operator is each run of tokens between two parts of the node (`infix_operators` in `chronicle-views/src/lib.rs`), and a part that is not an expression is not an operand: `x::int`, `x IN (SELECT 1)` and `(SELECT 1) + 1` each have one operand and one operator.
- **Tests.** `chronicle-cli`: `every_mode_runs_a_two_hundred_thousand_term_chain_without_aborting` (200,000-term `+`, `AND`, `||` and parenthesised-`=` chains, a 200,000-query `UNION` chain and one alternating `UNION` and `INTERSECT`, plus `=` nested 200,000 deep, through `--compile`, `--check` and `--project` on the default test thread). `chronicle/tests/invariants.rs`: `a_two_hundred_thousand_term_chain_runs_through_every_library_layer_in_every_dialect` (the same inputs), `generated_long_chains_of_every_binary_operator_level_in_every_dialect_build_shallow_trees` (5,000 terms of every infix operator of every dialect's operator table) and `an_operator_beside_a_part_that_is_not_an_operand_is_kept_in_every_dialect` (a subquery on either side of every infix operator that takes an expression, and a type after every one that takes a type, in every dialect). Every library layer checks that each binary expression has one operator fewer than its parts. Parser: `a_left_associative_chain_is_one_flat_node_with_its_operands_at_their_exact_spans`, `a_chain_of_set_operations_on_one_level_is_one_flat_node`, `a_long_chain_builds_a_shallow_tree`, and nesting past `MAX_DEPTH` as `nesting_too_deep` at the exact span for parentheses, postfix chains and array brackets. Views: `a_chain_is_one_binary_expression_with_every_operand_and_operator_in_order`, its set-operation twin, and `an_operator_beside_a_part_that_is_not_an_operand_is_kept`.
- **Snapshots.** No snapshot file changed. Two inline shape tests changed, because chains are now flat: `ansi_precedence_and_associativity_come_from_the_operator_table` (`1 - 2 - 3` is `(chain 1 - 2 - 3)`, not `(- (- 1 2) 3)`; two cases added) and `intersect_binds_tighter_than_union_and_except_and_each_level_is_left_associative` (`a UNION b EXCEPT c` is one chain).
- **Docs.** design.md, "CST" (the "Chains and depth" item: the rule, what counts against the limit, the views' accessors, the owned AST); roadmap.md "Known gaps" (the M20-15 row removed). The module docs of `grammar/expr.rs` and `grammar/query.rs` describe the flat node.

Deviations, with reasons:

- The views' public accessors were replaced (above), outside the Touches, which do not name `chronicle-views`: a flat node has no single right operand. The review panel (J2) found that the first replacement dropped an operator whose neighbour is not an operand (`x::int` gave no operator, where the deleted `BinaryExpr::operator` gave `::`); it is fixed, and the invariant is now stated over parts, not operands.
- `ParseError` was boxed under 16, for this ticket's stack bound: at `opt-level = 0` an unboxed error made each nesting level too big for `MAX_DEPTH` levels to fit a test thread's stack. See 16's Answer, "Deviations". A compile-time check beside `ParseError` keeps it one pointer wide.
- `::` casts are not chained: `x::int::text` is two nested `BinaryExpression`s, and past 256 casts the parse ends in `nesting_too_deep`, a typed error and no abort. The ticket's rule names left-associative operators, and `::` is one, but its right side is a type, not an expression, and M20-20 replaces it with a Postgres cast hook that gives it its node shape (ruled on the panel's J14; a dated Comment on 20 records it).

After the review panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-16-15-08-panel/judge.md`), fixed test first: J2 (red: the new views test gave `[]` for `x::int` where `["::"]` was expected, and the new invariant test failed on `SELECT x OR (SELECT 1)` in ansi with 0 operators for 1); J7 (red: the new set-operation inputs passed at once, so with `parse_set_expression` never joining a chain, the CLI test overflowed its stack and aborted with SIGABRT, and the invariant test ran past 60 seconds on the deep tree and was stopped; the mutation was reverted).

Counts with 16, 15 and 08 together, before the review: `cargo fmt --check` clean; `cargo test --locked` 621 passed, 0 failed, in 43 test binaries (607 when 16 went green; 11 new here, 3 from 08); `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 31 of 31 pass.

Counts after the review fixes, with 16, 15 and 08 together: `cargo fmt --check` clean; `cargo test --locked` 629 passed, 0 failed, in 43 test binaries (621 before the fixes; 8 new: 5 from 16, 2 from 15, and the authoring kind test, which is 16's); `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 31 of 31 pass.
