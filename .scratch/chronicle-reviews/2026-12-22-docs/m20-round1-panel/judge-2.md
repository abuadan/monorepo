# Second judge: Chronicle M20 round 1, after the fixes

Checked: the staged tree 68e87f8 against d572817, in a private copy. No file but this one was written in the worktree.

## Verdict

**Ready to commit. There is no must-fix.** J1 to J14, F1 to F10, J15 to J17 and R1 to R4 are done, and the reasons the first judge gave for "no" (J1 to J5) are gone. Valid SQL parses as it did at the base.

Two should-fix items are small and belong in the same change:

- **K1**: J5's fix counts only round brackets, so a mistake inside `ARRAY[...]` in `FROM` still gives more errors than the base did.
- **K2**: two rules of the new recovery code can be deleted without any test failing.

The rest are nits, and one item for M20-17.

## Must-fix

None.

## Should-fix

### K1. A mistake inside square brackets in `FROM` still resumes at the commas inside them

- **Evidence**, errors per build:

  | SQL | base | now | with the fix |
  |---|---|---|---|
  | `SELECT * FROM t JOIN u ON a = ARRAY[1 +, 2, 3] WHERE x = 1 +` (postgres) | 2 | 4 | 2 |
  | `SELECT * FROM t JOIN u ON ARRAY[1 +, 2] = d WHERE x = 1` (ansi) | 1 | 2 | 1 |
  | `SELECT * FROM t JOIN u ON ARRAY[a COLLATE b, c] = d WHERE x = 1` (ansi) | 1 | 2 | 1 |

  In the last row the rest of the statement is skipped at `]`, so a mistake in its `WHERE` is no longer reported; the base reported it.
- **Cause.** `Parser::unclosed_since` and `Parser::recover_to` count `(` and `)` only. This is J5 again, for `[`. It affects only SQL that is already wrong, and only array literals, so I do not call it a must-fix.
- **Fix.** Count open `[` separately, in both functions. While one is open, `next_item` is not a stop. A `)` resets that count, so a `[` that is never closed cannot swallow the `)` of an enclosing subquery. Do not add `[` to the existing count: then it would.
- **Tried**: the table's last column; the parser, AST and dialect tests pass; 68,000 inputs give no change between clean and failing. Against today's tree 32 inputs differ: 10 have fewer errors, 4 more (later mistakes that were hidden), 18 the same number.
- **Red first.** Add the first row (2 errors) and the third (1 error) to `a_mistake_in_brackets_does_not_resume_at_the_commas_and_joins_inside_them`. Today they give 4 and 2.

### K2. Two rules of `recover_to` have no test

- **Evidence.** Each of these mutations passes all 270 parser unit tests:
  - an enclosing `)` no longer ends a skip. The dialect, CLI, binder, AST and benchmark tests pass too, yet the errors of 1,783 of the 68,000 inputs change, by up to 12 more;
  - a `)` skipped by recovery no longer closes the failed item's bracket.
- **Why.** The first rule keeps a mistake in a subquery inside it. The code is right today; nothing holds it there.
- **Fix**, two tests. I ran them: they pass on the tree, and each fails under its mutation.
  - `SELECT * FROM (SELECT a FROM u LIMIT ALL) x WHERE b +`: 2 errors and one `WhereClause`.
  - `SELECT f(a b), c +, d FROM t`: 2 errors.

## Nits

### K3. A doc comment sits on the wrong test

In `chronicle-dialect-testing/src/contracts.rs`, `a_literal_may_be_a_parameter` was inserted between `the_ansi_grammar_meets_the_contract_of_every_node_kind_it_emits` and its doc comment. The new test now begins "ANSI reaches every node kind that is not a dialect's ..." and the old one has no doc. Fix: move the first two lines back. No test applies.

### K4. A hook that retries after a failed `wrap` gets a misleading error

- **Evidence.** A hook whose first `wrap` fails without consuming anything, and which then wraps the whole construct in a second one, is reported as "left SQL outside its node". No SQL is outside it. This happens for a statement, an expression and an infix hook.
- **Cause.** The failed `wrap` leaves an empty node, and `own_node` records that one. The refusal itself is right: the empty node would be lowered as the statement, or would take the infix hook's left operand.
- **Fix.** Say in `ParserApi::wrap`'s doc that a hook chooses with `at` before it opens a node, because a failed `wrap` is still its one node; and word the help "must wrap everything it consumes in the first node it opens".
- **Red first.** In `place_tests`, such a hook, asserting the help text.

### K5. J6's set-operator check covers only hooks in `SELECT`'s slot set

- **Evidence.** A clause *rule* on `UNION` (`select_clause`) builds, and `SELECT a FROM t UNION SELECT b` then fails. So does a clause hook on `UNION` in a slot set that a query-term hook owns: `SER 1 UNION SELECT 2` fails.
- No built-in dialect does either, and M20-03 deletes clause rules. So nothing is needed for rules.
- **Fix**, for slot sets: in `check_dispatch`, run the check for every owner that is `ansi::Select` or a query-term hook.
- **Red first.** The second dialect must fail to build with `AmbiguousForms`.

### K6. M20-13's Answer describes the token check as it was before J9

It says the check "allows only `SELECT`, `FROM` and the commas between tables to stand outside a part". `is_scaffolding` now allows the brackets around a query too, and a dialect with hooks is checked as well. Fix: add both.

### K7. The reviews that the tickets cite are not staged

`findings-m20-round1.md` and the folder `m20-round1-panel/` are untracked, while tickets 03, 06, 11 and 12 point at `judge.md`. Add them to the commit, or those references lead nowhere.

## Other ticket

### K8. M20-17: written equality of `CREATE TABLE`, with `ColumnDef::data_type`

- **Evidence.** These pairs are *equal*, with equal hashes: `(a int)` and `(a int NOT NULL)`; `(a int)` and `(a int PRIMARY KEY)`; `PRIMARY KEY (a)` and `UNIQUE (b)`; `DEFAULT 1` and `CHECK (1)`; `REFERENCES u (x)` and `REFERENCES u (y)`; with and without `IF NOT EXISTS`, `TEMPORARY` or `OR REPLACE`. These are *unequal*: `numeric(10,2)` and `NUMERIC(10, 2)`; `int` and `INT`; a type with and without a comment in it.
- The code that drops them is not from this round, and 06 leaves statements beyond queries to 17.
- **Advice on `data_type`: do not hold the commit for it; give it to 17.** There it becomes `Option<TypeName>`, made by the same `spaced_text` as a cast's type, so a data type has one shape and `visit_type_name` reaches it. Being wrongly unequal is the milder fault; the wrongly equal pairs above matter more, and 17 changes the same code.
- **Fix now, in the ticket.** 17 names the column constraints that are dropped, but not equality, the options of `CREATE TABLE`, the kind of a table constraint or the columns of `REFERENCES`. Add these to Touches, and to Done when: "each pair above is unequal, and two spellings of one type are equal". `ColumnDef`'s doc, "Nothing in it is dropped", is wrong until then.

## Needs a ruling

None.

## Question 1: is each item done?

"Mutation" means I undid the fix in my copy and the named test failed.

| Item | State | Evidence |
|---|---|---|
| J1 | done | 4 mutations (no tokens, tokens joined, each half of a column expression) fail `parts_not_checked_are_equal_only_when_they_are_written_the_same_way`. Equality and hash agree on 35 further pairs |
| J2 | done | 4 mutations fail `place_tests`. All 29 unwrapped or partly wrapped inputs of the first judge's probe are errors at the hook's first word |
| J3 | done | mutation fails `every_token_a_hook_parses_is_reported_at_every_place`; `SRC a + INNERX 3 AS x` is reported whole |
| J4 | done | 2 mutations fail their tests; 16,070 clean generated statements break no contract |
| J5 | done for round brackets | the recovery is the same as the first judge's trial on all 68,000 inputs. Square brackets: K1. Tests: K2 |
| J6 | done | 3 mutations fail its test. A narrow remainder: K5 |
| J7 | done | mutation fails `a_query_term_must_begin_with_a_reserved_word` |
| J8 | done | mutation fails its test. Kept in `Lowerer::select` by node kind, not in `Lowerer::clause` as proposed; equally right, and it covers `FromClause` too |
| J9 | done | the check walks every `Query` and every dialect node, with a dialect that has a hook at each place |
| J10 | done | design.md has the new sentence |
| J11 | done | design.md, README.md and roadmap.md read as asked; roadmap's hook wording was changed now rather than at archiving |
| J12 | done | 14's Answer, README.md and roadmap.md name `RETURNING *` |
| J13 | done | 2 mutations (no upper case, all upper case) fail their tests; `Expr`'s rule is in the crate's `//!` doc |
| J14 | done | both docs show `and_then` |
| J15, J16, J17 | done | in the Touches of 07 and 12 and the Slice of 20 |
| R1, R2, R3 | done | 12 (Touches, Done when, Comments), 03 (Touches, Comments), D90's place after a star |
| R4 | done | D90 names the three entry points, `wrap` and the entry points as the bound, and J2's rule |
| F1 | done | D78, design.md and the parser README all say "separator" |
| F2 | done | with R4; D90 says `ansi::Select` |
| F3 | done | 18 points at its Comments; M22-01 picks its own project |
| F4, F5, F6 | done | design.md, README.md, roadmap.md |
| F7 | done | the command is in conventions.md "Verify"; both documents point there |
| F8 | done | with J12 and J17 |
| F9 | done | 11's deviation and design.md name M20-12 |
| F10 | done | GLOSSARY.md has the six terms |

## Question 2: did the fixes break or miss anything?

- **Comparison with the base**, 68,000 inputs: none went from clean to failing or back. 1,449 have different errors: 702 the same number, 304 fewer, 443 more.
- **The 443 that rose**, sorted by a script, of which I read samples: in 377 a clause or join word stands between the mistakes, and parsing resumed there; in 38 the first mistake's bracket had closed; in 5 the next list item was at the top level; in 8 a later error is repeated once per open bracket; 15 have a comma inside an open bracket. I read all of the last group: the new errors are later mistakes that the base skipped, and some come from commas in `ARRAY[...]` (K1).
- **Cost of recovery.** 15 hostile shapes (unclosed brackets, bad items, nested subqueries, repeated `FROM`, `JOIN`, `UNION`) at three sizes, up to 80,000 repeats: time grows in line with the input, 0.11 s at most. A bracket that is never closed hides the later items of its list up to the next clause word, as documented.
- **Brackets already closed by a recovered inner item** are counted by token, so `g((SELECT f(a FROM t) b, c), d +, e` leaves one bracket too many open and hides the mistake in `d +`. The skip still ends at the next clause. No action.
- **`OwnNode`.** Infix, postfix and nested hooks, `clauses()` inside and outside the node, a swallowed inner error and a refused node kind behave as documented. Retries: K4.
- **Build checks.** All four built-in dialects build. `ASOF JOIN`, `LEFT SEMI JOIN`, `CROSS APPLY`, a `FOR` clause and a `JOIN` clause are accepted. A clause declared by a rule counts: `QUALIFY JOIN` is refused beside a `QUALIFY` rule. `WINDOW JOIN` is refused, and rightly today: with the check removed, `WINDOW w AS ()` fails to parse.
- **`NotChecked::tokens`.** Nothing but equality and hashing reads them. Literals in `DEFAULT`, `CHECK`, `DELETE` and a view reach no message text; the source excerpt shows the user's own line, as before. Lowering 4 MB of `INSERT` takes 0.13 s in a release build and grows in line with the input.
- **Type words.** `text`, `varchar`, `integer`, `timestamp with time zone`, `double precision[]` and `struct<...>` are equal in either case. `jsonb` and `variant` are not, because no dialect spells them as types yet, so they are names.

## Question 3: the round as a whole

| Ticket | Done when | Evidence |
|---|---|---|
| 04 | met | the `acme` binary parses `ANVIL x` with `--dialect acme` and lists `acme` last; a second `ansi` is refused by name (test) |
| 06 | met | corpora, `a + b`, visitor and wildcard tests pass; the wildcard line by a test dialect, as R3 rules |
| 11 | met | `place_tests` cover all nine places; contracts and separators are tested; corpus lists unchanged |
| 13 | met | the CLI prints 2 parts, `nonexistent` and `WHERE zzz = 1`, exit 0; no token dropped in 16,070 generated statements; the only old milestone left is `NAME_RESERVED`'s M13 |
| 14 | met | `corpus_report` gives 20/207, 29/278, 2/40, 5/45, 6/45 and 62/615, as in the documents |

The other numbers match too: 718 tests in 48 binaries; 34 Bazel test targets (27 `rust_test`, 7 `rust_doc_test`). The tickets keep `Status: open`, and roadmap.md does not list them as built, until they are archived.

## What I ran

- `cargo test --locked`: 718 passed, 0 failed, 48 binaries.
- On the worktree, with my own target directory: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo doc --locked --no-deps` with warnings as errors: clean.
- 22 mutations of the fixes: 20 fail a test, 2 survive (K2).
- The first judge's generator output (48,000) and mutated inputs (68,000), base build against this tree, and its two hook probes; my own probes for retries, build checks, equality and time.
- Trials of K1's fix and K2's tests, in my copy only.

## Not checked

- Bazel: I read the coordinator's log (34 of 34 pass) and did not run it.
- Stack depth in an unoptimised build.
- Memory use of the kept tokens; only time was measured.
- K4's and K5's fixes were not tried.
- 18's sources beyond the recorded text.
- The 443 rises one by one: only the group of 15 was read in full.
