# M20-03 Port every rule to hooks and delete the interpreter

Type: task
Status: open
Blocked by: none (11, 12, 27 and 31 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/11-engine-places-and-building-blocks.md`, `chronicle-archive/chronicle-m20-base/issues/12-ansi-as-a-dialect.md`, `chronicle-archive/chronicle-m20-base/issues/27-ansi-word-data.md`, `chronicle-archive/chronicle-m20-base/issues/31-not-supported-yet.md`)

## Goal

One mechanism: typed hooks replace the `Rule` interpreter entirely (D73, D90). After 12 the interpreter serves only two Snowflake rules, `QUALIFY` and the `@stage` source; this ticket ports those and deletes it. Lexical and operator choices that today leak into every dialect become dialect data.

Everything a dialect author needs is public, and engine internals are not (D74). Today the built-in dialects share helpers that are private to `chronicle-dialects`, so a dialect in another crate must copy them.

## Parts

Each part is a commit of its own, in this order.

1. **Shared helpers are public**: the section "Shared helpers" below.
2. **The leaks are gated**: `::`, `LIMIT` and `RETURNING` leave `ansi`, and the standard forms 19 built move there.
3. **The interpreter goes**: the place after a star, Snowflake's two rules as hooks, then the deletion.

## Slice

A dialect author adds a statement, a clause at a slot and an infix form, each with one typed hook or table entry; the ANSI dialect stops accepting what is not ANSI.

## Touches

- Snowflake's `QUALIFY` clause and `@stage` table source, the only rules left in `chronicle-dialects`, become hooks at the places 11 provides. Snowflake is then built in one step, and its `SCAFFOLD(M20-03)` goes
- **gating today's leaks** (roadmap.md known gaps): Postgres's `x::type` cast leaves the ANSI operator table; the dialects that have it state it themselves (30). (`$` as a word character is done: a declared choice since 22.) The `LIMIT` and `RETURNING` clauses leave `ansi` (D43; 27 only unreserved the words). The word `LIMIT` leaves with its clause, and so leaves `OUTSIDE_THE_STANDARD`; the word `RETURNING` stays, because it is a non-reserved word of SQL:2023. Postgres and SQLite have both clauses and Snowflake has `LIMIT` only (ruling of 22 December 2026, 27). `LIMIT` is a hook each registers, as 28 and 30 have done by then. `RETURNING` is no hook: `insert`, `update` and `delete` read it, and `insert_rows`, `update_rows` and `delete_rows` are the same without it (30). `ansi`'s hooks come to call the second three, as Snowflake's do; Postgres and SQLite keep the first, so Postgres no longer goes through `ansi`'s hooks for them: a `Delete` of its own replaces `ansi::Delete`, in `Explain` too, and its `Update`, which calls `ansi::Update`'s `parse` today, calls `update`. The ANSI corpus case `select_order_limit` uses `LIMIT`, so its accepted-list entry needs a ruling before it changes
- the place **after a star** (D90), one for `*` and `t.*`, with Snowflake's `EXCLUDE` and `REPLACE` as its first hooks; the corpus case `name.* EXCLUDE department_id` parses. Settle Snowflake's `RENAME` in the same change: D42's `Wildcard` has no field for it
- the standard statements and query forms 19 built as Postgres hooks (its Answer lists them) move to `ansi` with their standard spelling, and Postgres registers `ansi`'s hook where it has every form of it, its own where it does not (D74). If 19 has not landed yet, it builds them in `ansi` itself
- deleting the `Rule` interpreter, `spec::seq`, `ParserExtension` and string-named extensions (R14)

## Shared helpers

Where a helper goes depends on whether it names an SQL word. The parser engine holds no SQL words (D90), so only a helper that names none can go there. `ansi` is a dialect and no base (D43), so what several dialects share does not belong in it either.

| Helper | Today | Goes to |
|---|---|---|
| names no word: `eat_any`, `expect_any`, `expected_any`, `expected_either`, `list`, `column_names`, `single_name_path`, `string`, `eat_string` | `ansi/parts.rs` | methods of `ParserApi` |
| names no word: `at_any`, `at_phrase`, `eat_phrase`, `expect_phrase`, `clause_of`, `expect_clause`, `bracketed_list`, `options` | `postgres/parts.rs` | methods of `ParserApi` |
| `begins`, the first words of a phrase | `postgres/parts.rs` | a constructor of `FirstWords`, which takes the first word and the rest apart, so that an empty phrase cannot be written, and takes words only (R4) |
| `any_of`, the ways to begin with each of several words or symbols | `ansi/parts.rs` | a constructor of `FirstWords` |
| names a word, and more than one dialect uses it: `where_clause`, `at_column_names`, `if_exists`, `in_brackets`, `cast`, `interval`, `select`, `fetch`, `insert_rows`, `update_rows`, `delete_rows` and `set_clause`, `strict_join` with `JoinCondition`, the window functions (`over`, `window_clause`, `window_spec`) with `WindowForms`, the column and constraint functions with `Definitions`, and `drop_column`, `retype_column` and `rename_action` | `ansi`'s modules | a new public module, `chronicle_dialects::shared` |
| `Limit` and `returning`, with `insert`, `update` and `delete`, which are the three above and a `RETURNING` | `ansi` | `chronicle_dialects::shared`, in part 2 |
| `same` and `contains`, which compare words while the program compiles | `ansi/words.rs` | `chronicle-language`, beside `Word`, which has a copy of the first |
| the bodies of `Quantified` and `Trim`, which `postgres` copies from `ansi` | both | one function each in `chronicle_dialects::shared`; the hooks stay apart, because they begin differently or need different arguments |

- The table names the main ones. The rule for the rest: a dialect module imports from another dialect only its public hooks and data, and everything else it shares is in `ParserApi` or `shared`
- one of each: `column_names` and `if_exists` exist twice. Postgres's `column_names` stays, because it reports a bracket that is never closed
- `at`, `eat` and `expect` in `ansi/parts.rs` only turn a `Keyword` into a `Terminal`. `ParserApi`'s own come to take either, and the three are deleted
- names that would clash or confuse are settled here: `ParserApi::clause_of` exists and finds a clause by its node kind, and `list` stands beside `ParserApi::items`, which recovers at each item
- a function in `shared` states in its doc comment the grammar it reads and the words it names, because `build` checks only the words a hook begins with
- `shared` names its words with `Word::from_static` or a `Keyword`, never with a dialect's `word!`, so it depends on no dialect's list
- **stays private**: what only Postgres uses, such as `role`, `collation`, `tablespace` and `utility_options`, until another dialect needs it; and the engine, that is the token cursor, events, recovery and dispatch
- **stays apart**: word lists, precedence rows, lexical settings and clause order, which D74, D82 and D91 make each dialect state for itself. The clause words behind "did you mean" are a word list too (D90): Postgres and Snowflake, which use `ansi`'s, each state their own, and `LIMIT` leaves `ansi`'s in part 2

## Notes

- Parsing only. Every dialect construct stays reported as `DialectSyntax` until it is lowered (07 for the mechanism, 21 for Postgres); list them in this ticket's Answer so 20, 32 and 21 know what to parse and lower.
- The `IF [NOT] EXISTS` guards also leak into ANSI; they move with the guard rules in M26, not here. Moving `if_exists` to `shared` changes no dialect's grammar.
- Reshaped by 09: the engine's places (11) and ANSI's port (12) were split out of this ticket.

## Done when

Tests first (conventions.md).

- no dialect module in `chronicle-dialects` imports a `pub(crate)` item of another dialect
- a column list that is never closed is reported the same way in every dialect and statement, as Postgres's own statements do today, tested by kind and span; no other message changes in part 1
- conformance harness and corpus results unchanged for every built-in dialect, except the gated forms, each with a test showing it rejected in `ansi` and accepted in its dialect, and the standard forms moved from Postgres, each with a test showing `ansi` accepts it
- the `LIMIT` and `RETURNING` clauses are errors in `ansi` and parse in each dialect that has them, tested one by one; `RETURNING` is an error in Snowflake
- a test dialect adds one statement, one clause and one infix form with one hook or table entry each, from a crate other than `chronicle-dialects`, and builds one of them from `ParserApi`'s helpers and a function of `shared`, copying none. `acme-dialect`, the example of a user's own dialect, is that dialect: it lists its constructs and no longer extends `ansi`
- the `Rule` interpreter, `spec::seq`, `ParserExtension` and string-named extensions are deleted, and so is Snowflake's `SCAFFOLD(M20-03)` (R14)

## Out of scope

- lowering and declarations (07, 21); Postgres's own syntax (19, 20, 32)
- built-in function declarations (M23)
- an operator whose meaning differs between dialects (33)
- exporting `word!` and `words!` (Hardening-17), first-word lists repeated beside parse lists (Hardening-14), and other exports (Hardening-15)
- how strict `ansi`'s own `Join`, `Trim` and `Merge` are

## Docs

- design.md: the crate map, where `chronicle-dialects` owns the `shared` module too (D27); "Where dialects live" (the `shared` module) and "The parser engine" (the new `ParserApi` methods)
- the example in `chronicle-authoring`'s `//!` docs, which extends `ansi` and declares two rules: it lists its constructs and uses hooks
- `ansi`'s `//!` docs, which call it "the dialect the built-in ones extend"
- design.md dialect model ("Where the code is today") and operator precedence (remove `::` from the ANSI table)
- `chronicle-parser/README.md` (Changes coming), `chronicle-lexer/LEXING.md`, `chronicle-language/KEYWORDS.md`
- roadmap.md: known gaps, and the row on private parsing functions in the table of differences

## Comments

- 18 December 2026: D91 and 22 take over this ticket's lexical items: `$` as a word character becomes a declared choice, and `backslash_escapes` and `nested_block_comments` become enums. This ticket keeps the grammar side, moving the `::` cast out of ANSI's operator table.
- 22 December 2026: the M20-16/15/08 review panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-16-15-08-panel/judge.md`, J16): `ExtensionContext` has no no-progress budget, unlike `ParserApi` (16), so an extension that loops without consuming is not stopped. Nothing is added to it: it goes when this ticket deletes the interpreter and `ParserExtension`. design.md "The parser engine" says so.
- 22 December 2026, rulings after the M20 round 1 review (`.scratch/chronicle-reviews/2026-12-22-docs/m20-round1-panel/judge.md`, R2 and R3): no built-in dialect parses `* EXCEPT (a)` and `t.* EXCEPT (a)` could not be declared at all. This ticket builds the place after a star, with Snowflake's forms. Touches list it.
- 24 December 2026, after a review of the four dialects: "public parsing functions" becomes the section "Shared helpers", which also covers Postgres's own helpers. A trial of small DuckDB and BigQuery dialects in another crate copied 88 lines because the helpers are private. The user approved the rule "everything a dialect author needs is public, engine internals are not"; D74 and D90 say so since the same day (`.scratch/chronicle-reviews/2026-12-24-docs/findings-m20-03-shared-helpers.md`).
- 24 December 2026: "Shared helpers" is checked again against the code after 30 part 2 (7f184f8): `strict_join` is used by Snowflake too, so it goes to `shared`; the helpers 30 moved to `ansi` or added there are in the table.
