# Document review: M20-03 after M20-30 part 2, 24 December 2026

Change review of the diff of `.scratch/chronicle-m20-base/issues/03-port-rules-delete-interpreter.md` against 89f7cf0. Read against D43, D73, D74, D82, D90, D91, R4, R14, the fallbacks, design.md, roadmap.md, `chronicle-parser/README.md`, M20-07, 20, 30 (archived), 31 and 33, the Hardening tickets that wait for M20-03, and the helpers and hooks in `chronicle-dialects`. No contradiction with a decision, a ticket or the code. Two gaps in the ticket's own wording, both fixed in the same change; neither needed a ruling.

1. **Ticket against itself: what Postgres's `UPDATE` becomes.** "Touches" said that Postgres's `Update` calls `ansi::Update`'s `parse`, which loses `RETURNING`, and not what it calls instead.
   *Fixed:* it calls the shared `update`, and a `Delete` of Postgres's own replaces `ansi::Delete`, in `Explain` too.

2. **R14: the scaffold was not in "Done when".** "Touches" removes Snowflake's `SCAFFOLD(M20-03)`; "Done when" listed the other deletions without it.
   *Fixed:* it is in the list.

The claims about the code were checked by reading it; no test was run.
