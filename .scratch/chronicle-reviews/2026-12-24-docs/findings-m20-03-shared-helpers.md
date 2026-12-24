# Document review: M20-03, shared helpers, 24 December 2026

Change review of the diff of `.scratch/chronicle-m20-base/issues/03-port-rules-delete-interpreter.md` against ef4b49e. Read against D27, D42, D43, D73, D74, D82, D90, D91, R4 and R14, the fallbacks, design.md, roadmap.md, M20's spec, M20-07, 20, 21, 27, 28, 30, 31 and 32, Hardening-14, 15, 17 and 18, and the helpers in `chronicle-dialects`. Seven findings.

1. **Ticket against decision: which helpers are public.** D74: "The hook types of the built-in dialects are public [...] So are the parsing functions they are built from". Ticket, "Shared helpers": "**stays private**: what only Postgres uses, such as `role`, `collation`, `tablespace` and `utility_options`, until another dialect needs it". The amendment in the ticket's Notes adds a rule and leaves D74's sentence standing.
   *Fix:* the amendment replaces that sentence: "So are the parsing functions that several of them share; one that a single dialect uses stays private until another needs it."

2. **Ticket against decision, and against itself: the clause words.** D90, "The parser engine": "The few words the engine itself reads around constructs (the alias word, the set quantifiers, the Unicode escape word, the clause words behind "did you mean") are the dialect's too." Ticket, "Shared helpers", table: "`clause_words` [...] `chronicle_dialects::shared`"; same section: "**stays apart**: word lists". The list holds `LIMIT`, which part 2 takes out of `ansi`, so one shared list would be wrong for `ansi` (fallback, *declared or common*).
   *Fix:* the row goes. Each dialect states its own clause words, as `sqlite.rs` does; Postgres gets its own list, and `LIMIT` leaves `ansi`'s in part 2.

3. **Ticket against decision: where the functions live, and a hook that is no dialect's.** D90, "Assembly": "the parsing functions its hooks are built from are public there" (in ANSI's module). D74: a dialect registers "its own hook types and other dialects'". Ticket: the functions move to `chronicle_dialects::shared`, and so does `Limit`, a hook. The ticket amends neither sentence.
   *Fix:* the ticket's amendment covers both. D90: "the parsing functions it shares with other dialects are public (D74)". D74: "its own hook types, other dialects' and the shared ones (`shared::Limit`)".

4. **Claims match the code: `LIMIT` would not compile in `shared`.** `Limit` in `ansi/clauses.rs` names its word with `word!("LIMIT")`, and `ansi`'s `word!` asserts "`ansi` does not declare this word". Ticket, "Touches": "The word `LIMIT` leaves with its clause"; "Out of scope": "exporting `word!` and `words!` (Hardening-17)". Moved as it is, `shared` would also depend on `ansi`'s word list.
   *Fix:* add to "Shared helpers": "`shared` names its words with `Word::from_static` or a `Keyword`, never with a dialect's `word!`, so it depends on no dialect's list".

5. **Rule R4: a public constructor that panics.** R4: "Caller data [...] never reaches `unwrap`, `expect`". `begins` in `postgres/parts.rs` has `unreachable!("`words!` takes one word at least")` for an empty phrase, and drops a terminal that is no word without saying so (fallback, *flag the unknown*). Both are safe only while `words!` is its one caller. Ticket: `begins` becomes "a constructor of `FirstWords`".
   *Fix:* add to the row: "taking the first word and the rest apart, so that an empty phrase cannot be written, and words only".

6. **Doc against ticket: the crate map and the roadmap.** D27: the crate map "is the only place crate responsibilities are fixed". design.md, crate map, `chronicle-dialects` owns "one module per built-in dialect (usually a folder), ANSI included, and the registry". Ticket: a module there that is no dialect. Its "Docs" names neither the crate map nor roadmap.md's table of differences, whose row "the parsing functions `ansi`'s hooks are built from are private to `chronicle-dialects`" goes with part 1.
   *Fix:* add both to "Docs".

7. **One purpose per document: a rule cited before it is recorded.** Ticket, "Goal": "Everything a dialect author needs is public, and engine internals are not (D74)." D74 does not say so yet; it is only in the ticket, marked "the wording is proposed".
   *Fix:* make the amendments of 1, 3 and this one in decisions.md in this change, and have the ticket cite them.

Nothing failed under stale references (no `file:line`, every ticket and D-number named exists) or in the ticket's `Blocked by` line.

Proposed D74, in place of "So are the parsing functions they are built from: a dialect in a user's crate shares the same parts as a built-in one.":

> Everything a dialect author needs is public, and engine internals are not. A parsing function that names no SQL word is a method of `ParserApi`; one that names a word and serves several dialects is in `chronicle_dialects::shared`, which is no dialect and no base; one that a single dialect uses stays private until another needs it. So a dialect in a user's crate shares the same parts as a built-in one.

**Ruled by the user, 24 December 2026:** all seven fixed as proposed, in the same change.
