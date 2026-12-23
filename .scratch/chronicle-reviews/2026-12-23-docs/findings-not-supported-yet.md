# Doc review: not supported yet, and the split of M20-20 (23 December 2026)

Change review against 4ee8f61. In scope: D93 and D10; roadmap.md's table of differences and open questions; conventions.md, README.md and CLAUDE.md (the range of decisions); design.md "The dialect model" (chains); M20's spec; M20-03, 07, 20, 21, 30, 31 and 32. Read against D2, D8, D9, D21, D73, D74, D86, D90 and the fallbacks.

## For a ruling

The user accepted the proposal on 23 December 2026, and D93 says so.

**1. What a statement with an unsupported construct still tells.** Decision against decision.

- D93 (new): "A statement with one is not accepted: no accepted-list, parse rate or floor (D86) counts it, and nothing is concluded from it."
- D9: "What a broken statement does define is recorded as tainted; anything depending on it is `Unknown` with the error as the reason, never a further error; independent parts are checked fully".
- If nothing is concluded, a `CREATE TABLE` that ends in an unsupported clause defines no table, and every query that reads it is told that the table does not exist: a false error for valid SQL.
- Proposed: D93 follows D9. "and nothing is concluded from it" becomes "What it does define is recorded as tainted, as for a broken statement (D9); what depends on it is `Unknown(NotChecked)`, Chronicle's to fix, never a further error." D9's "the run still fails on the syntax error" holds for syntax errors alone.

## Corrected in the change, no ruling needed

- design.md, M20-03, M20-07, M20-30 and the spec named M20-20 for work that is now M20-32, or left 32 out of a list.
- README.md said "D1 to D92".

## Checked, nothing found

- The renamed file of M20-20 is named by its new name in the spec, its only link outside the archive and older reviews, which stay as they were.
- The Q5 of `.scratch/chronicle-opportunities/` is another document's question.
- The list is the dialect's data and is read by the parser, which names no dialect; what no dialect lists is not guessed at (the fallbacks).
