# Doc review: M20 round 1 (M20-14, 04, 13, 06, 11)

Change review, 22 December 2026, of the uncommitted diff of the worktree `m20-round1-integration` against d572817. `findings.md` in this folder is an earlier review. Nothing was edited.

**Scope.** decisions.md (D27, D35); design.md (crate map, dependencies, "The CST", "The owned AST", "The parser engine", "Your own dialect without a release"); roadmap.md ("Where we are"); README.md ("Today"); `chronicle-parser/README.md`; `chronicle-benchmark/README.md`; tickets 04, 06, 11, 12, 13, 14, 18. Compared with D2, D21, D24, D27, D35, D42, D43, D58, D73, D74, D78, D82, D86, D90, D91, R4, R14, R15, the fallbacks, GLOSSARY.md, the M20 spec, tickets 03, 07, 17, 19, 20, 21, M22-01 and M22-08, and the code. The coverage numbers and the four "does not parse / parses" claims were re-run. No `file:line` citation was found. `acme-dialect` carries R4's line, and every scaffold marker has R14's form.

## Needs a ruling (a decision is involved)

### F1. D78 says recovery stops at `;`; the code and the parser README say at any separator

- Check: doc against decision; claims match the code.
- decisions.md, D78: "skips to the next `;` or word that starts a statement the dialect knows. A statement starting with an unknown word is skipped whole to the `;`."
- `chronicle-parser/README.md`, "Between statements": "skips to the next separator the dialect enables (`Separator`: `;`, or a batch line such as T-SQL's `GO`)", and then still "skipped whole to the `;`". design.md, "The CST", "Recovery" also keeps `;`. The test `recovery_stops_at_a_batch_separator` stops an unknown statement at `GO`.
- Fix: in D78, say "the next statement separator the dialect enables (`;`, `GO`)" in both sentences; the same in design.md's bullet and the README's second sentence.

### F2. D90 lists four entry points and one nesting bound; the engine has seven and two

- Check: doc against decision.
- decisions.md, D90, "The parser engine": "It offers entry points whose content the dialect supplies: `p.expr()`, `p.query()`, `p.name_path()`, `p.data_type()`", and "nesting bounded by the nesting limit through `wrap`".
- design.md, "The parser engine": "Three more serve a hook's place: `p.operand()` ... `p.table_reference()` ... `p.clauses()`", and "The entry points that can reach a hook again ... count too".
- Fix: if the three stay, name them in D90 and write "through `wrap` and the entry points". D90 also spells the slot owner `AnsiSelect`, while D74, ticket 12 and the code say `ansi::Select`.

### F3. M22-01 still expects M20-18 to freeze a dbt project

- Check: stale references, after the ruling on M20-18's sources.
- Ticket 18, Comments: "no dbt source is needed". Its own Touches still list "compiled dbt projects' `target/run/` (any public project; M22-01 may reuse it)".
- M22-01, Done when: "the project used may be the one M20-18 freezes into the Postgres corpus".
- Fix: drop the dbt and sample-database examples from ticket 18's Touches and point at Comments; in M22-01, say it picks its own project.

## Contradictions with one right answer

### F4. design.md contradicts itself on which first words recovery stops at

- "The parser engine", the guarantees paragraph: "recovery synchronises on every hook's first words". The "Recovery" bullet below it: "An error inside an expression or a table factor is recovered at the item that holds it, so those hooks' first words are not stops."
- The bullet matches the code (11's Answer, Deviations).
- Fix: "recovery resumes at the first words of the hooks that begin a safe place (below)". D90's "recovery at known starts" is right as it is.

### F5. README.md and roadmap.md say hooks add statements only

- README.md, "Today": "lets a dialect add statements through typed hooks". roadmap.md, "Built and verified": "typed statement hooks (SQLite `PRAGMA`)".
- design.md, "The parser engine": "The engine offers every place and entry point above".
- Fix: "add syntax through typed hooks at nine places; the built-in dialects use only a statement hook so far".

### F6. design.md says lowering makes `NotChecked` parts in two cases only; it makes them in more

- design.md, "The owned AST": "Lowering itself makes a `NotChecked` part only for a shape it does not know and for dialect syntax with no lowering."
- `lower_statement` makes `NotCheckedReason::View` and `StatementKind`, and `lower_constraint` makes `ColumnExpression`.
- Fix: limit the sentence to queries, and add that statements beyond queries are still marked in lowering until 17.

### F7. M20-14's Slice asks for a pointer that is missing

- Ticket 14, Slice: README.md and roadmap.md "point at conventions.md's current state for re-running them".
- conventions.md has no such section and no coverage command. README.md gives the command itself; roadmap.md, "Parse coverage", gives none.
- Fix: give the `corpus_report` command in conventions.md's "Verify" item and link to it from both.

### F8. M20-14's Answer claims more for `RETURNING` than parses

- Ticket 14, Answer: "It parses today". `DELETE FROM t RETURNING a` parses under Postgres; `DELETE FROM t RETURNING *` is an error.
- Fix: "`RETURNING` with expressions parses; `RETURNING *` does not". Ticket 20 already owns `RETURNING`; add `*` to its list.

## Smaller

### F9. M20-11's Answer leaves open what has been ruled

- 11, Deviations: "M20-12 or M20-03 needs that for `[`, `(` and `@stage`". The ruling, in 12's Comments: "this ticket, not 03". 11's merge section says so too, so the two parts of one Answer differ.
- Fix: name 12 in the deviation, and in design.md's "First words are words, so a hook cannot yet begin with a symbol".

### F10. New terms are not in GLOSSARY.md

- conventions.md, "Keep the documents current": the glossary is updated "for a new or changed term".
- design.md now relies on *place* (`HookPlace`), *slot set*, *separator* and *batch line*, *query term* and *shape contract*; GLOSSARY.md has none of them.
- Fix: add short entries for these.

### F11. Three gaps found by 06 are recorded only in its Answer

- 06, Deviations: `NULL`, `TRUE` and `CURRENT_DATE` lower as columns ("needs a ruling before M22 binds columns"); `t.* EXCEPT (a)` cannot be declared; `DISTINCT ON` has no grammar.
- conventions.md, "One purpose per document": open work belongs in the roadmap and tickets. Ticket 20 owns `DISTINCT ON`; the other two have no owner, and 06 will be archived.
- Fix: rule on an owner for each (the panel gives its view) and add it there.
