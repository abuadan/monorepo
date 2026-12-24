# Document review: M20-33, what an operator means, 24 December 2026

Change review of the uncommitted diff against ea45510: D73 in `decisions.md`, M20-33 (new), M20-03, M20-32 and M20's `spec.md`. Read against D10, D21, D43, D73, D74, D82, D90, D91, D93, R14, the fallbacks, design.md, roadmap.md, GLOSSARY.md, M20-07, 20, 21 and 30, M23's spec, Hardening-20 and 28, and lowering, the operator tables and the operator hooks in the code. Six findings.

1. **Ticket against decision: lowering does read the spelling, in one place.** D73: "lowering reads the meaning, never the spelling". M20-33, "Touches": "the usual meanings stay in `chronicle-ast`, as one list from an operator's place and form to its meaning". They cannot move into the parser, which "holds no SQL words" (D90).
   *Fix:* D73 says what is so: "lowering goes by the meaning; only the list of usual meanings goes by how an operator is written."

2. **Decision against a fallback: a default.** conventions.md, "Fallbacks": "When the dialect does not say what something is, say so. Flag it rather than guess at it, default it or pass it on to a later stage." D73: "The usual meanings [...] are written once for every dialect. A dialect states a meaning only where its own differs." The decision wins, and the user chose it knowingly, but nothing records that it is an exception.
   *Fix:* D73 adds: "This default is deliberate: a dialect that forgets to say its `||` differs is not caught, and its tests must show it."

3. **Ticket against itself: M20-32.** "Touches", the new line: "a table entry that is another spelling of a usual operator says so (`a ISNULL` is `a IS NULL`; 33)". Same section: "lowering is 21: until then each construct is counted as `DialectSyntax`". An entry of the operator table builds a core node and lowers at once.
   *Fix:* the second line begins "lowering of the dialect's own node kinds is 21: until then each of them is counted as `DialectSyntax`", and "Out of scope" says the same.

4. **Ticket against ticket: M20-07.** M20-07, "Touches": "a core kind built with a dialect's own words [...] lowers by its kind, whatever words it was written with". M20-33: an operator's node (`BinaryExpression`, `PostfixExpression`) lowers by the form written in it, also when a hook built it. The kind alone cannot tell `IS NULL` from `IS TRUE`.
   *Fix:* M20-07 adds: "An operator's node is the exception: its meaning comes from its form (33)."

5. **Missing from "Docs": two tables.** roadmap.md, "Where the code differs from the decisions", has no row for this, though D73 now says what the code does not do. design.md's table of a dialect's parts gives "meaning of new syntax" to `LowerHook` code alone, while a stated operator meaning is data in the `Syntax`.
   *Fix:* a roadmap row, "an operator means the same in every dialect | a dialect says where its own differs (D73) | M20 (33)", and the design.md table in M20-33's "Docs". M20-30 part 2 edits both files, so the roadmap row waits until it lands.

6. **Stale wording: M20-03.** "Out of scope": "what an operator means, which lowering reads from its spelling today (33)". After M20-33 the usual meanings are still found that way.
   *Fix:* "an operator whose meaning differs between dialects (33)".

Nothing failed under stale references: no `file:line`, every ticket and D-number named exists, and the code items M20-33 names are there. Its `Blocked by: none` holds, because nothing it touches waits for M20-03. No test was run; the claims about the code were checked by reading it.

**Ruled by the user, 24 December 2026:** all six fixed as proposed, in the same change. M20-30 part 2 has landed (7f184f8), so the roadmap row of 5 is in it too.
