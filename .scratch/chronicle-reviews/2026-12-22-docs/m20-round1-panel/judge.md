# Judge: Chronicle M20 round 1 review panel (M20-14, 04, 13, 06, 11)

I checked the findings against the uncommitted diff of the worktree `m20-round1-integration` (base d572817), in a private copy of the tree.

What I ran:

- `cargo test --locked`: 707 passed, 0 failed. `corpus_report`: every number matches README.md and roadmap.md.
- A probe dialect with 32 hooks: wrapped, not wrapped, partly wrapped, and building core kinds, over all nine places. Each run lists the tokens that lie in no bound reference and no not-checked part.
- A generator of 48,000 statements (queries, DDL and DML) over the four built-in dialects. About 16,000 parse cleanly; those were checked against the shape contracts and for dropped tokens.
- The same statements plus 20,000 mutated ones, parsed by the d572817 build and by this diff, with every error compared.
- Three engine mutations against `place_tests`.
- A trial of the fixes for J2 to J5 in a second copy. With J2, J4 and J5 applied, all 707 existing tests pass. With J3 added, the AST, binder, CLI project and facade lowering tests I re-ran pass.

"FROM recovery" below means the change in `parse_from` that recovers table by table. No file but this one was changed.

## 1. Must-fix before commit

### J1 (A1) UPHELD. Two different not-checked parts compare equal

- **Verified**, `==` and hash both: `FROM @alpha` and `FROM @beta`; `QUALIFY x = 1` and `QUALIFY y = 2`; `DELETE FROM a` and `DELETE FROM b`; `CREATE VIEW v ...` and `CREATE VIEW w ...`; and, found by neither reviewer, `CREATE TABLE t (a int DEFAULT 1)` and `... DEFAULT 2`.
- **Cause.** `NotChecked` holds a reason and a `Loc`, and `Loc` always compares equal.
- **Why.** D24's written equality ignores spans and redundant parentheses, nothing else. 06 states "equal when they are written the same way", and a `HashSet<Expr>` now merges different expressions. Statements already compared this way at the base; 06 extends it to expressions, sources, bodies and clauses.
- **Fix.** Give the AST's `NotChecked` the part's significant tokens and include them in `Eq` and `Hash`.
  - Keep them as a list, or joined with a separator. `written_text` joins with nothing, so `a b` and `ab` would be equal. Upper-case `Keyword` tokens.
  - The binder also builds `NotChecked` values, from a clause's reason and location only, and has no tokens to give. So the binder needs its own type for a reported part (reason and location), made from the AST's. Do not make the tokens optional (R14).
  - The tokens can hold literals. Document, as for `Literal::written`, that no message shows them (R10).
- **Red first.** In `query_tests.rs`: two `@stage` sources and two `QUALIFY` clauses are unequal, and the same part with other spacing is equal.

### J2 (A2 + B3, wider) UPHELD. A hook can leave SQL outside its node, and it is dropped or misread

- **Verified.** No parse error in any of these:

  | Hook shape | Example | Result |
  |---|---|---|
  | join, no node | `t LJN u` | `LJN` in no part; reads as a comma join |
  | statement, no node | `LST t`, `LSTW` | whole statement gone, count 0; `LSTW` also passes the harness |
  | statement calling `p.query()` | `LSTQ SELECT a FROM t` | `LSTQ` in no part, harness passes |
  | **node around only a part** (new) | `HST t`, `FROM HTF 3`, `t HJN JOIN u` | the word before the node is in no part, harness passes |
  | **prefix hook, no node** (new) | `a + LPR b` | lowers as the operator `+ LPR`; no `Other` part |

- So "the other places are all reported" (A) is wrong, and so is a rule that only asks whether a node was opened (both reviewers' fix): the fourth row opens one.
- **Fix, in the engine.** A hook that returns `Ok` must have put everything it consumed inside one outermost node, opened by its own `wrap`.
  - `ParserApi::wrap` records the parser's position before and after the hook's first outermost node. `run_hook` fails with `HookMadeNoNode` unless those equal the positions before and after the whole hook. This also replaces `left_is_loose`.
  - Nodes a building block opens do not count.
  - Reword `HookMadeNoNode`'s doc and message, which speak only of "the operand on its left".
  - State the rule in the `SyntaxHook::parse` and `hook.rs` docs, and in design.md.
- I tried it: every row above, and all 29 such inputs I tried, become errors at the hook's first word. No existing test or built-in hook breaks it.
- M20-12 is not blocked. A bare literal stays a single token, but it is the engine's, not a hook's.
- `from` counting stray tokens, the other fix offered, covers only the join.
- **Red first.** In `place_tests`, over all nine places: a hook with no node, and a hook whose first word is outside its node.

### J3 (judge, new) UPHELD. A table source that holds a dialect expression is reported only in part

- **Verified** with correctly wrapped hooks. A table factor builds the core kind `TableSource` around `SRC expr`, and an expression hook parses `INNERX 3`. `SELECT * FROM SRC a + INNERX 3 AS x` parses, passes the harness, and reports `*`, `INNERX 3` and `AS x`. `SRC a +` is in no part.
- **Cause.** `Lowerer::table_not_checked` takes the reason *and the location* of the outermost dialect node inside the source. The base did the same, but 11 lets a hook reach it. No built-in dialect does today: Snowflake's stage source is only its token.
- **Why.** R15, at the seam between 11 and 06.
- **Fix.** Keep the reason, but report the whole source: `self.not_checked(reason, node)`. Tried; the tests I re-ran pass.
- **Red first.** The SQL above, in the facade's `lowering.rs` with a test dialect.

### J4 (A3 + B1) UPHELD. The shape contracts reject valid SQL

- **Verified.** My generator found exactly two faults in about 16,000 clean parses:
  - `Query` allows no `OrderByClause` or `LimitClause`: `(SELECT 1) ORDER BY 1`, and `SER 3 ORDER BY a LIMIT 2` with a query-term hook;
  - `IntervalExpr` and `TypedLiteralExpr` allow no `Parameter`: `INTERVAL ? DAY`, `DATE $1`.
- **Why.** `check_invariants` is the public harness, so a dialect author's valid fixture fails on core grammar they did not write (D90).
- **Fix.** Add the two optional clauses to `Query`, and `Parameter` to `LITERAL`. Tried: both faults are gone.
- **Red first.** Add the SQL to `the_ansi_grammar_meets_the_contract_of_every_node_kind_it_emits`, and a Postgres test for the parameters.

### J5 (B2; A7 in part) UPHELD IN PART. One mistake in brackets in `FROM` gives several errors

- **Verified** against the base, in every dialect, since `parse_from` is shared:

  | SQL | base | now | with the fix |
  |---|---|---|---|
  | `FROM (VALUES (1, 'a'), (2, 'b')) AS v (n, s)` | 2 | 5 | 2 |
  | `FROM (VALUES (1), (2)) v, t` | 2 | 4 | 2 |
  | `FROM (a, b)` | 2 | 3 | 2 |
  | `FROM (a JOIN b ON a.x = b.x) JOIN c ON 1` | 2 | 3 | 2 |

- **No change on valid SQL.** Over 68,000 inputs, no statement went from clean to failing or back. 608 had different errors, some fewer and some more.
- **Cause.** The `(` was consumed before the failure, and `Parser::recover_to` counts only brackets it skips itself. It stops at a comma or `JOIN` inside them. The select list has had the same fault since before this diff: `SELECT f((1 +), 2, 3) FROM t`.
- **B's fix is incomplete.** "Stop only at the depth where the guard began" would also skip real clauses when a `)` is missing: `SELECT (a FROM t WHERE ...` must still resume at `FROM`.
- **Fix, in `guard` and `recover_to`, for both lists.** Count the brackets the failed item opened and did not close. While any is open, a comma or a join is not a stop; a clause word, a set operator and a terminator still are. Tried, and it gives the last column.
- **Not upheld:** `SELECT * FROM JOIN` (A7) and `FROM , )` (B's last row) go from 1 error to 2. Two tables are missing, and `SELECT , FROM x` has always given 2 in the select list. Leave them.
- **Red first.** The four rows, `SELECT f((1 +), 2, 3) FROM t` with one error, and `SELECT (a FROM t WHERE x = 1 +` with an error in `WHERE` too.

## 2. Should-fix now

### J6 (A5) UPHELD IN PART. A join or clause hook can take over a clause word or a set operator

- **Verified.** A join hook on `WHERE` builds, and `SELECT a FROM t WHERE x` then parses cleanly as a join. A join hook or a clause hook on `UNION` builds, and `... UNION SELECT b` then fails.
- Not needed for table factors: a factor on `WHERE` did no harm (B's mark is right).
- **Fix.** At build, refuse a join hook whose first word begins a `SELECT` clause or is a set operator, and a clause hook whose first word is a set operator. Use `AmbiguousForms`. 11's Touches ask for ambiguity checks per place.
- **Red first.** One build test per pair.

### J7 (B5) UPHELD. A query-term hook on a non-reserved word takes column names in brackets

- **Verified.** With `SQ` not reserved, `SELECT sq FROM t` parses; `SELECT (sq) FROM t` and `f(sq)` fail.
- **Fix.** Refuse at build a query-term hook whose first word the dialect does not reserve. M20-12's query terms (`SELECT`, `VALUES`, `TABLE`) start with reserved words; if a dialect needs another, that is a new decision.
- **Red first.** The build test.

### J8 (judge, new) A second core clause replaces the first in lowering

- **Verified.** A clause hook that builds a second `SelectList` makes `SELECT a FROM t CSL b` report `CSL b` only: `a` is gone. A second `FromClause` loses its keyword. The harness reports both trees, the CLI does not.
- **Fix.** In `Lowerer::clause`, return `None` when the place is already filled, so the second clause becomes a not-checked part. For `FromClause`, also when `from` already ran.
- **Red first.** That SQL in `query_tests.rs`.

### J9 (B8) UPHELD. Two tests are too narrow

- The contract test covers kinds, not the children a kind may have. J4 adds the missing cases.
- `unaccounted` in `chronicle/tests/lowering.rs` looks only under `Select` nodes and only at built-in dialects.
- **Fix.** Walk from each `Query`, allowing its brackets, and add a dialect with a wrapped hook at each place. My version of this check found J2, J3 and J8.

### J10 (A4 + B10) UPHELD as a doc fault. A dialect's spelling of a core clause is not lowered into it

- **Verified.** `CWH c` building `WhereClause`, `CLIM 2` building `LimitClause` and `CTC a AS int` building `CastExpr` are all reported as `Other`. Nothing is lost. `JoinClause`, `BinaryExpression`, `PrefixExpression` and `PostfixExpression` do lower.
- **Fix now.** design.md, "The parser engine": replace "so views and lowering read a dialect's spelling of a core construct for free" with "so the typed views read a dialect's spelling of a core construct; lowering does so only where the node kinds alone say what each part is, and reports the rest as not checked until M20-07". The behaviour is J15.

### J11 (B7; doc review F4, F5, F7; A8) UPHELD. State text behind the code

- design.md: delete "recovery synchronises on every hook's first words", which the "Recovery" bullet contradicts.
- README.md "Today": hooks add syntax at nine places, not statements only.
- roadmap.md "Parse coverage": say how to measure again, as 14's Slice asks.
- roadmap.md "Built and verified" lists resolved tickets, so its hook wording can wait for archiving.

### J12 (B9, F8) UPHELD. `RETURNING` parses only in part

- **Verified** under Postgres: `RETURNING a` parses; `RETURNING *` fails on `INSERT`, `UPDATE` and `DELETE`.
- **Fix.** Correct 14's Answer, and name `RETURNING *` beside `ON CONFLICT` in README.md. The grammar belongs to M20-20 (J17).

## 3. Nits

### J13 (B6) UPHELD IN PART. Keyword case counts in some places

- **Verified.** `CAST(x AS INT)` and `CAST(x AS int)` differ, while `DATE '1'` and `date '1'` are equal. The type words are `Keyword` tokens in the tree; the `EXTRACT` field is an `Identifier`.
- **Fix.** Upper-case only `Keyword` tokens in `spaced_text`; never a type's name. For the `EXTRACT` field, say in `Expr`'s doc that case counts, as for any name.

### J14 (A6 + B11) UPHELD. Two user dialects do not chain

- **Verified** by reading: `Registry::with` returns a `Result`, and neither it nor `run` mentions `and_then`.
- **Fix.** One line in both docs: `.with(a).and_then(|r| r.with(b))`.

## 4. Belongs to another ticket

- **J15 (A4, behaviour): M20-07.** Add to Touches: "a core kind built with a dialect's own words (`WhereClause`, `GroupByClause`, `CastExpr`) lowers through its hook's `LowerHook`; today `Lowerer::condition` and its neighbours expect ANSI's words and report `Other` (M20 round 1 review, J10)". Skipping the words in lowering, A's fix, is not enough: in `LimitClause`, sort direction and frames only the words carry the meaning.
- **J16 (question 8): M20-12.** Add to Touches: "when the ANSI grammar tests move, give the 200,000-term chain test its own Bazel target, so `invariants_test` drops `timeout = \"long\"`".
- **J17 (B9): M20-20.** Add to the Slice's list: "`RETURNING *`".

## 5. Rejected

- **A2's "the other places that do not wrap are all reported"**: false for statements, for partly wrapped hooks and for prefix hooks in a chain (J2).
- **A7 as a fault of its own, and B2's `FROM , )` row**: two missing tables, two errors (J5).
- **A5's check for table factors**: no harm found (J6).
- **A's alternative for question 6**, a registry that records its first clash: it admits an invalid value (R5).
- **B6's folding of the `EXTRACT` field**: it is a name in the tree, and D24 leaves name folding to meaning equality (J13).

## 6. Needs the user's ruling

### R1 (B4, F11). `NULL`, `TRUE` and `CURRENT_DATE` lower as columns

`SELECT NULL` and `SELECT null` are unequal, and a visitor that renames columns renames `NULL`.

- **(a) M20-12 declares them as ANSI's data (literal words, functions without brackets), and lowering gives them their own kinds. Recommended.** It must land before M22 binds columns, and it follows the fallback "when the dialect does not say what something is, say so".
- (b) A small ticket of its own in M20, if 12 is thought too large.
- (c) Lowering compares the names. This puts dialect words in a layer that may hold none (D90).

### R2. `t.* EXCEPT (a)` cannot be declared

D42's `Wildcard` has a qualifier, but D90 lists no place after a qualified star.

- **(a) Add a place to D90, "after a star", serving both `*` and `t.*`, built in M20-03 with Snowflake's `EXCLUDE`. Recommended.** One place for both forms avoids two mechanisms.
- (b) Build it in M20-12, with ANSI's select list. Earlier, but no ANSI construct uses it.
- (c) Leave it until a dialect needs it. Snowflake already does: the corpus case `name.* EXCLUDE department_id` fails today.

Snowflake's `RENAME` has no field in D42's `Wildcard`; settle it in the same change.

### R3. No built-in dialect parses `* EXCEPT (a)`

- **(a) Accept 06's Done-when as met by its test dialect, and give Snowflake's `EXCLUDE` and `REPLACE` to M20-03 with R2. Recommended.** The form is not ANSI, so ANSI must not have it (D43).
- (b) Add it to Snowflake now, through the `Rule` interpreter M20-03 deletes.

### R4 (F2). D90 names four entry points; the engine has seven

- **(a) Keep `operand`, `table_reference` and `clauses`, and name them in D90, with nesting bounded "through `wrap` and the entry points". Recommended.** `PRIOR a + b`, a join's table and a slot set cannot be written without them. Add J2's rule to the same sentence of guarantees.
- (b) Remove them. Those hooks could then not be written.

## The nine questions

1. **Merge seams.** Fully wrapped hooks with their own kind are counted once with the dialect's reason. Faults: J2, J3, J8; wrong reason: J10.
2. **The three tests.** They fail when they should: I let `bump` succeed at the end, let it take a word, and moved the end-of-input span, and the matching test failed each time.
3. **The three extra entry points** are needed (R4). The `FROM` recovery is right in kind, but not inside brackets (J5).
4. **Stack and equality.** I found no overflow, and both reviewers measured depth; I did not repeat that. Parentheses and spans are right; J1 and J13 are not.
5. **Counting.** For built-in dialects every token of a query is in a bound table or a part, apart from `SELECT`, `FROM`, commas and outer brackets. `CREATE TABLE`'s own words are not counted, as before (M20-17).
6. **`run`'s signature.** Keep it: it is documented and keeps the three-line `main`. Add J14's line.
7. **Numbers.** All match. I did not count the Bazel targets.
8. **`timeout = "long"`.** Justified by the reported 274 s against a 300 s limit. J16 removes the need.
9. **Open questions.** R1, R2 and R3.

## How each reviewer performed

- **A** found the most serious fault (J1) and the build checks (J6), and corrected its own report openly in its marks. Weak spots: it under-ranked the recovery fault, and claimed all other unwrapped places were reported.
- **B** had the best method, a generator, which found both contract faults and the recovery table. It also found J7. It missed J1, and in its report said it had not tried the statement place.
- **Both** tested only fully wrapped or fully unwrapped hooks, so both missed partly wrapped hooks (J2), J3 and J8.

## Verdict

The round is sound in substance: the counts, the coverage numbers and the lowering of built-in dialects hold up, and valid SQL parses as before. It is **not ready to commit** until J1 to J5 are fixed. J1, J2 and J3 break what 06, 11 and 13 promise, J4 fails correct dialects, and J5 is a regression every user sees. J6 to J12 are small and belong in the same change. J2 and J5 were tried together and break no existing test. R1 to R3 do not block the commit; R4 is a wording change to D90.

After the fixes, re-run `cargo fmt --check`, `cargo test --locked`, clippy, `cargo doc` and `bazel test //rust/crates/...`.

## Not checked

- Bazel, clippy, `cargo fmt` and `cargo doc`: not run by me; both reviewers report the Cargo ones clean.
- Stack depth in an unoptimised build, and timing on long inputs.
- J1's fix was not tried, nor were J6 to J8's.
- 18's sources beyond the recorded text, and the doc review's F1, F3, F6, F9 and F10, which I did not rule on.
