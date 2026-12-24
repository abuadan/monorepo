# Document review: M20-30 part 1, 24 December 2026

Change review of the diff against 11cab82: design.md, roadmap.md, README.md, tickets 20, 30 and 32, and `chronicle-dialects/checks/README.md`, against D73, D74, D82, D86 and D93. Three findings, none between decisions.

1. **Claims match the code.** roadmap.md, "Built": "ANSI built from hooks (`ansi`, which Postgres and Snowflake extend), a minimal Postgres and Snowflake, and SQLite, which extends nothing". Ticket 30, "Answer": "`postgres` extends nothing", and so does `postgres::dialect`.
   *Fix:* "(`ansi`, which Snowflake extends), a minimal Snowflake, and Postgres and SQLite, which extend nothing".
2. **Ticket against its own condition.** Ticket 30, "Done when": "no accepted-list loses an entry". Its "Answer": "`postgres_1493` and `postgres_1550` are now rejected". The user approved this with the plan, and the ticket does not say so.
   *Fix:* add to the Answer: "The user approved these two as the one exception to "no accepted-list loses an entry"."
3. **Rules (R14).** conventions.md, R14: "Temporary code is marked `// SCAFFOLD(Mn): remove when ...`". `postgres::UserTable`: "`SCAFFOLD(M20-32)`: this one word is read as the name of a table, because real queries hold it. Remove when functions are read in a `FROM`."
   *Fix:* "`SCAFFOLD(M20-32): remove when functions are read in a `FROM`." first, then the reason.

**Ruled by the user, 24 December 2026:** all three fixed as proposed, in the same change.
