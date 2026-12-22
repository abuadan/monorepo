# M20-12 ANSI as a dialect

Type: task
Status: open
Blocked by: none (08 and 11 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/08-postgres-corpus-baseline.md`, `chronicle-archive/chronicle-m20-base/issues/11-engine-places-and-building-blocks.md`)

## Goal

ANSI is a dialect like any other, built in `chronicle-dialects` with the authoring API (D43, D90; design.md requirement 3), and the parser engine holds no SQL words.

## Slice

`ansi::dialect()` is built from ANSI hooks and tables in `chronicle-dialects/src/ansi/`; the parser crate contains no SQL keyword outside its tests.

## Touches

- the parser's skeleton (`grammar/{statement,query,select,from,expr,name}.rs`: the statement list, `WITH` and set operations, `SELECT` and its list, `FROM`, expression primaries) and `spec.rs`'s core rules (`core_forms`, `core_joins`, `core_statements`, `CoreClause::grammar`) become ANSI hooks and tables
- ANSI's words, its structural reserved list (D82) and `;` as its statement terminator are ANSI's language data and syntax
- the scaffold `chronicle_parser::ansi` module (10: ANSI's lexing, words, name rules, type spellings and grammar tables) moves to `chronicle-dialects/src/ansi/`, and authoring's scaffold `.ansi_grammar()` and its `ansi_lexical` re-export are deleted (R14), with every `SCAFFOLD(M20-12)` marker
- a hook's first words may begin with a symbol or a prefixed word (`(`, `[`, `@stage`), not only a word: ANSI's parenthesised expressions, rows, subqueries and derived tables need it as hooks (today `FirstWords` holds words only)
- the test assemblers that copy authoring's, deleted with the scaffold module or made honest (M20-10 review, J7): the parser's `test_dialect.rs` (`TestDialect`); the AST tests' `TestDialectBuilder::extends(self, _ansi)` in `lower.rs`, which ignores its argument; and authoring's two `ansi()` test helpers (`lib.rs`, `dialect.rs`), shared as one `pub(crate)` helper. The AST tests keep building their parts without `chronicle-dialects` (10's ruling), so no cycle comes when 07 puts lowering under authoring
- `Construct::Type` is built only by authoring, for type-spelling errors: move it out of the parser's `Construct` or give `DialectError` variants of its own. The type-spelling message's "nodes are CamelCase" text (`chronicle-language/src/type_spellings.rs`) is a carry-over that does not fit a type name; reword it as a recorded message change (M20-10 review, J8)
- ANSI's word data (D82; 10 already removed the fallbacks, so it is explicit `Words`): `keywords.txt` and `non_reserved.txt` become `ansi`'s data; drop `non_reserved.txt`'s 73 words that are not in SQL:2023 (`research-q2-sql-clause-5.md` §5.4). `LIMIT` and `RETURNING` leave `ansi`'s structural list for Postgres and SQLite
- SQLite declares its own words from SQLite's published keyword list, because it starts from the common lexical set (D74)
- the parser's ANSI tests move to `chronicle-dialects/tests/`, beside ANSI's fixture; the parser keeps engine tests with test hooks
- make a word that the grammar has not chosen a kind for impossible by type, and remove the `debug_assert` in `Parser::bump` with the grammar's move to hooks (M20-16/15/08 review, J15)
- `NULL`, `TRUE`, `FALSE` and the functions written without brackets (`CURRENT_DATE`) are ANSI's data, declared as literal words and functions, and lowering gives them kinds of their own. Today they lower as columns, so `NULL` and `null` are unequal and a visitor that renames columns renames `NULL`. It must land before M22 binds columns
- when the ANSI grammar tests move, give the 200,000-term chain test its own Bazel target, so `invariants_test` drops `timeout = "long"` (M20 round 1 review, J16)
- Postgres and Snowflake extend `ansi`. SQLite does not: it registers the ANSI constructs it has, one by one (`.statement(ansi::Select)`, …), and leaves out those it lacks, such as `FETCH FIRST` (D74). The ANSI hook types are public. Each dialect's own remaining rules stay interpreted until 03

## Done when

Tests first (conventions.md).

- ANSI's fixture, the conformance harness and every corpus accepted-list (08) are unchanged
- no `Keyword` variant is named in `chronicle-parser`'s non-test code
- a dialect built with no `.extends` that registers only its own statement parses no query (each query is an unknown-statement error); the same dialect with `.extends(&ansi::dialect())` parses it; this now holds because the query grammar is ANSI's hooks, not because the words are missing
- the parser's tests run with test hooks only; ANSI's grammar tests run from `chronicle-dialects/tests/`
- `SELECT NULL` and `SELECT null` are equal, and neither they nor `TRUE` and `CURRENT_DATE` lower to a column
- SQLite rejects an ANSI construct it lacks (`SELECT a FROM t FETCH FIRST 1 ROWS ONLY`) that `ansi` accepts, and SQLite's fixture is otherwise unchanged

## Out of scope

- gating `::` and `$`, removing inherited forms and deleting the interpreter (03)

## Docs

- D90: once this ticket lands, check that "the parser engine … holds no SQL words" holds with no exception. Until then, design.md's "Where the code is today" records the scaffold (M20-10 review, J16)
- design.md "Where dialects live" and "Where the code is today"; `chronicle-parser/README.md`; `KEYWORDS.md` ("What the list is for": no default list, D82)

## Comments

- 18 December 2026: D74 changed. SQLite starts from the common lexical set and registers the ANSI constructs it has one by one, instead of extending `ansi`. Touches and Done when are updated to match.
- 18 December 2026: D82 rewritten, so there are no word fallbacks. The Touches above now list deleting `NAME_RESERVED` and the `keywords::classify` default, `ansi`'s keyword files, and SQLite's own words.
- 21 December 2026: 10 now removes the word fallbacks and holds ANSI's parts in a scaffold module in the parser; Touches say this ticket moves that module and deletes `.ansi_grammar()`. D74 now requires a dialect that extends nothing to register a statement, so the query check above uses a dialect with one statement of its own.
- 21 December 2026: the M20-10 review panel (`.scratch/chronicle-reviews/2026-12-21-docs/m20-10-panel/judge.md`) left J7, J8's `Construct::Type` and message text, and J16 to this ticket; Touches and Docs list them. `DialectBuilder::extends` now takes `&Dialect`.
- 22 December 2026: the M20-16/15/08 review panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-16-15-08-panel/judge.md`, J15) left this to this ticket: the core grammar's rule that no word reaches the tree without the grammar choosing keyword or name rests on a `debug_assert` in `Parser::bump` (16). Make an unchosen word impossible by type (for example, entry points that take only punctuation or only literals, beside `bump_keyword` and `bump_name`) and remove the `debug_assert`. Touches list it.
- 22 December 2026, ruling on M20-11's first open question: this ticket, not 03, lets a hook begin with a symbol or a prefixed word, because ANSI's own `(` forms need it first. Touches list it.
- 22 December 2026, ruling after the M20 round 1 review (`.scratch/chronicle-reviews/2026-12-22-docs/m20-round1-panel/judge.md`, R1): this ticket gives `NULL`, `TRUE` and `CURRENT_DATE` their meaning, as ANSI's data, not by lowering comparing names (D90). Touches and Done when list it.
