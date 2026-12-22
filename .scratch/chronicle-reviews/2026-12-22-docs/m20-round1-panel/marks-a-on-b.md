# Reviewer A marks Reviewer B

Each B finding was checked in my private copy: by probe tests and the built CLI (beside the d572817 build) where it claims behaviour, otherwise by reading the code.

| B | Verdict | B's kind and severity right? | Overlaps my A finding |
|---|---|---|---|
| B1 shape contracts reject valid SQL | AGREE | Yes, must fix. | A3 (B adds parameters) |
| B2 one mistake in brackets in `FROM` gives several errors | AGREE | Yes, must fix. | A7, which I under-ranked |
| B3 node-less join hook drops its syntax | AGREE | Yes, must fix. A statement hook does it too. | A2 |
| B4 `NULL`, `TRUE`, `CURRENT_DATE` are columns | AGREE | A real gap; it needs a ruling on where it is fixed, not a change before commit. | none (my question 9) |
| B5 one-word query-term hook takes a column name | AGREE | Yes. No built-in dialect has one, so should fix. | near A5 |
| B6 equality depends on some keywords' case | AGREE | Yes, low. | none; I missed it |
| B7 design.md contradicts itself on recovery | AGREE | Yes. | none |
| B8 two test gaps | AGREE | Yes. | part of A3 |
| B9 `RETURNING` partly parses | AGREE | Yes, nit. | none; my table was wrong |
| B10 core node spelled a dialect's way is `Other` | AGREE | Nit and M20-07 is better than my ranking. | A4 |
| B11 two user dialects do not chain | AGREE | Yes, nit. | A6 |

## Details

- **B1, AGREE.** All six rows reproduce. `(SELECT 1) LIMIT 1`, `INTERVAL $1 DAY`, `DATE $1` (postgres) and `INTERVAL ? DAY` (sqlite) parse cleanly and `check_invariants` rejects each; `LITERAL` is `[Number, String]`. One wording point: the parameter rows are SQL Chronicle's grammar accepts, not SQL Postgres would (`INTERVAL $1 DAY`), but the grammar and the contract must agree either way. The fix is right.
- **B2, AGREE.** Every row of B's table reproduces, `ansi` and `postgres`, base against now: 2 to 5, 2 to 4, 2 to 3, 2 to 3, 1 to 2. The cause is right: `delimited` restores `self.parens` before the guard recovers, and `recover_to` counts only the brackets it skips. The fix (stop only at the depth where the guard began) is right. The select-list guard already uses `Recover::Item`, so fix it in `recover_to`, not only for `FROM`.
- **B3, AGREE, and it is wider.** `SELECT * FROM t STRAIGHT v` binds `t` and `v` and reports only the select list. B says "statement not tried". I tried it: a statement hook `FROB name` with no `wrap` gives no parse error, lowers to `Statement::Error`, and `bind` skips it (`Statement::Error(_) => {}`), so there are 0 errors and 0 parts not checked. For a hook that consumes only its word (`BARE`), `check_invariants` also passes. So the CLI path would report such a statement as clean. On the fix: the engine rule is the right one, since `from` counting stray tokens would not cover statements. It must test "the hook itself called `wrap`", not "some node was opened", because a building block such as `p.table_reference()` opens nodes of its own.
- **B4, AGREE.** `SELECT NULL` and `SELECT null` are unequal, and the column walk reaches them. The builder reported it and asked for a ruling, so it belongs in the judge's list of rulings. I prefer B's "literal forms or niladic functions", in M20-12 or a small ticket before M22 binds columns.
- **B5, AGREE.** With a non-reserved one-word query-term hook, `SELECT sampleq FROM t` reads a column, while `SELECT (sampleq) FROM t` and `f(sampleq)` become subqueries. My hook consumed only the word, so I saw no error, only a changed meaning; with a hook that needs more, B's error follows. The fix (require a reserved first word) is right and small. It could go with A5's build checks.
- **B6, AGREE.** `x::INT` and `x::int`, the `CAST` spelling and `EXTRACT(YEAR ...)` compare unequal; `DATE` and `IS NULL` compare equal. My question 4 said name and type-name case "is consistent with written"; for keyword type words and the extract field that was too generous. Fix with care: fold keywords only, not a quoted type name.
- **B7, AGREE.** "recovery synchronises on every hook's first words" and the "**Recovery.**" bullet both stand in "The parser engine". Delete the clause.
- **B8, AGREE.** The `Query` gap is what let A3 and B1 through. `unaccounted` filters on `SyntaxKind::Select` (by reading). Neither gap covers A2/B3: that needs a node-less hook in `place_tests` and in the "nothing is dropped" test.
- **B9, AGREE.** `RETURNING *` fails on `INSERT`, `UPDATE` and `DELETE` under `postgres`; `RETURNING a` parses. My M20-14 row accepted "`RETURNING` parses, as stated" without trying `*`.
- **B10, AGREE (= A4).** Same facts. B is right that owning lowering is M20-07's (D21), so what this change should do is soften the design.md sentence. I would lower A4 from "bug" to "doc, should fix", with the behaviour noted on M20-07.
- **B11, AGREE (= A6).** Same. A doc line with `and_then` is enough for now.

## Corrections to my own report

1. **A7 is mis-ranked and too narrow.** It is one case of B2. My question 3 said the `FROM` recovery change "costs one double report"; that is wrong. Treat B2 as must fix and drop A7 into it (the `FROM JOIN` double report is a second, smaller cause).
2. **A2 understates the hole.** It says the other places that do not wrap are all reported. A statement hook is not (see B3).
3. **A3 is incomplete.** Add B1's `Parameter` case.
4. **A4 is over-ranked** (see B10).
5. **M20-14 table:** "`RETURNING` parses" holds only for a column list.

## What B missed (from my report)

- **A1:** written equality treats any two not-checked parts with the same reason as equal (`FROM @alpha` == `FROM @beta`, two different `QUALIFY` clauses). B's question 4 says equality's case is the only problem. This is the most serious thing B does not have, and I would fix it before commit.
- **A5:** a join or clause hook beginning with a set operator or a clause word builds and takes the word over.
- **A8:** README.md and roadmap.md still describe hooks as statement-only.

## Before commit, on both reports

A1, A2 with B3, A3 with B1, and B2.
