# Doc review: M20 round 1 as staged for commit

Change review, 22 December 2026, of the whole staged diff of the main tree (`chronicle-roadmap`) against d572817, text already reviewed in `findings-m20-round1.md` included. Nothing was edited.

**Scope.** decisions.md (D27, D35, D78, D90); design.md (crate map, "The CST", "The owned AST", "The parser engine", "Your own dialect without a release"); roadmap.md ("Where we are", M20's state, "Known gaps"); README.md ("Today"); conventions.md ("Verify"); GLOSSARY.md; the READMEs of `chronicle-parser` and `chronicle-benchmark`; the M20 spec; tickets 03, 07, 12, 17, 18, 19 and 20, M22-01 and M22-02; archived 04, 06, 11, 13 and 14. Compared with D10, D13, D15, D17, D23, D24, D42, D43, D48, D64, D74, D80, D82, D86, D89, D91, R4, R14, R15, the fallbacks, ticket 21, M22-04, M22-07, M22-08, the M26 and later specs, and the code.

## Contradicts the code

### G1. "A query term begins with a word the dialect reserves" is not what the build checks

- Check: claims match the code; flag the unknown.
- design.md, "The parser engine": "A query term begins with a word the dialect reserves (`QueryTermNotReserved`), because a column of that name in brackets, `(series)`, would be read as a query."
- `add_hooks` in `chronicle-parser/src/syntax/compile.rs` tests `words.keyword_class(..) != Some(KeywordClass::Reserved)`. The class says whether the *standard* reserves a word; `Words::is_reserved_as_name` says whether it can be a name. ANSI gives all 376 standard words the class `Reserved` but blocks only its short structural list as names (D82).
- Shown with a test hook on `TABLE` over ANSI's words: the dialect builds, `TABLE t` parses, and `SELECT (table) FROM t`, valid without the hook, fails with "expected a column name, found `)`".
- Ticket 19, Touches, has it wrong the other way: it implies `TABLE` would be refused.
- Fix: ask `is_reserved_as_name` in `add_hooks`, red first with a hook on `TABLE`. Ticket 19's text is then right.

## Needs a ruling

### G2. M20-17 asks for lowering that M20-07, 19 and 21 say comes later

- Check: ticket against ticket.
- 17, Slice: "`GRANT SELECT ON t TO r` and `COMMENT ON TABLE t IS '...'` each lower to their own node". Its Done when: "each statement listed in Touches has a node ... One that no built-in dialect parses yet ... is tested by a test dialect".
- 19, Touches: "lowering is 21: until then each construct is counted as `DialectSyntax`". 07 builds `LowerHook` and is blocked by 17. So in 17 no dialect, a test dialect included, can lower a statement its hook parses.
- Fix, recommended: 17 lowers what the grammar parses today (`INSERT`, `UPDATE`, `DELETE`, `MERGE`, `CREATE TABLE`, `CREATE VIEW`, `ALTER`, `DROP`). For the others it adds the node, its effect and its place in the visitors, tested on values built in the test; 07 and 21 lower to them.

### G3. M20-19 calls standard SQL "statements ANSI lacks"

- Check: ticket against decision.
- 19, Goal: "statements ANSI lacks (D43)". `GRANT`, `REVOKE`, `CREATE SCHEMA`, `CREATE SEQUENCE`, `CREATE FUNCTION`, `TRUNCATE`, `COMMIT`, `ROLLBACK` and `SAVEPOINT` are standard SQL, as are `VALUES` and `TABLE t`. 19 raises the question only for the last two.
- D43: `ansi` "holds only ANSI spellings; every other spelling is a dialect hook". As Postgres hooks, the standard spellings are missing from `ansi` and from every dialect that extends it.
- Fix, recommended: build them in `postgres.rs` now, so 19 need not wait for 12; say "statements the `ansi` dialect lacks today"; and add to 03, which follows 12, that the standard spellings move to `ansi`.

### G4. `CREATE POLICY` is decided but has no ticket

- Check: ticket against decision.
- D15: "`GRANT`, `REVOKE`, `ALTER ... OWNER TO` and `CREATE POLICY` are parsed, the names they mention are bound and policy bodies are type-checked".
- 17 and 19 have `GRANT` and `REVOKE`, and 20 has `OWNER TO`. No ticket names `CREATE POLICY`.
- Fix, recommended: add it to 19 (parsing) and 17 (node, beside `GRANT`).

## One right answer

### G5. Tickets 17 and 19 cite D80 for less than it says

- Check: ticket against decision.
- 17: "`CREATE FUNCTION` (its body one unchecked unit, D80)"; 19: "the body as one unchecked unit, D80".
- D80: "`LANGUAGE sql` and `BEGIN ATOMIC` bodies are checked as SQL. Procedural bodies ... are one unchecked unit for now." The later spec holds that work.
- Fix: "its body kept as one unchecked unit for now; D80's checking of SQL bodies is in the later spec".

### G6. roadmap.md says the coverage counts are fresh and stale

- "Where we are": "Measured on 22 December 2026". "Known gaps": "Corpus acceptance counts are stale."
- Fix: delete the row.

### G7. roadmap.md says 10 "unblocks 04 and 16"

- M20's state says so; the same cell and "Built and verified" list both as built.
- Fix: drop "which unblocks 04 and 16".

### G8. M22-07 describes a gap that M20-17 now closes

- M22-07, Touches: "today `CREATE VIEW` lowers to `NotChecked` and is not a definition ... that goes". 17 now lowers a view with its query, and lands first (M22-02 is blocked by 17).
- Fix: "a view is lowered (M20-17) but is not a definition yet, so reading one gives a false 'no table named'; that goes".

## Smaller

### G9. The AST crate's equality rule leaves out its exceptions

- `chronicle-ast`, `//!`: "redundant parentheses ... do not count". `NotChecked::tokens`: "Brackets count here". `ColumnDef`: columns that differ only in `NOT NULL` or `PRIMARY KEY` are equal.
- Fix: name both exceptions in the `//!`, the second until M20-17.

### G10. The parser README points at the wrong place for errors

- `chronicle-parser/README.md`: "Errors are in `src/error/`". That folder holds only `diagnose.rs`; `ParseErrorKind` is in `src/error.rs`.
- Fix: "Errors are in `src/error.rs`, their diagnostics in `src/error/diagnose.rs`".

## Checked and clean

- Moved tickets: every reference to 04, 06, 11, 13 and 14 outside the archive and the dated reviews still holds; the `Blocked by` lines and spec links resolve.
- No `file:line` citation in the added text. Every code name cited in a live document exists; those missing from the code are in archived Answers that record a deletion or an earlier state.
- `findings-m20-round1.md`: F1 to F11 are applied.
- R4: all library crates carry the line. `acme-dialect` is in the workspace checks and has no crate-map row, as D27 says.
- D42, D78 and D90 agree with design.md on recovery, places, entry points and the wildcard.

## Outcome

22 December 2026: the user ruled "go with your recommendations". G1 to G10 are applied, G1 test first (`a_query_term_cannot_begin_with_a_keyword_that_can_be_a_name`). One addition to G3: 19 and 03 may land in either order, so each says where the standard spellings go if the other has landed first or not.
