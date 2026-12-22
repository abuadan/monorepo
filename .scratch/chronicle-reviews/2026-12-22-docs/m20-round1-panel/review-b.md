# Reviewer B: M20-14, M20-04, M20-13, M20-06, M20-11

Scope: the staged diff in the worktree `m20-round1-integration` (base d572817), all five tickets, against each Done-when, Touches and Docs, the cited decisions, conventions.md and the code.

Method. I read the tickets (and 12 and 18's changed text), the new lowering, binder, engine, hook and contract code, and the changed documents. In a private copy of the tree:

- `cargo test --locked`: 707 passed, 0 failed, 48 binaries. `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo doc --locked --no-deps`: clean. Bazel not run.
- Ran SQL through the built `chronicle` and `acme`, and through a base (d572817) build for comparison.
- A temporary test dialect with hooks at all nine places, with and without `wrap`, lowered and bound.
- A generator of random queries over `ansi`, `postgres`, `snowflake` and `sqlite` (tens of thousands accepted per dialect), checking for tokens in no reference or not-checked part, for `Other` parts, and, with `check_invariants`, for shape violations.
- 28 nesting shapes at the deepest accepted level on a 2 MiB stack at `opt-level = 0`: lower, clone, compare, hash, visit, bind, `Debug`, drop.
- Mutations of the engine against `place_tests`.
- `corpus_report`.

## Summary

The lowering, the binder's count, the stack depth and most of the hook guarantees hold up. In accepted SQL from the built-in dialects I found no dropped token and no unexpected shape.

Three things should be fixed before this lands: the new shape contracts reject valid SQL (B1), the new `FROM` recovery multiplies errors (B2), and a join hook that opens no node loses its syntax without a count (B3).

## Findings

### B1 (bug, M20-11) the shape contracts reject valid SQL

- Evidence: `check_invariants` on a built-in dialect, for SQL with no parse error:

  ```text
  ansi     "(SELECT 1) ORDER BY 1"  malformed Query node: OrderByClause is no part of this kind
  ansi     "(SELECT 1) LIMIT 1"     malformed Query node: LimitClause is no part of this kind
  ansi     "SELECT a FROM t UNION (SELECT a FROM u) ORDER BY 1"   same
  postgres "SELECT INTERVAL $1 DAY" malformed IntervalExpr node: Parameter is no part of this kind
  postgres "SELECT DATE $1"         malformed TypedLiteralExpr node: Parameter is no part of this kind
  sqlite   "SELECT INTERVAL ? DAY"  same
  ```

  In `contract` (`chronicle-dialect-testing/src/contracts.rs`), `K::Query` allows only `WithClause` and one body, but the core grammar puts `ORDER BY` and `LIMIT` in the `Query` node after a bracketed body, and lowering's `query_parts` reads them there. `LITERAL` is `[Number, String]`, but the grammar accepts a parameter.
- Why: `check_invariants` is the public conformance harness. A dialect author's valid fixture now fails on core grammar they did not write. It passed before this diff. It goes against 11's "every built-in dialect's harness and corpus results are unchanged"; fixtures and corpus just hold none of these.
- Fix: add `optional(OrderByClause)` and `optional(LimitClause)` to `Query`; add `Parameter` to `LITERAL`; put these statements in `the_ansi_grammar_meets_the_contract_of_every_node_kind_it_emits`, with a Postgres one for the parameters.

### B2 (bug, M20-11) one mistake inside brackets in `FROM` now gives several errors

- Evidence, base against this diff (`--project`, `ansi` and `postgres` alike):

  | SQL | base | now |
  |---|---|---|
  | `SELECT * FROM (VALUES (1, 'a'), (2, 'b')) AS v (n, s)` | 2 | 5, the last "expected a table reference, found a string literal" |
  | `SELECT * FROM (VALUES (1), (2)) v, t` | 2 | 4 |
  | `SELECT * FROM (a JOIN b ON a.x = b.x) JOIN c ON 1` | 2 | 3 |
  | `SELECT * FROM (a, b)` | 2 | 3 |
  | `SELECT (SELECT 1 FROM , ) FROM x` | 1 | 2 |

- Cause: `parse_from` now recovers per table with `Recover::Item` and `at_table_boundary`. The `(` was consumed before the failure, so `recover_to`, which counts only the brackets it skips, stops at a comma or `JOIN` inside those brackets, and parsing resumes inside them.
- Why: `VALUES` in `FROM` and bracketed joins are ordinary Postgres that does not parse yet, so users will see exactly this. The change is for every dialect, is not in the ticket, and its Answer says only that "more of the clause is kept".
- Fix: make the `FROM` item guard skip to a boundary only at the bracket depth where the guard began. Test the rows above.

### B3 (bug, M20-11 with 06) a join hook that opens no node drops its syntax silently

- Evidence: a join hook `p.expect(LOOSEJ)?; p.table_reference()` with no `wrap`. `SELECT 1 FROM t LOOSEJ u` gives no error, references `t` and `u`, and reports only the select list. `LOOSEJ` is in no part, and the join reads as a comma cross join.
- Cause: the engine reports a missing node only for infix and postfix hooks (`run_hook`, `left_is_loose`). `Lowerer::from` walks `node.children()`, so a keyword left in `FromClause` is never seen.
- Why: R15, and the merge seam: every other place gives an `Other` part for a node-less hook (statement not tried; clause, query term, expression and table factor verified), this one gives nothing. The hook API does not say a hook must call `wrap`.
- Fix: in `run_hook`, report `HookMadeNoNode` at every place when a hook consumed tokens and opened no node. Or have `from` count stray tokens, as `select` does. The engine rule is better: a place test can loop over all nine.

### B4 (bug, M20-06) `NULL`, `TRUE` and `CURRENT_DATE` are columns in the owned AST

- Evidence: `SELECT NULL, TRUE` lowers to two `ExprKind::Column`. `NULL` and `null` are unequal. A `VisitMut` that renames every column also renames `TRUE`.
- Why: 06's goal is that every core construct has its place, and its slice gives a library user a rewriter. D91's fallback: when the dialect does not say what something is, flag it rather than pass it on. The Answer records it and asks for a ruling.
- Fix: see question 9.

### B5 (bug, M20-11) a query-term hook on a non-reserved word takes column names in brackets

- Evidence: `.non_reserved([SAMPLEQ]).query_term(Sample)` builds. `SELECT sampleq FROM t` parses; `SELECT (sampleq) FROM t` and `SELECT f(sampleq) FROM t` fail with "expected an expression".
- Cause: `at_query_words` asks `at_query_term`, and a one-word hook matches in full.
- Why: expression forms promise that a word on its own stays a name (`cast`). No built-in dialect has a query-term hook yet.
- Fix: require a query-term hook's first word to be reserved, at build.

### B6 (bug, low, M20-06) written equality depends on the case of some keywords and not others

- Evidence: `x::INT` != `x::int`; `CAST(x AS DOUBLE PRECISION)` != the lower-case spelling; `EXTRACT(YEAR FROM x)` != `extract(year from x)`. But `DATE '…'` == `date '…'`, `x IS NULL` == `x is null`, and keyword-call and interval words are upper-cased.
- Cause: `TypeName.written` and `Extract.field` keep the source's case.
- Why: D24 written equality is what a `GROUP BY` or duplicate tool on top starts from; keyword case is not a way of writing something differently. (Function and column name case, `COUNT` against `count`, is rightly left to meaning equality.)
- Fix: compare keyword type words and the extract field without case, or say in `Expr`'s doc that case counts.

### B7 (doc, M20-11) design.md contradicts itself on recovery

- Evidence: design.md "The parser engine" still says "recovery synchronises on every hook's first words". The new "**Recovery.**" bullet below says of expression and table-factor hooks "so those hooks' first words are not stops"; prefix, infix and postfix hooks are not stops either.
- Fix: delete the clause from the first paragraph and leave the bullet.

### B8 (test gap, M20-11 and 13)

- `the_ansi_grammar_meets_the_contract_of_every_node_kind_it_emits` checks every kind but not every child a kind can have, which is how B1 got through. The generator above found it in seconds.
- `unaccounted` in `chronicle/tests/lowering.rs` looks only at tokens under `Select` nodes, so an `ORDER BY` or `LIMIT` on a `Query` node (after a bracketed query or a set operation) could be dropped without this test failing. `clauses_after_a_bracketed_select_are_reported` covers the bracketed case. From reading the filter. Fix: walk from the root and list the allowed scaffolding.

### B9 (doc, nit, M20-14) `RETURNING` only partly parses

The Answer says "`RETURNING` parses today". `INSERT INTO t VALUES (1) RETURNING a` does; `RETURNING *`, the common form, gives "expected an expression, found `*`" on `INSERT`, `UPDATE` and `DELETE` under `postgres`. Fix: correct the Answer; README could name `RETURNING *` beside `ON CONFLICT`.

### B10 (nit, M20-11 with 06) a core node spelled a dialect's way is reported as Chronicle's unknown

A clause hook that wraps `SyntaxKind::WhereClause` around `FILT b` is reported as "this part of the SQL is not checked yet" (`Other`), not as the dialect's syntax: `Lowerer::condition` expects the word `WHERE`, and `reason` is `None` for a core kind. Same for a `CastExpr` spelled `TRY_CAST` (by reading). Nothing is lost. design.md says views and lowering read a dialect's spelling of a core construct "for free", which is not so for lowering. Belongs to M20-07; soften the sentence now.

### B11 (nit, M20-04) two user dialects do not chain

`Registry::builtin().with(a).with(b)` does not compile (`Result` has no `with`). `.with(a).and_then(|r| r.with(b))` does. One line in `Registry::with`'s doc would say so.

## Done-when

### M20-14

| Done-when | Verdict | Evidence |
|---|---|---|
| no document says the parser is complete; each claim is a dated number | met | README "Today" and roadmap "Parse coverage"; searched the docs |
| upstream Postgres parsed with the Postgres dialect; ratchet passes | met | `upstream_postgres_is_parsed_with_the_postgres_dialect`; suite passes. `corpus_report`: 20/207, 29/278, 2/40, 5/45, 6/45, 62/615, all matching |
| `cargo test -p chronicle-benchmark` passes | met | part of the 707 |

### M20-04

| Done-when | Verdict | Evidence |
|---|---|---|
| a test-only crate registers a dialect and runs `--check` | met | `acme-dialect/tests/check_command.rs`; ran `acme --dialect ACME` |
| a second `ansi` is an error naming the clash | met | `registering_a_second_dialect_named_ansi_is_an_error_naming_the_clash`, `a_refused_registration_is_the_commands_error` |

### M20-13

| Done-when | Verdict | Evidence |
|---|---|---|
| the slice's query reports 2 parts, by reason and span | met | binder test; CLI output shows the two spans |
| generated test: every significant token of every `SELECT` is in a part | met | `lowering.rs`; my generator agrees. See B8 for tails outside `Select` |
| no pre-M20 milestone named but `NAME_RESERVED` | met | grep over `chronicle*/src` and `tests` |

### M20-06

| Done-when | Verdict | Evidence |
|---|---|---|
| every ANSI and Postgres corpus case lowers without panic | met | `every_corpus_case_lowers`; no panic in the generator either |
| `a + b` in two clauses equal | met | `the_same_expression_in_two_clauses_is_equal` |
| visitor renames every column; second visit finds only new names | met, with B4 | test passes; `walk` takes every struct apart without `..` |
| `* EXCEPT (a)` and `t.*` lower with qualifier and exceptions | partly | only through a test dialect for `EXCEPT`; `t.* EXCEPT (a)` cannot be declared (question 9) |

### M20-11

| Done-when | Verdict | Evidence |
|---|---|---|
| guarantees tested at every place | met | `place_tests`; mutations below |
| deep recursion through `p.expr()` ends with `NestingTooDeep` | met | the two tests named in the Answer |
| `GO` separates, recovery stops at it | met | `recovery_stops_at_a_batch_separator` and its neighbours |
| `WhereClause` with no expression is reported | met | `a_hook_that_emits_a_where_clause_with_no_expression_is_reported` |
| built-in harness and corpus results unchanged | partly | corpus and fixtures unchanged; the harness rejects valid SQL (B1), and errors changed (B2) |

## The brief's questions

1. **Merge seams.** Through hooks that call `wrap`, all nine places are kept and counted with the dialect's reason, including a query term as a subquery in `FROM`, in `IN`, `EXISTS`, `ANY`, a CTE, `CREATE TABLE … AS`, with tails, and in a set operation (reported whole, as any set operation is). Exceptions: B3 (node-less join), B10 (core kind, other spelling).
2. **11's tests.** They do fail. `bump` succeeding at the end of input fails the skip-to-closer test; `bump` accepting a word, or `bump_keyword` making a name, fails the word-kind test; moving an end-of-input or unexpected-token span fails the exact-span test; disabling the no-progress check fails its test.
3. **`operand`, `table_reference`, `clauses`.** All needed: without `operand`, `PRIOR a + b` cannot be `(PRIOR a) + b`, and a join hook or slot owner has no other way to the grammar. Keep. The `FROM` recovery change is wanted for join and factor hooks but is not right yet (B2).
4. **Stack and equality.** All 28 shapes, at the deepest level the parser accepts, ran every operation on a 2 MiB unoptimised thread in `ansi`, `postgres` and `snowflake`. Parentheses and spans in equality are right (`(a + b) - c` flattens, `a - (b - c)` does not, `IN ((SELECT 1))` stays a list). Case: B4, B6.
5. **Counting.** Each clause once, at its own span. By design a clause that holds a subquery gives two parts (`SELECT (SELECT 1)`: two parts with the same span), and `WITH` and set operations give one part for the whole query, so dialect syntax and tables inside them are not listed. `TRIM`, bracketed tails and joins checked.
6. **`run`'s signature.** Acceptable. It keeps the three-line `main`, R4 and R5, and the odd part (`From<Registry> for Result`) is small and documented. The alternative, `run(extra: impl IntoIterator<Item = Dialect>)`, is simpler to read but takes away a caller's choice of registry. See B11.
7. **Numbers.** `corpus_report` matches README and roadmap; 707 tests in 48 binaries matches the roadmap. I did not check "34 Bazel targets".
8. **`timeout = "long"`.** Justified as a measure: 274 s against a 300 s limit is no margin, and another agent saw it time out under load. I did not run Bazel. The slowest test binary in my Cargo run took 33 s. If it grows again, shorten the unoptimised inputs or split the long-chain test out, rather than raising the limit.
9. **Open questions.**
   - `NULL`, `TRUE`, `CURRENT_DATE`: the dialect should say what they are (literal forms or niladic functions) and lowering should give them their own kinds. It is shape work, so a small M20 ticket before 17 and M22-05, or part of M20-12, where ANSI's words become ANSI's data. Do not leave it to the binder to guess from a name.
   - `t.* EXCEPT (a)`: D42 expects dialect spellings to lower into `Wildcard` with a qualifier, and `corpus_report` rejects `name.* EXCLUDE` today, so a place after a qualified star is needed. D90 lists none: it needs your ruling, then M20-12 or 03.
   - No built-in dialect parses `* EXCEPT (a)`: belongs to M20-03 (Snowflake, with `EXCLUDE`). The building block is enough for 06.

## Not checked

- Bazel: build, tests, `BUILD.bazel` correctness, timings.
- 18's ruled sources, beyond reading the added text.
- DDL and DML only through a short list of statements, not the generator.
- Deep trees built by hooks, on the lowering side.
- The builders' one-off comparisons (13 against 13 with 06; the 652 statements).
