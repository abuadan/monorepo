# Document review: Snowflake states itself (M20-30, part 2)

Change review of the uncommitted part 2 against `ea45510`, 24 December 2026: `design.md`, `roadmap.md`, `chronicle-parser/README.md` and ticket M20-30. Each finding was in the change's own text and is fixed in it.

1. **Stale reference.** `roadmap.md`, "Where the code differs from the decisions": the row on where a word may be a name said "Fixed in: M20 (30)", while the same change's M20 row lists 30 as built. What the row describes is still true of `ansi`, and no ticket has it. It now says "M20 (no ticket yet)"; the ticket is for the user to decide.
2. **Claims match the code.** Ticket M20-30's Answer and `roadmap.md`'s gaps gave `a LIKE ANY (..) ESCAPE '!'` over 256 tokens as unsolved, and did not say that it parsed before, nor that `POSITION(x IN y)` with an `x` of 128 tokens has the same limit. Both now say so.

Checked without a finding: decisions D43, D73, D74, D82, D86, D90, D91 and D93 against the changed text; the four fallbacks; every mention of `M20-30` and of Snowflake extending `ansi` in the documents and open tickets; the counts, against the runs of the same day. Ticket M20-03's table of shared helpers must follow this change; the session that is drafting that ticket has been told.
