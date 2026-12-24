# Document review: M20-31 part 1, not supported yet

Change review against 8aded77. In scope: D93; design.md "CST" (recovery), "Parts of a dialect", "The parser engine"; roadmap.md "Where the code differs from the decisions"; README.md, what `check` prints; ticket M20-31. Related and read: D9, D10, D21, D78, D86, D90, tickets M20-20, M20-32, M20-33, Hardening-06.

1. **Claims match the code.** roadmap.md, "Where the code differs", said "valid SQL a dialect is known not to read is reported as a syntax error". The code now reports Postgres's row-locking clauses as not supported yet. Fixed: the row names what is left, and goes with part 2.
2. **Stale list.** design.md, "Parts of a dialect", lists what makes up a `Syntax`; `Syntax::unsupported` was missing. Fixed.
3. **Decision against code, known.** D93: "What it does define is recorded as tainted"; the code records nothing, and `project` treats its catalog as incomplete instead (ruled by the user, 24 December 2026). The ticket says so and names M22, which builds tainting (D9). No change needed.
4. **Dropped row.** roadmap.md's row on `ansi`'s words is gone by the user's decision: `ansi` blocks a small list as D82 says, and that an alias without `AS` goes by the word's class is a choice a dialect states (`OptionalNames`). Nothing else refers to it.

No decision contradicts another. `Statement::Error` still stands for a syntax error alone, as Hardening-06 has it.
