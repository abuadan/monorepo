# Reviewer B marks Reviewer A

Each behaviour A claims was run again in my private copy (a probe dialect through the library, and the built CLI beside a d572817 build).

| A finding | Mark | Kind and severity | Overlaps my B |
|---|---|---|---|
| A1 not-checked parts with one reason compare equal | AGREE | right; the most serious finding in either report | none; I missed it |
| A2 a node-less join hook is dropped without a count | PARTLY | right, but the hole is wider than A says | B3 |
| A3 the `Query` contract rejects valid SQL | AGREE | right; the fix is incomplete | B1 |
| A4 a dialect's spelling of a core clause is not lowered | AGREE | right, above my nit; the fix works only for some clauses | B10 |
| A5 a join or clause hook may take over a clause word or set operator | AGREE | right; part of the fix is unneeded | none (B5 is a different gap) |
| A6 two dialects do not chain | AGREE | a nit, not more: `and_then` works | B11 |
| A7 one mistake reported twice after the `FROM` change | PARTLY | ranked too low: it is one case of a wider fault | B2 |
| A8 state text behind the change | PARTLY | doc, nit | none |

## Details

**A1 AGREE.** Confirmed, `==` and hashes both equal: `FROM @alpha` and `FROM @beta`, `QUALIFY x = 1` and `QUALIFY y = 2` (snowflake), `DELETE FROM a` and `DELETE FROM b`, and also `CREATE VIEW v AS SELECT 1` and `CREATE VIEW w AS SELECT 2`. `impl PartialEq for Loc` returns `true` and `NotChecked` derives `PartialEq` over `reason` and `loc`. At d572817 the same derive already made statements and `FromItem::NotChecked` compare by reason; 06 extends it to expressions, table sources, query bodies and clauses, and states "equal when they are written the same way". So it belongs to 06. A's fix is right (`Eq` cannot make such parts unequal to themselves, so they must carry their tokens). The kept text can hold literals: like `Literal::written`, no message may show it, and the new field should say so.

**A2 PARTLY.** The join case is confirmed, with `check_invariants` returning `Ok`. A's "the other places that do not wrap are all reported" is wrong for the **statement** place. A statement hook `p.expect(VAC)?; p.name_path(..)` with no `wrap`: `VAC t` parses with no error, lowers to `Statement::Error`, which the binder skips (`Statement::Error(_) => {}`), so the whole statement is gone and the count is 0. The same inside `SELECT 1; VAC t; SELECT 2`. Here the harness does complain ("`Path` is no part of this kind" on `Root`), but the CLI does not. With `p.query()` in place of the name, the keyword is lost and the harness passes. The statement half predates this diff (statement hooks and `flush` are in d572817); 11's guarantees at every place are what should cover it. A's first fix, `HookMadeNoNode` for a node-less hook at **every** place, is the right one and should not be "preferably"; the second (`from` counting stray tokens) closes only the join.
This also corrects my B3, which said the statement place was not tried: it is silent too.

**A3 AGREE.** Confirmed for the bracketed forms, `INSERT INTO t (SELECT 1) ORDER BY 1`, `CREATE TABLE t AS (SELECT 1) ORDER BY 1` and the `WITH` form. The fix (optional `OrderByClause` and `LimitClause`) is right but A missed the second false positive in my B1: `LITERAL` lacks `Parameter`, so Postgres `INTERVAL $1 DAY` and `DATE $1` are rejected too.

**A4 AGREE.** `FILTERED x = 1` wrapping `WhereClause` gives `where_clause: None` and one `Other` part. The harness passes. I had this as a nit (B10); A's rank is better, since it contradicts design.md and the contracts' own "Keywords and punctuation. They are the dialect's spelling", and M20-12 and 03 build on it. The fix needs care: "skip the keywords, kinds carry the meaning" works for `WHERE`, `HAVING`, `ON`, `GROUP BY` and `ORDER BY`, but not for `LimitClause` (only the words tell the count from the offset), sort direction and nulls, frames or `CAST` style. Either narrow the sentence now and raise it on M20-07, or fix the word-free clauses and say which still need words.

**A5 AGREE.** Confirmed: a join hook on `WHERE` builds, and `SELECT a FROM t WHERE x` then parses with no error as a join, reported as dialect syntax (A says it errors; with my hook it is silently re-read, which is worse). A join hook or clause hook on `UNION` builds and `... UNION SELECT b` errors. A clause hook on `WHERE` or `FROM`, an expression hook on `CASE` and a postfix hook on `AND` are refused. Table-factor hooks on these words did no harm in my probes (a factor is only looked for after `FROM`, a comma or a join), so rejecting them is not needed.

**A6 AGREE.** Confirmed by compiling: no `with` on `Result`; `.and_then(|r| r.with(b()))` works. I would not take question 6's alternative (`with` records the first clash): it makes a registry that holds an error, against R5. Document `and_then` on `Registry::with` and `run`.

**A7 PARTLY.** `SELECT * FROM JOIN` gives 1 error at d572817 and 2 now, confirmed, also `SELECT a FROM JOIN SELECT b`. But A's question 3 calls the recovery change "right in kind" with this as its one cost. The larger cost is in my B2: the per-table guard stops at a comma or `JOIN` **inside** brackets consumed before the failure, so `FROM (VALUES (1, 'a'), (2, 'b')) AS v (n, s)` goes from 2 errors to 5. A's fix (skip the join word) does not touch that. Should-fix at least, with both cases tested.

**A8 PARTLY.** README "statements through typed hooks" is true of the built-in dialects but understates what 11 built; roadmap "typed statement hooks" is in the list of resolved tickets, which 11 is not yet in, so it can wait for the archive step. The third point is right: 14's Slice asks for a pointer to how the numbers are re-run, and roadmap "Parse coverage" has none.

## Where A's report changes mine

- A1 is a real bug I missed. It should rank above everything in my list.
- My B3 is understated: the statement place drops silently too (see A2).
- My B10 should be a should-fix, not a nit (see A4).
- A's tables say M20-11 "harness and corpus unchanged: met" and M20-14 "`RETURNING` parses, as stated". I keep "partly" for the first (the harness rejects valid SQL, A3) and B9 for the second: `RETURNING *` does not parse.
