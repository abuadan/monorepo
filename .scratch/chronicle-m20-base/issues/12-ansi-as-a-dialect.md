# M20-12 ANSI as a dialect

Type: task
Status: open
Blocked by: none (08 and 11 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/08-postgres-corpus-baseline.md`, `chronicle-archive/chronicle-m20-base/issues/11-engine-places-and-building-blocks.md`)

## Goal

ANSI is a dialect like any other, built in `chronicle-dialects` with the authoring API (D43, D90; design.md requirement 3), and the parser engine holds no SQL words.

## Slice

`ansi::dialect()` is built from ANSI hooks and tables in `chronicle-dialects/src/ansi/`; the parser crate contains no SQL word outside its tests, as a `Keyword` variant or as a string. (Split on 22 December 2026: ANSI's word data is 27, SQLite on its own 28, literal words 29.)

## Touches

- the parser's skeleton (`grammar/{statement,query,select,from,expr,name}.rs`: the statement list, `WITH` and set operations, `SELECT` and its list, `FROM`, expression primaries) and `spec.rs`'s core rules (`core_forms`, `core_joins`, `core_statements`, `CoreClause::grammar`) become ANSI hooks and tables
- ANSI's words, its structural reserved list (D82) and `;` as its statement terminator are ANSI's language data and syntax
- the scaffold `chronicle_parser::ansi` module (10: ANSI's lexing, words, name rules, type spellings and grammar tables) moves to `chronicle-dialects/src/ansi/`, and authoring's scaffold `.ansi_grammar()` and its `ansi_lexical` re-export are deleted (R14), with every `SCAFFOLD(M20-12)` marker
- a hook's first words may begin with a symbol or a prefixed word (`(`, `[`, `@stage`), not only a word: ANSI's parenthesised expressions, rows, subqueries and derived tables need it as hooks (today `FirstWords` holds words only)
- the test assemblers that copy authoring's, deleted with the scaffold module or made honest (M20-10 review, J7): the parser's `test_dialect.rs` (`TestDialect`); the AST tests' `TestDialectBuilder::extends(self, _ansi)` in `lower.rs`, which ignores its argument; and authoring's two `ansi()` test helpers (`lib.rs`, `dialect.rs`), shared as one `pub(crate)` helper. The AST tests keep building their parts without `chronicle-dialects` (10's ruling), so no cycle comes when 07 puts lowering under authoring
- `Construct::Type` is built only by authoring, for type-spelling errors: move it out of the parser's `Construct` or give `DialectError` variants of its own. The type-spelling message's "nodes are CamelCase" text (`chronicle-language/src/type_spellings.rs`) is a carry-over that does not fit a type name; reword it as a recorded message change (M20-10 review, J8)
- the parser's ANSI tests move to `chronicle-dialects/tests/`, beside ANSI's fixture; the parser keeps engine tests with test hooks
- make a word that the grammar has not chosen a kind for impossible by type, and remove the `debug_assert` in `Parser::bump` with the grammar's move to hooks (M20-16/15/08 review, J15)
- when the ANSI grammar tests move, give the 200,000-term chain test its own Bazel target, so `invariants_test` drops `timeout = "long"` (M20 round 1 review, J16)
- Postgres and Snowflake extend `ansi`, and so does SQLite until 28. The ANSI hook types are public. `SELECT` is registered with `.query_term(ansi::Select)`, since it also stands in a subquery, and it counts as the statement D74 requires. `WITH` and what follows a set operation are a tenth place, `.query(ansi::Query)`. Each dialect's own remaining rules stay interpreted until 03

## Done when

Tests first (conventions.md).

- ANSI's fixture, the conformance harness and every corpus accepted-list (08) are unchanged
- no `Keyword` variant is named in `chronicle-parser`'s non-test code, and no SQL word is a string there
- a dialect built with no `.extends` that registers only its own statement parses no query (each query is an unknown-statement error); the same dialect with `.extends(&ansi::dialect())` parses it; this now holds because the query grammar is ANSI's hooks, not because the words are missing
- the parser's tests run with test hooks only; ANSI's grammar tests run from `chronicle-dialects/tests/`

## Out of scope

- ANSI's word data (27); SQLite on its own and `FETCH FIRST` (28); literal words (29)
- gating `::` and `$`, removing inherited forms and deleting the interpreter (03)

## Docs

- D90: once this ticket lands, check that "the parser engine … holds no SQL words" holds with no exception. Until then, design.md's "Where the code is today" records the scaffold (M20-10 review, J16)
- design.md "Where dialects live" and "Where the code is today"; `chronicle-parser/README.md`; `KEYWORDS.md` ("What the list is for": no default list, D82)

## Answer

Built on 22 December 2026, not committed. ANSI is a dialect in `chronicle-dialects/src/ansi/`, built with the API any dialect uses, and `chronicle-parser` holds no SQL words outside its tests. Word data, SQLite on its own and literal words are tickets 27, 28 and 29.

**What was built**

- **ANSI.** `ansi::dialect()` states its lexing, words, type names and operator levels, and registers one public hook type per construct (`ansi::Select`, `ansi::Join`, `ansi::Merge`, ...). `OperatorLevel` replaces the parser's `AnsiLevel`.
- **The engine.** The scaffold `ansi` module, the core rules in `spec.rs`, `CoreClause`, `grammar/select.rs`, authoring's `.ansi_grammar()` and `ansi_lexical` are deleted. The few words the engine reads around constructs come from the dialect: `.alias_word`, `.set_quantifiers`, `.unicode_escape_word`, `.clause_words`.
- **Hooks.** A hook may begin with a symbol, a prefixed word, or in several ways. `core_kind()` says a hook builds a kind Chronicle knows, so it is not reported as dialect syntax. The tenth place is `.query(H)`. `ParserApi` gained `define_name`, `define_path`, `alias`, `brackets`, `items`, `query_body`, `clause::<H>`, `after_call`, `table_references` and longer lookahead.
- **Words cannot slip through.** `Parser::bump` and its `debug_assert` are gone: `eat_fixed` takes only tokens that are not words, so a word needs `bump_keyword` or `bump_name`.
- **Tests.** ANSI's grammar tests are in `chronicle-dialects/tests/grammar/`; AST and views tests on real SQL are in `chronicle/tests/`; the parser tests a small grammar of test hooks (`test_sql`). The 200,000-term chain test is its own Bazel target, `long_chains`, split into seven tests.

**Done when**

- Fixtures, snapshots, the conformance harness and every accepted-list are unchanged.
- A search of the parser's non-test code finds no `Keyword` variant and no SQL word as a string.
- `a_dialect_with_no_base_holds_only_what_it_registers`: with its own statement alone it parses no query; the same dialect over `ansi` does.

**Old and new parser compared**

The final code against `8cb308f`, on 160,000 generated, mutated and broken statements in four dialects (640,000 parses). No statement changed between accepted and rejected, every statement without errors has the same tree, and every error has the same code, span and text, except how clauses are named. 46,692 parses differ, all explained:

- 18,254 differ only in an error naming a clause by its words: "`GROUP BY`", not "`group_by`"
- the other 28,438 have errors, and their trees differ. They are 24,108 distinct cases, some generated more than once: 18,530 no longer hold an empty `Select` node where no `SELECT` was written, 3,806 also place the spaces around it differently, and 1,772 keep a broken `OVER` in its `WindowCallExpr`

**Red runs**

The hook, nesting, clause-name and message tests were seen failing first. Tests that passed at once were proven by breaking the code in a scratch copy: 16 mutations, 16 caught. One was a stack overflow, when nesting through hooks was not counted.

**Deviations, for review**

- **Steps 3 and 4 were one change, not one group at a time.** ANSI's data and grammar depend on each other through the scaffold, so no intermediate state was tested alone. The comparison above stands in for that.
- **How nesting is counted changed.** Counting every hook would have cut the usable depth by up to two thirds. A level is now counted only where a hook can come back to itself, and a hook's first three nested nodes are free (`UNCOUNTED_NODES`). Of 17 shapes measured, 15 allow the depth they did. CTEs nested in CTEs allow 127 (254 before), and joined subqueries 84 (127 before).
- **Some nested input uses more stack.** At the limit, unoptimised, nested `FROM` subqueries take about 1.6 MB (0.3 MB before). The largest of the 17 shapes is unchanged at about 1.6 MB, under the 2 MB a Rust thread has by default.
- **Messages changed.** A missing statement names up to three the dialect has. A bad type name reads "is not a valid type name (1 to 8 words, each starting with a letter)", with `DialectError` variants of its own. An ambiguity error names hook types (`Select`), not rule names.
- **A longer query term no longer clashes with `SELECT`**: `SELECT TOP` wins over `SELECT` by length, as at other places. The same beginning twice is still refused.
- **Also removed:** operator parts nothing used (`LeftOperand`, `Operand::Rule`), and a doc example in `unicode.rs` that needed a dialect; its unit tests cover it. One test went with the types it tested (`keys_say_whether_a_reference_is_ansi_or_the_dialects`).
- **`LIMIT` and `RETURNING`** are still reserved in `ansi`; that is 27.

**Speed.** The eight benchmark statements are 0.9% to 4.1% slower than before (limit agreed: 10%), so hooks are not indexed by first word.

**Counts.** 752 tests pass (721 before); 40 of 40 Bazel targets pass (34 before); formatting, clippy and docs are clean. Corpus: 62 of 615, ANSI 24 of 29, Postgres 1 of 2, Snowflake 2 of 3, all as before.

## Comments

- 18 December 2026: D74 changed. SQLite starts from the common lexical set and registers the ANSI constructs it has one by one, instead of extending `ansi`. Touches and Done when are updated to match.
- 18 December 2026: D82 rewritten, so there are no word fallbacks. The Touches above now list deleting `NAME_RESERVED` and the `keywords::classify` default, `ansi`'s keyword files, and SQLite's own words.
- 21 December 2026: 10 now removes the word fallbacks and holds ANSI's parts in a scaffold module in the parser; Touches say this ticket moves that module and deletes `.ansi_grammar()`. D74 now requires a dialect that extends nothing to register a statement, so the query check above uses a dialect with one statement of its own.
- 21 December 2026: the M20-10 review panel (`.scratch/chronicle-reviews/2026-12-21-docs/m20-10-panel/judge.md`) left J7, J8's `Construct::Type` and message text, and J16 to this ticket; Touches and Docs list them. `DialectBuilder::extends` now takes `&Dialect`.
- 22 December 2026: the M20-16/15/08 review panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-16-15-08-panel/judge.md`, J15) left this to this ticket: the core grammar's rule that no word reaches the tree without the grammar choosing keyword or name rests on a `debug_assert` in `Parser::bump` (16). Make an unchosen word impossible by type (for example, entry points that take only punctuation or only literals, beside `bump_keyword` and `bump_name`) and remove the `debug_assert`. Touches list it.
- 22 December 2026, ruling on M20-11's first open question: this ticket, not 03, lets a hook begin with a symbol or a prefixed word, because ANSI's own `(` forms need it first. Touches list it.
- 22 December 2026, ruling after the M20 round 1 review (`.scratch/chronicle-reviews/2026-12-22-docs/m20-round1-panel/judge.md`, R1): this ticket gives `NULL`, `TRUE` and `CURRENT_DATE` their meaning, as ANSI's data, not by lowering comparing names (D90). Touches and Done when list it.
- 22 December 2026: the build plan split this ticket (approved the same day): its word data went to 27, SQLite and `FETCH FIRST` to 28, literal words to 29. The texts above are corrected to match, with `.query_term(ansi::Select)` for `.statement(ansi::Select)` here and in D74, and the `query` place added to D90.
