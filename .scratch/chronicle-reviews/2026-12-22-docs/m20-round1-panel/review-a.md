# Reviewer A: Chronicle M20 round 1 (M20-14, 04, 13, 06, 11)

Scope: the staged diff of `m20-round1-integration` against d572817, reviewed against the five tickets (with the text changed in 12 and 18), the decisions they cite, `conventions.md` and the code.

What I ran, all in a private copy of the tree:

- `cargo test --locked`: 707 passed, 0 failed, in 48 test binaries. `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo doc --locked --no-deps`: clean.
- `corpus_report`, and the built CLI on odd input. A head build of d572817 beside it, comparing `--check` output over about 7,500 mutated fixture lines.
- Probe tests through the library: a test dialect with a hook at each of the nine places (wrapping and not wrapping), written equality, dialect build checks, `GO` input, nesting depth on a 2 MB thread at `opt-level = 0`, and timing of long inputs.
- Temporary mutations of `ParserApi` and `Parser::error` against `place_tests`, reverted.
- `invariants_test` with Cargo at `opt-level = 0`.

I did not run Bazel.

## Summary

The happy paths hold up: the counts and coverage numbers reproduce, nothing I tried overflowed the stack, and the place tests fail when the engine is broken. There are four real bugs, all in 06 and 11 and mostly where they meet:

- Written equality says two different not-checked parts are equal, so `FROM @alpha` equals `FROM @beta` (A1).
- A join hook that opens no node is silently dropped, uncounted (A2).
- The new shape contract rejects valid ANSI, such as `(SELECT 1) ORDER BY 1` (A3).
- A hook that spells a core clause with its own word is not lowered into that clause, against design.md (A4).

I would fix A1, A2 and A3 before committing.

## Findings

### A1. bug (06, D24): written equality treats any two not-checked parts with the same reason as equal

- Evidence: `NotChecked` in `chronicle-ast/src/lib.rs` holds a `reason` and a `loc`, and `impl PartialEq for Loc` is always `true`. So `ExprKind::NotChecked`, `TableSource::NotChecked`, `QueryBody::NotChecked` and `Select::not_checked` compare by reason alone. Run through `lower`:
  - snowflake: `SELECT * FROM @alpha` == `SELECT * FROM @beta` is `true`;
  - snowflake: `SELECT a FROM t QUALIFY x = 1` == `SELECT a FROM t QUALIFY y = 2` is `true`;
  - ansi: `DELETE FROM a` == `DELETE FROM b` is `true`.
- Why it matters: D24 says written equality ignores spans and redundant parentheses, nothing else. The crate docs say "Two values are equal when they are written the same way". `Expr` now hashes and compares, so two different dialect expressions are one key in a `HashSet`, and a later `GROUP BY` or duplicate check built on it would be wrong. This is built-in dialect syntax, not a hypothetical.
- Fix: give `NotChecked` the part's tokens (trivia left out, as `ObjectName::written` is built) and include them in `Eq` and `Hash`. Add a test with two different `@stage` sources and two different `QUALIFY` clauses. Never print the text (R10).

### A2. bug (11 meeting 06 and 13, R15, D2): a join hook that opens no node is dropped without a count

- Evidence: a join hook whose body is `p.expect(&STRAIGHT)?; p.table_reference()`, with no `p.wrap`. `SELECT * FROM t STRAIGHT v` parses with no error, `check_invariants` returns `Ok`, the only not-checked part is the select list, and both `t` and `v` bind as if written `FROM t, v`. `STRAIGHT` appears nowhere.
- Cause: `Lowerer::from` in `chronicle-ast/src/lower/query.rs` walks `node.children()`, so tokens directly under `FromClause` are never looked at, and the hook's `TableReference` reads as a comma table. The `FromClause` contract allows any keyword. The engine reports an unopened node only for infix and postfix hooks (`HookMadeNoNode`, in `run_hook`).
- Why it matters: "Nothing is dropped" (R15) is what 13 and 06 are for, and nothing requires a hook to call `wrap`. The other places that do not wrap are all reported (clause, expression, table factor and query term become `NotChecked`), so this is the one silent hole. 06's "lowering reads each node through a `Cursor` and must use it up" is not true of `from`.
- Fix: in `run_hook`, report `HookMadeNoNode` for a join hook (and preferably for every place) that consumed tokens without opening a node. Also make `from` report any token that is not `FROM` or a comma. Add a non-wrapping hook per place to `place_tests` and to the "nothing is dropped" test.

### A3. bug (11, D90): the `Query` contract rejects valid SQL

- Evidence: `contract` in `chronicle-dialect-testing/src/contracts.rs` has `K::Query => Parts(vec![optional(&[K::WithClause]), one(BODY)])`. `parse_query` calls `engine::parse_query_tail`, which puts `ORDER BY` and `LIMIT` directly in `Query` after a bracketed query or a query term. `check_invariants(ansi, ..)` returns `malformed Query node ...: OrderByClause is no part of this kind` for:
  - `(SELECT 1) ORDER BY 1` and `(SELECT 1) LIMIT 1`;
  - `SELECT 1 UNION (SELECT 2) ORDER BY 1`;
  - `((SELECT 1) UNION (SELECT 2)) LIMIT 1`;
  - `WITH c AS (SELECT 1) (SELECT 2) ORDER BY 1`, `CREATE TABLE t AS (SELECT 1) ORDER BY 1`, `INSERT INTO t (SELECT 1) ORDER BY 1`;
  - with a query-term hook, `SERIES 3 ORDER BY 1 LIMIT 2`.
- Why it matters: any dialect whose fixtures hold such a case fails the harness. The ticket's "every built-in dialect's harness results are unchanged" holds only because no fixture has one. `the_ansi_grammar_meets_the_contract_of_every_node_kind_it_emits` misses it. 13 and 06 handle exactly this shape (`clauses_after_a_bracketed_select_are_reported`, `query_parts`).
- Fix: add optional `OrderByClause` and `LimitClause` to `Query`, and add the SQL above to that test.

### A4. bug (06 meeting 11, D43, D90): a dialect's own spelling of a core clause is not lowered into it

- Evidence: a clause hook `FILTERED expr` that wraps `SyntaxKind::WhereClause`. The parse is clean and the harness passes, but the `Select` has `where_clause: None` and `not_checked: [Other]`. `condition` in `lower/query.rs` does `cursor.expect("WHERE")`. `group_by`, `order_by`, `limit`, `condition` for `HAVING` and `ON`, and `cast`, `case`, `extract` in `lower/expr.rs` likewise require ANSI's words.
- Why it matters: design.md, "The parser engine", says "Hooks emit core node kinds ... as well as their own, so views and lowering read a dialect's spelling of a core construct for free". D43 says a core building block is not the same as ANSI's spelling. The part is counted, so nothing is lost, but M20-12 and M20-03 rely on this. `wildcard` in the same file already does it right ("The words between the parts are the dialect's own").
- Fix: read the clause by its node parts and skip its keywords (kinds carry the meaning), or narrow the design.md sentence and raise it on M20-12 or M20-07.

### A5. bug (11): a join or clause hook may begin with a set operator or a clause word, and takes it over

- Evidence: these all `build()`:
  - a join hook beginning `WHERE`: `SELECT a FROM t WHERE x` no longer has a `WhereClause`, it errors;
  - a join hook beginning `UNION`: `SELECT a FROM t UNION SELECT b` errors;
  - a clause hook beginning `UNION`: the same query errors.
  A clause hook beginning `WHERE`, an expression hook beginning `CASE` and a postfix hook beginning `AND` are rejected.
- Why it matters: the ticket asks for "build checks per place ... ambiguity". The answer's "a hook like a form or operator of its place" compares only within a place.
- Fix: reject join and table-factor first words that begin a clause of a slot set, and join and clause first words that are set operators. Test per pair. (Existing `join_form`s may have the same gap.)

### A6. API (04): registering two dialects does not chain

- Evidence: `Registry::with` returns `Result<Registry, DuplicateDialect>`, and `Result` has no `with`, so `Registry::builtin().with(a()).with(b())` does not compile. A user needs `.with(a()).and_then(|r| r.with(b()))`, which neither README.md nor the `run` docs show.
- Why it matters: D74 makes the custom binary the first route, and a second dialect is the first thing such a user will add.
- Fix: see question 6. At least document `and_then` on `run`.

### A7. nit (11): the new `FROM` recovery reports one mistake twice

- Evidence: `SELECT * FROM JOIN` gives `expected a table reference, found keyword JOIN` and then `expected a table reference, found end of input`. At d572817 it gave only the first. `SELECT a FROM JOIN SELECT ...` behaves the same way.
- Why: `parse_from` recovers the failed first table without skipping the `JOIN` (`Recover::Item` with `at_table_boundary`), then `at_partial_join` parses it as a join.
- Fix: when the table before a join failed without consuming anything, skip the join word, or suppress the join's error at the same place.

### A8. doc (11, 14): state text behind the change

- README.md "Today" says the parser "lets a dialect add statements through typed hooks". After 11 a dialect can add syntax at all nine places.
- roadmap.md "Built and verified" still says "typed statement hooks (SQLite `PRAGMA`)".
- 14's Slice asks the documents to say how to re-run the numbers. roadmap.md "Parse coverage" gives no command (README.md does).

## Done-when

### M20-11

| Line | Verdict | Evidence |
|---|---|---|
| Engine guarantees tested at every place | met, with gaps | Mutations of `bump` at end, `bump` on a word, `bump_keyword`/`bump_name` kinds and `Parser::error` spans each fail a `place_tests` test. Recovery on an expression or table-factor hook is at the item, as documented. No non-wrapping hook is tested (A2). |
| Recursive expression hook ends with `NestingTooDeep` | met | the two `place_tests` recursion tests |
| `GO` enabled and recovery stops at it | met | tests, and my probes (comments, CRLF, inside strings) |
| Malformed core node reported by the contract | met | `a_hook_that_emits_a_where_clause_with_no_expression_is_reported`. But the contracts also reject good SQL (A3). |
| Built-in harness and corpus results unchanged | met | suites and ratchets pass, no accepted list changed |
| Build checks per place (Touches) | partly | A5 |
| Docs | met | design.md both sections; A8 |

### M20-13

| Line | Verdict | Evidence |
|---|---|---|
| The slice's query reports 2 parts, by reason and span | met | `the_select_list_and_the_where_clause_are_reported_as_not_checked` |
| Every significant token of every `SELECT` is lowered or not checked | partly | true for the built-in dialects, not for a dialect with a join hook (A2); the test has no hooks |
| No milestone before M20 in messages, docs or comments | met | only `NAME_RESERVED` |
| Docs: roadmap row removed | met | |

### M20-06

| Line | Verdict | Evidence |
|---|---|---|
| Every corpus case lowers without panic | met | `every_corpus_case_lowers` |
| `a + b` in two clauses is equal under written equality | met | but equality is wrong for not-checked parts (A1) |
| A visitor renames every column | met | test passes; it also renames `NULL` and `TRUE` (question 9) |
| `* EXCEPT (a)` and `t.*` lower to `Wildcard` | partly | `t.*` in every dialect; `* EXCEPT (a)` only in a test dialect, which the Answer says |
| Subquery ruling in Comments | met | `SubqueryExpr`, `Expr::Subquery`, the invariant tightened |
| Docs | met | crate docs and design.md |

### M20-14

| Line | Verdict | Evidence |
|---|---|---|
| No "complete" claim; numbers dated | met | `corpus_report` gives exactly 20/207, 29/278, 2/40, 5/45, 6/45, 62/615. 707 tests in 48 binaries reproduces; 34 Bazel test targets matches the `rust_test` and `rust_doc_test` rules (not run). `ON CONFLICT`, `DISTINCT ON`, `ILIKE` fail and `RETURNING` parses, as stated. |
| Upstream Postgres parsed with `postgres`, ratchet passes | met | |
| `cargo test -p chronicle-benchmark` | met | part of the full run |

### M20-04

| Line | Verdict | Evidence |
|---|---|---|
| A test-only crate registers a dialect and runs `--check` | met | `acme-dialect/tests/check_command.rs` |
| A second `ansi` is an error naming the clash | met | two tests |
| D35 and D27 rulings | carried out | decisions.md and design.md agree; `acme-dialect` has no crate-map row |
| Docs | met | |

## The nine questions

1. **Merge seams.** Hooks that wrap their own kind are reported as dialect syntax, once, at their span, at all nine places, also inside `CASE`, `CAST`, window specs, `ORDER BY`, `LIMIT` and CTAS. Query terms under `ORDER BY` are lowered correctly but rejected by the contract (A3). Non-wrapping hooks are reported, except the join (A2). A hook spelling a core clause lowers to `Other` (A4).
2. **The three tests.** They do fail under mutation. Fine.
3. **`operand`, `table_reference`, `clauses`.** All three are needed for the reasons given, and are small. The `FROM` recovery change is right in kind: it applies to every dialect, keeps more of a broken clause, and I found no change on valid input. It costs one double report (A7). Mutated input also showed later, separate mistakes being reported that were hidden before, which is a gain.
4. **Stack and equality.** No overflow in any of 26 nested forms (subqueries, `FROM`, `WITH`, windows, `CASE`, calls, types, set operations in brackets) from depth 10 to 2000 on a 2 MB thread, unoptimised, through lower, visit, clone, eq, hash, `Debug`, bind and drop. Long flat inputs are linear. Parentheses, spans and operator spellings behave; name and type-name case count, which is consistent with "written". The fault is A1.
5. **Counting.** For the built-in dialects every dropped part is counted once, at its own span. A subquery or dialect part inside a clause is a second entry by design, so a select list that is one subquery gives two entries at one span.
6. **`run`'s signature.** It works and keeps the three-line `main`, but `impl Into<Result<..>>` with a `From<Registry> for Result<..>` is clever for a public entry point, and it pushes A6 on the user. A better shape: `Registry::with` returns `Registry` and records the first clash, and `run(registry: Registry)` (or a `Registry::check`) reports it. Chaining works and `run` takes a plain type. The cost is a registry that can hold a pending error, which `rust-data-types` would question; a `RegistryBuilder` with `build() -> Result` avoids that, at the price of one more call in `main`. I would keep today's `with` only with the `and_then` form documented.
7. **Numbers.** All match (see the 14 table).
8. **`timeout = "long"`.** Justified. With Cargo at `opt-level = 0`, `invariants` took 337 s on my machine (with some other load from my probes), over the 300 s default; the builder measured 267 to 285 s. One test, the 200,000-term chain over every layer and dialect, is nearly all of it. A follow-up could split it into its own target so the other five keep the short limit.
9. **Open questions.**
   - `NULL`, `TRUE`, `CURRENT_DATE` as columns: this is ANSI's grammar not saying what a word is (the fallback "say so rather than guess"). It belongs to M20-12, where ANSI declares them as literal and niladic-function forms. It must land before M22 binds columns, or `SELECT NULL` becomes an unknown column. A `VisitMut` column rename already rewrites `NULL` today.
   - `t.* EXCEPT (a)`: D90 lists no place after a qualified star. It needs a ruling, then a ticket with the first dialect that has it (M20-03 for Snowflake). Snowflake's `RENAME` has no field in `Wildcard` or D42 either, so settle both together.
   - No built-in `* EXCEPT (a)`: not ANSI, so it belongs to M20-03 (Snowflake `EXCLUDE`, `REPLACE`) or the BigQuery dialect. 06's Done-when is met by the test dialect.

## Not checked

Bazel (targets, timeouts, BUILD lints beyond reading two files); `acme` under Bazel; performance benchmarks; DML and DDL lowering beyond what these tickets touch; the views crate beyond the new `Subquery` variant; a line-by-line read of the new tests; the 18 sources ruling beyond that it is recorded.
