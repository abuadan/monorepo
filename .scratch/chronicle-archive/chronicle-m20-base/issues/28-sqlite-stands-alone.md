# M20-28 SQLite stands alone, and `FETCH FIRST`

Type: task
Status: resolved
Blocked by: none (27 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/27-ansi-word-data.md`)

## Goal

SQLite has exactly the constructs it lists (D74), so a construct `ansi` gains never reaches it. Split from 12 on 22 December 2026.

## Slice

`sqlite::dialect()` starts from the common lexical set, declares its own words, and registers its constructs one by one: ANSI's public hook types where SQLite has every form the hook accepts, its own where it does not. `ansi` gains `FETCH FIRST`, which SQLite does not register and rejects.

## Touches

- `chronicle-dialects`: `sqlite.rs` states SQLite's 147 keywords, operators, set operators, name rules, type spellings, six literal words and separator; `sqlite/` holds its own hooks, which share `ansi`'s parsing of columns, constraints, windows and assignments. The `SCAFFOLD(M20-28)` marker goes
- `chronicle-parser` and `chronicle-authoring`: three declarations, each an existing rule made dialect data: `query_arguments` (a bare query as a call's argument), `operator_quantifiers` (`ALL` after `UNION` alone) and `query_words_as_names` (`WITH` as a name where no query can begin); `ParserApi::at_literal`, which singles out a form of literal (digits alone, no separator, no prefix, a parameter). A message names a clause by the words it was begun with. A builder method, `replace`, by which a dialect puts its own hook in the place of one it inherits
- a clause `OFFSET .. ROWS FETCH FIRST .. ROWS ONLY` in `ansi`, the hook `ansi::Fetch`: a core kind (`chronicle-syntax`), a view (`chronicle-views`), a contract (`chronicle-dialect-testing`), the field `Query::fetch` (`chronicle-ast`), and a part reported as not checked (`chronicle-binder`)
- a `Fetch` hook of their own for Postgres and Snowflake, with their documented forms, over the same node and lowering
- part 2, after this lands: as dialect data, what a type's name and arguments may be, and the most parts a table, column and function name has; and where a word may be a name (D73), over the positions the parser already passes, after which SQLite's own `Cast`, `CurrentTime` and `Raise` shrink or go where that data says the same
- what SQLite then rejects that it accepted is intended (D74), was compared with sqlite3 during development, and is tested

## Done when

Tests first (conventions.md).

- `SELECT a FROM t FETCH FIRST 1 ROWS ONLY` parses with `ansi` and is an error with `sqlite`
- each construct in the Answer's list is an error with `sqlite`, tested one by one
- a hook added to `ansi` does not reach SQLite: SQLite's hooks are listed by name in a test
- `WITH` is a name in SQLite where no query can begin; `IS` is a general operator at the level of `=`; only `EXISTS` takes a bare query
- Postgres rejects `PERCENT`, Snowflake rejects `PERCENT` and `WITH TIES`, Snowflake takes digits or `NULL` alone as a count, and replacing a hook that is not inherited is a typed error
- each error of `FETCH` is tested by its code, span and message
- part 2: SQLite rejects as types `foo.bar`, `geometry('POINT', 4326, 1)`, `int(1_0)` and a word that is a name but no type (`CAST(1 AS left)`, `CAST(1 AS indexed)`, `CAST(1 AS natural(1))`); a blob with an odd number of digits (`X'0'`); and `x.main.t`, `a.b.c.d` and `main.f(1)` as names, in every statement that names a table
- part 2: `SELECT a FROM t OFFSET 2 FETCH FIRST 5 ROWS ONLY` gives one error, and none says that `FETCH FIRST` appears twice
- no test or build runs sqlite3
- SQLite's fixture, the conformance harness and every corpus accepted-list are unchanged
- no `SCAFFOLD(M20-28)` marker is left

## Out of scope

- removing `LIMIT` and `RETURNING` from `ansi` (03)

## Docs

- design.md "Where the code is today"; the row about SQLite in roadmap.md's table of differences

## Answer

Parts 1 and 2 are done.

SQLite extends nothing. It registers 11 of `ansi`'s hooks and 17 of its own, listed in `it_registers_each_of_its_constructs_by_name` (`chronicle-dialects/tests/sqlite.rs`), which also holds every form below. Each was run in sqlite3 3.54.0 during development; nothing in the repository runs it.

Now an error in SQLite, as in sqlite3:

- expressions: `EXTRACT(.. FROM ..)`, `TRIM(BOTH .. FROM ..)`, `SUBSTRING(.. FROM ..)`, `OVERLAY(..)`, `INTERVAL`, typed literals, `ARRAY[..]` as a value, `STRUCT(1 AS a)`, `x::type`, `ILIKE`, `SIMILAR TO`, `= ANY (SELECT ..)`, `f(SELECT 1)`, `EXISTS (1)`, `CURRENT_DATE(1)`
- queries: a bracketed query as a statement or an operand of a set operator, `UNION DISTINCT`, `EXCEPT ALL`, `INTERSECT ALL`, `main.t.*`, a window frame that starts at `UNBOUNDED FOLLOWING`, `FETCH FIRST`
- statements: `MERGE`; `CREATE OR REPLACE`, `CREATE TABLE x (a) AS ..`, a column after a constraint, `DEFAULT 1 + 2`, `REFERENCES main.t`; `DROP SCHEMA`, `DROP TABLE t, u`, `CASCADE`; `ALTER TABLE IF EXISTS`, several actions, `ALTER COLUMN .. TYPE`, `ADD PRIMARY KEY`; `VALUES (DEFAULT)`, `SET a = DEFAULT`, `SET t.a = 1`, `UPDATE t x`; `DELETE FROM t x`, `DELETE .. USING`; `PRAGMA x = ?`, `= X'00'` and `= 1_0`
- words that are names elsewhere: `OVER indexed`, `WINDOW filter AS ()`, `cast.*`, `raise.*`, `current_date.*`, `UNIQUE (cast)`, `PRIMARY KEY (raise)`

Read differently: `a IS b` compares, so `a IS UNKNOWN` names a column; `POSITION(..)`, `ANY (b)` and `STRUCT(1)` are plain calls; the comparison operators group from the left (`a < b < c`); the set operators are on one level; keywords SQLite does not reserve are names.

`ansi::Fetch` stands where `Limit` does and not beside it. `OFFSET` and `FETCH` begin its clause, so neither is an alias without `AS` in `ansi`, Postgres and Snowflake.

Postgres and Snowflake replace it with a hook of their own (`replace`): Postgres has no `PERCENT` and takes a number, a literal or brackets as the count; Snowflake takes digits or `NULL` alone, has neither `PERCENT` nor `WITH TIES`, and lets every word but `FETCH` be left out.

### Part 2

SQLite now also rejects, as sqlite3 does, each with one error at the name, size or literal that is wrong:

- types: `foo.bar`, `geometry('POINT', 4326, 1)`, `int(1_0)`, `int(?)`, and in `CAST` the eight names that are no type: `CAST(1 AS left)`, `CAST(1 AS indexed)`, `CAST(1 AS natural(1))`. A size may have a sign, which it could not before: `int(-1)`
- names with too many parts, wherever a name stands: `x.main.t` for a table, in every statement that names one; `a.b.c.d` for a column; `main.f(1)` for a function; `PRAGMA a.b.c`
- `X'0'`: a blob with an odd number of digits

What decides it is the dialect's data; the parser knows no dialect:

- a word states the places where it may be a name: `NamePlaces`, a set of `NamePosition`s, in place of `AsName`. `NamePosition` moved to `chronicle-language`, and gained `Operand` (the first name of an expression) and `Setting`. The eight words name anything but a type; `CAST`, `RAISE` and the three `CURRENT_` words begin no expression
- `NameDepth` says whether the grammar holds names to their most parts, `TypeNames` and `TypeArguments` how a type is written, `HexStrings` what a hex string holds. A dialect that states nothing keeps the rule it had, so `ansi`, Postgres and Snowflake parse as before. Postgres and Snowflake state theirs in M20-30

`Cast`, `CurrentTime` and `Raise` stay: the data refuses the same SQL, but these hooks say what is missing after the word (``expected `(` ``), which tests pin. `query_words_as_names` stays too: `WITH` is a name depending on whether a query can begin there, which is no place of a name.

`SELECT a FROM t OFFSET 2 FETCH FIRST 5 ROWS ONLY` gives one error, in every dialect. This is the one change in `ansi`, Postgres and Snowflake: a `FETCH` after an `OFFSET` that failed belongs to that clause.

Compared with sqlite3 3.54.0 over 121,017 inputs, SQLite accepts none that sqlite3 is seen to reject, and rejects nothing it accepted before that sqlite3 accepts.
