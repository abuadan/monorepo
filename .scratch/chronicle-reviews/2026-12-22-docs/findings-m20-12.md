# Doc review: M20-12, ANSI as a dialect

Change review of `526b3a9` against its parent `8cb308f` (the change was already committed, so `HEAD` alone would be an empty diff). Reviewed by the session that wrote the change. **Ruling, 22 December 2026: all eleven fixes applied as proposed.** The findings below describe the text before that.

No two decisions contradict each other. Three findings change what a later ticket builds (F1 to F3), one asks for a decision (F4), and the rest are stale or incomplete text.

## Findings

### F1. No ticket removes `LIMIT` and `RETURNING` from `ansi`, though 27 says 03 does

*Check: doc or ticket against decision; stale references.*

- M20-27, "Touches": "Both stay declared, with their clauses, in `ansi` until 03 removes the leak". Its "Out of scope" says the same: "removing `LIMIT` and `RETURNING` from `ansi` (03)".
- M20-03, "Touches", names only "Postgres's `x::type` cast" under "gating today's leaks", and `STRUCT(..)` and `DATE '..'` under "removing an inherited form". Roadmap.md, "Known gaps", has no row for either clause.
- D43: `ansi` "holds only ANSI spellings; every other spelling is a dialect hook".

27 also expects `OUTSIDE_THE_STANDARD` to shrink "as 03 gates the leaks", but no order between 27 and 03 is stated: both are blocked only by 12.

**Fix.** Add both clauses to 03's Touches and Done when, add a known-gaps row, and add 27 to 03's `Blocked by`. The ANSI corpus case that uses `LIMIT` then needs a ruling in 03, because its accepted-list would change.

### F2. M20-07 does not count ANSI's hooks

*Check: doc or ticket against decision.*

- M20-07, "Done when": "every hook that already exists (SQLite `PRAGMA` and the ported rules) is registered once, with its `LowerHook`".
- D90, "Assembly": "`.statement(P)` needs `P: SyntaxHook + LowerHook`". Since M20-12, `build` in `chronicle-dialects/src/ansi/mod.rs` registers every ANSI construct as a hook.

07 was written when the built-in dialects had one hook. It now has to say what an ANSI hook's `LowerHook` is: whether the lowering of core kinds in `chronicle-ast` moves into it, or a hook with a `core_kind()` is lowered by its kind and needs none.

**Fix.** Add ANSI's hooks to 07's Touches and Done when, with that question for its plan.

### F3. M22 can start before literal words land

*Check: doc or ticket against decision.*

- M20-29, "Goal": "It must land before M22 binds columns." The M20 spec's "Notes" say the same.
- M22's spec, "Notes": "02 restructures binding (after M20-06, M20-17, M20-10 and M21-03)". M22-02 is blocked by M20-17 and M21-03, and M22-05 (columns) by M22-02 and M22-09. None names M20-29, and the spec says "Each ticket's `Blocked by` line is the source of truth".

**Fix.** Add `chronicle-m20-base/29` to M22-05's `Blocked by`, and to the order note in M22's spec.

### F4. The roadmap cites D90 for something D90 does not say

*Check: doc against decision; one purpose per document.*

- roadmap.md, "Where the code differs from the decisions": "literal words are the dialect's data with kinds of their own (D90)", in the "Decided" column.
- D90 has no sentence about literal words. The ruling is in the M20 round 1 panel's `judge.md`, R1, and in M20-12's Comments. M20-29's "Docs" says "D90 or D73 names the table", so the decision is still to be recorded.

**Fix.** Record it now in D73, which lists what is data ("lexing options, words, operator levels, ..."): add literal words, each with a typed meaning. Then cite D73 in the roadmap row and in 29.

### F5. The glossary's "Place" lacks the tenth place

*Check: doc against decision.*

- GLOSSARY.md, "Place": "statement, clause, expression atom, prefix, infix, postfix, table factor, join, query term (`HookPlace`), and, once built, after a star".
- D90, "Places a dialect extends", adds "the whole query (one hook at most, which `p.query()` runs ...)", and `HookPlace` has `Query`. conventions.md asks for the glossary to change with a term.

**Fix.** Add "the whole query" to the entry.

### F6. How nesting is counted is described in four ways

*Check: claims match the code.*

- The code: `ParserApi::wrap` does not count a hook's first `UNCOUNTED_NODES` nodes, and `ParserApi::enter` counts a step only if it goes no further in than the hook's place and the hook has not already counted a level.
- `hook.rs`, module docs, "Bounded nesting": "Each `ParserApi::wrap` and each building block that can contain a hook ... counts against the parser's nesting limit". No longer true.
- design.md, "The parser engine": "nesting through `wrap` and the core grammar's entry points is bounded". There is no core grammar any more.
- design.md, "Chains and depth": "Everything else that nests counts one level against the nesting limit (`MAX_DEPTH`) as it is built, whether the parse recurses (parentheses, subqueries, prefix chains, `wrap` in a hook)", "So every later walk ... can recurse". A hook's first three nested nodes add depth to the tree and count nothing, so the tree can be several times deeper than the limit. It is still bounded, but the sentence no longer proves what it says.
- design.md, "The stack is bounded", is right but incomplete: it does not say that a query term and a type count themselves, or that a hook which has counted a level, such as its brackets, has paid for the step inside them. `enter`'s own doc says both.

**Fix.** Rewrite the module docs from design.md's bullet, add the two missing cases to the bullet, correct "Chains and depth" to say the tree's depth is bounded by a fixed multiple of the limit, and say "wherever a hook can come back to itself", as D90 does.

### F7. M20-03 and the roadmap overstate what the interpreter still serves

*Check: stale references; claims match the code.*

- M20-03, "Goal": "After 12 the interpreter serves only the Postgres, Snowflake and SQLite rules". Its "Touches" say "every rule in `chronicle-dialects` (Postgres, Snowflake, SQLite)".
- roadmap.md's first difference row: "dialect grammar is a `Rule` interpreter linked by name strings".
- The code: only `snowflake.rs` declares rules, `QUALIFY` and the `@stage` source. design.md, "Where the code is today", says so.

**Fix.** Name Snowflake's two rules in both places. M20-28's "porting SQLite's remaining rules, if any (03)" can go too.

### F8. `ansi` reads words it does not declare, and nothing says so

*Check: the fallbacks, "flag the unknown" and "declared or common".*

- D73: "every word comes from a dialect". M20-27 says `OUTSIDE_THE_STANDARD` "holds the words `ansi`'s own hooks still need although the standard lacks them".
- The code: that list has `DATETIME`, `INDEX`, `STRUCT` and `TEMP`. `ansi`'s hooks also read `IF`, `MATERIALIZED`, `QUARTER`, `RENAME`, `REPLACE`, `TARGET` and `WEEK`, which are in neither the list nor the two word files. The builder checks only what a hook begins with, so an undeclared word inside a construct passes unnoticed.

This does not change what parses: a word in a hook is matched by its text. But `Words::is_declared` answers no for a word the dialect's grammar uses.

**Fix.** Have 27 declare all of them and test that every word an ANSI hook reads is declared. Say in design.md that the builder checks first words only.

### F9. LEXING.md's "Where the code is today" introduces an empty list

*Check: stale references.*

- LEXING.md: "These are the departures from the above, each with the ticket that fixes it." Nothing follows.
- M20-12 removed the only item, the `debug_assert` in `Parser::bump`.

**Fix.** Delete the section, or say there are none.

### F10. The roadmap has two rows for one difference

*Check: one purpose per document.*

- "there is no `Lowering`" → "`Lowering` in the AST layer (D90)", M20 (07).
- "lowering has no dialect hooks" → "dialect hooks own lowering (D21)", M20.

The first is what M20-12 left of a longer row. **Fix.** Merge them: `Lowering` in the AST layer, owned by dialect hooks (D21, D90), M20 (07).

### F11. Smaller stale or inexact text

- **`DialectError::NoStatements`.** D74: "must register at least one statement or query term". The message: "a dialect that extends no other dialect must register a statement"; its doc comment says the same. The code accepts a query term. Fix the message and the comment.
- **Recovery.** design.md, "Recovery", and `hook.rs`: the first words of "the statement, query-term, clause and join hooks are stops". `at_query_start` also stops at the query hook's, `WITH` in `ansi`. Add it to both.
- **Lookahead.** `chronicle-parser/README.md`, "Limits": "lookahead is two tokens". That is dispatch (`LOOKAHEAD`); `ParserApi::at_nth` and `at_path_then` look further. Say "dispatch looks two tokens ahead".
- **chronicle/README.md:** "typed hooks at ten places, as its ANSI dialect does for every construct". ANSI's operators, such as `IN` and `IS NULL`, are table entries, and it has no prefix or postfix hook. Say "as its ANSI dialect does for its constructs, beside tables for operators and types".
- **roadmap.md's M20 row** says "a hook can add syntax at nine places" while its "Built and verified" list says ten. Update the row when 12 is resolved.
- **M20-12, "Out of scope":** "gating `::` and `$`". M20-03: "`$` as a word character is done: a declared choice since 22".
- **M20-12, "Answer":** "Built on 22 December 2026, not committed". It is committed as `526b3a9`.
- **M20-17** ("what the core grammar parses today"; "each statement the core grammar parses"): it is `ansi`'s grammar now.
- **`chronicle-dialects/src/ansi/words.rs`, on `NAME_RESERVED`:** "checking the full list is a lint rule (M13)". Lint is M26, and the M13 tickets were deleted.

## What was checked

**In scope, each read in full where it changed:**

| Section | Decisions and tickets it touches |
|---|---|
| decisions.md D74, D90 | D21, D43, D73, D82, D91; M20-07, 12, 28 |
| design.md: crate map rows, "The dialect layer", the builder example, "The parser engine", "Where dialects live" | D27, D43, D73, D74, D82, D90, D91; M20-03, 07, 12, 27, 28 |
| roadmap.md: "Built and verified", "Verification", "Where the code differs" | D73, D74, D82, D90; M20-07, 12, 27 to 29 |
| chronicle/README.md; chronicle-parser/README.md; KEYWORDS.md; LEXING.md | D43, D73, D82, D90, D91; M20-03, 12 |
| M20 spec; M20-12, 27, 28, 29 | D43, D73, D74, D82, D90, D91; M20-03, 07, 19, M22-02, M22-05 |

**Checks that found nothing:** decision against decision; *Replaces* wording; `file:line` citations; dead names in the docs (`CoreClause`, `AnsiSelect`, `ansi_grammar`, `select.rs`), which survive only in M20-12's own account of what it removed; a Chronicle layer naming a dialect in code (`ansi` appears in the parser only in comments, as an example).

**Moved tickets:** none was resolved or archived. M20-12's id was searched for in all of `.scratch/`; hits in the archive and in past reviews are history and stay as they are.

**Not run:** "Rules hold in every crate", since the change adds no crate and edits no R-rule; the corpus checks, which are for a full audit.
