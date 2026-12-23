# M20-03 Port every rule to hooks and delete the interpreter

Type: task
Status: open
Blocked by: chronicle-m20-base/31 (11, 12 and 27 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/11-engine-places-and-building-blocks.md`, `chronicle-archive/chronicle-m20-base/issues/12-ansi-as-a-dialect.md`, `chronicle-archive/chronicle-m20-base/issues/27-ansi-word-data.md`)

## Goal

One mechanism: typed hooks replace the `Rule` interpreter entirely (D73, D90). After 12 the interpreter serves only two Snowflake rules, `QUALIFY` and the `@stage` source; this ticket ports those and deletes it. Lexical and operator choices that today leak into every dialect become dialect data.

## Slice

A dialect author adds a statement, a clause at a slot and an infix form, each with one typed hook or table entry; the ANSI dialect stops accepting what is not ANSI.

## Touches

- Snowflake's `QUALIFY` clause and `@stage` table source, the only rules left in `chronicle-dialects`, become hooks at the places 11 provides
- **gating today's leaks** (roadmap.md known gaps): Postgres's `x::type` cast leaves the ANSI operator table; the dialects that have it state it themselves (30). (`$` as a word character is done: a declared choice since 22.) The `LIMIT` and `RETURNING` clauses leave `ansi` (D43; 27 only unreserved the words). The word `LIMIT` leaves with its clause, and so leaves `OUTSIDE_THE_STANDARD`; the word `RETURNING` stays, because it is a non-reserved word of SQL:2023. Postgres and SQLite register both clauses and Snowflake registers `LIMIT` only (ruling of 22 December 2026, 27), which 28 and 30 have done by then. The ANSI corpus case `select_order_limit` uses `LIMIT`, so its accepted-list entry needs a ruling before it changes
- **public parsing functions** (D74): what `ansi`'s hooks are built from becomes a public module, so that a dialect outside `chronicle-dialects` can use what SQLite uses
- the place **after a star** (D90), one for `*` and `t.*`, with Snowflake's `EXCLUDE` and `REPLACE` as its first hooks; the corpus case `name.* EXCLUDE department_id` parses. Settle Snowflake's `RENAME` in the same change: D42's `Wildcard` has no field for it
- the standard statements and query forms 19 built as Postgres hooks (its Answer lists them) move to `ansi` with their standard spelling, and Postgres registers `ansi`'s hook where it has every form of it, its own where it does not (D74). If 19 has not landed yet, it builds them in `ansi` itself
- deleting the `Rule` interpreter, `spec::seq`, `ParserExtension` and string-named extensions (R14)

## Notes

- Parsing only. Every dialect construct stays reported as `DialectSyntax` until it is lowered (07 for the mechanism, 21 for Postgres); list them in this ticket's Answer so 20, 32 and 21 know what to parse and lower.
- The `IF [NOT] EXISTS` guards also leak into ANSI; they move with the guard rules in M26, not here.
- Reshaped by 09: the engine's places (11) and ANSI's port (12) were split out of this ticket.

## Done when

Tests first (conventions.md).

- conformance harness and corpus results unchanged for every built-in dialect, except the gated forms, each with a test showing it rejected in `ansi` and accepted in its dialect, and the standard forms moved from Postgres, each with a test showing `ansi` accepts it
- the `LIMIT` and `RETURNING` clauses are errors in `ansi` and parse in each dialect that has them, tested one by one; `RETURNING` is an error in Snowflake
- a test dialect adds one statement, one clause and one infix form with one hook or table entry each, from a crate other than `chronicle-dialects`, and builds one of them from the public parsing functions. `acme-dialect`, the example of a user's own dialect, is that dialect: it lists its constructs and no longer extends `ansi`
- the `Rule` interpreter, `spec::seq`, `ParserExtension` and string-named extensions are deleted (R14)

## Out of scope

- lowering and declarations (07, 21); Postgres's own syntax (19, 20, 32)
- built-in function declarations (M23)

## Docs

- design.md dialect model ("Where the code is today") and operator precedence (remove `::` from the ANSI table)
- `chronicle-parser/README.md` (Changes coming), `chronicle-lexer/LEXING.md`, `chronicle-language/KEYWORDS.md`
- roadmap.md known gaps

## Comments

- 18 December 2026: D91 and 22 take over this ticket's lexical items: `$` as a word character becomes a declared choice, and `backslash_escapes` and `nested_block_comments` become enums. This ticket keeps the grammar side, moving the `::` cast out of ANSI's operator table.
- 22 December 2026: the M20-16/15/08 review panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-16-15-08-panel/judge.md`, J16): `ExtensionContext` has no no-progress budget, unlike `ParserApi` (16), so an extension that loops without consuming is not stopped. Nothing is added to it: it goes when this ticket deletes the interpreter and `ParserExtension`. design.md "The parser engine" says so.
- 22 December 2026, rulings after the M20 round 1 review (`.scratch/chronicle-reviews/2026-12-22-docs/m20-round1-panel/judge.md`, R2 and R3): no built-in dialect parses `* EXCEPT (a)` and `t.* EXCEPT (a)` could not be declared at all. This ticket builds the place after a star, with Snowflake's forms. Touches list it.
