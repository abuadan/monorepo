# M20-29 `NULL`, `TRUE` and `CURRENT_DATE` are not columns

Type: task
Status: resolved
Blocked by: none (12 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/12-ansi-as-a-dialect.md`)

## Goal

A word that is a value lowers as that value, not as a column of that name. Split from 12 on 22 December 2026. It must land before M22 binds columns.

## Slice

Today `NULL` and `null` are unequal after lowering, and a visitor that renames columns renames `NULL`. `ansi` declares a table of literal words, each with a typed meaning; the parser gives each meaning a core node kind, and lowering reads the kind, never the text (D73, D90).

## Touches

- a dialect table of literal words with a typed meaning: null, true, false, a function written without brackets (`CURRENT_DATE`, `CURRENT_TIMESTAMP`, ...). It is data in the `Syntax`, inherited through `.extends`, and each word must be declared
- core node kinds for the meanings, with views, contracts (`contract` in `chronicle-dialect-testing`) and AST values. A literal word followed by `.` or `(` stays a name or a call
- `USER` and `VALUE` stay columns: D82 lets them be names
- `NULL` where the grammar already reads it as a keyword (`IS NULL`, `NOT NULL`) is unchanged. `DEFAULT NULL` holds an expression, so its `NULL` was a column and becomes the null value

## Done when

Tests first (conventions.md).

- `SELECT NULL` and `SELECT null` are equal, and neither they nor `TRUE` and `CURRENT_DATE` lower to a column
- a visitor that renames every column leaves them alone
- a dialect that declares no such table reads `TRUE` as a column
- the tree snapshots that contain one of these words change, and only those: each is shown to the user before it is edited. Accepted-lists are unchanged

## Out of scope

- the types of the values (M23)

## Docs

- design.md's table of dialect parts; the row about `NULL` in roadmap.md's table of differences

## Answer

Built as planned. A dialect declares its literal words with `.literal_words(LiteralMeaning, words)`; `LiteralMeaning` is `Null`, `True`, `False` or `Call` (a function called without brackets). `.extends` inherits them and `.without_literal_words(words)` drops inherited ones. The table is part of the `Syntax` (`chronicle-parser/src/syntax/literal_words.rs`) and of its equality.

- **Build errors:** a word the dialect does not declare (`UndeclaredWord`), a word with two meanings (`ConflictingLiteralWord`), dropping a word the base does not have, or dropping one twice (`UnknownLiteralWord`). Drops come first, so a dialect gives an inherited word another meaning by dropping and declaring it.
- **Parser:** one check, `literal_word_at` in `grammar/expr.rs`, after hooks and prefix operators and before names. It takes an unquoted word with no `.` or `(` after it, whether or not the dialect reserves the word. The engine names no SQL word.
- **Tree, views, AST:** the core kinds `NullLiteral`, `TrueLiteral`, `FalseLiteral` and `BareCallExpr`, each around one keyword token; `Expr::{Null, True, False, BareCall}` in the views; `ExprKind::{Null, Boolean, BareCall { function }}` in the AST, the function's name upper-cased. Visitors visit nothing inside them.
- This is a fact about parsing, not a declaration of a function: signatures are M23's (D90, D11).

**Correction.** This ticket says `DEFAULT NULL` is already read as a keyword. It was not: `column_constraint` in `ansi/schema_statements.rs` reads what follows `DEFAULT` as an expression, so its `NULL` was a column and is now the null value. `NULL` after `IS` and in `NOT NULL` is a keyword, as before.

**No existing expected tree changed,** so there was none to show the user, and the accepted-lists are unchanged.

### Which dialect has which word

`ansi` has 15: `NULL`, `TRUE`, `FALSE`, `CURRENT_DATE`, `CURRENT_TIME`, `CURRENT_TIMESTAMP`, `LOCALTIME`, `LOCALTIMESTAMP`, `CURRENT_USER`, `SESSION_USER`, `SYSTEM_USER`, `CURRENT_ROLE`, `CURRENT_CATALOG`, `CURRENT_SCHEMA`, `CURRENT_PATH`. A word documented only with brackets counts as lacking. Checked against each database's own documentation on 23 December 2026:

| Dialect | Drops | Source |
|---|---|---|
| `postgres` | `CURRENT_PATH` (listed as reserved in the standard only) | [session functions](https://www.postgresql.org/docs/19/functions-info.html), [date and time](https://www.postgresql.org/docs/19/functions-datetime.html), [boolean](https://www.postgresql.org/docs/19/datatype-boolean.html), [comparison](https://www.postgresql.org/docs/19/functions-comparison.html), [Appendix C](https://www.postgresql.org/docs/19/sql-keywords-appendix.html) |
| `snowflake` | `CURRENT_ROLE`, `CURRENT_SCHEMA` (only with brackets); `SESSION_USER`, `SYSTEM_USER`, `CURRENT_CATALOG`, `CURRENT_PATH` (not documented) | [context functions](https://docs.snowflake.com/en/sql-reference/functions-context), [CURRENT_ROLE](https://docs.snowflake.com/en/sql-reference/functions/current_role), [CURRENT_SCHEMA](https://docs.snowflake.com/en/sql-reference/functions/current_schema), [CURRENT_USER](https://docs.snowflake.com/en/sql-reference/functions/current_user), [CURRENT_DATE](https://docs.snowflake.com/en/sql-reference/functions/current_date), [CURRENT_TIME](https://docs.snowflake.com/en/sql-reference/functions/current_time), [CURRENT_TIMESTAMP](https://docs.snowflake.com/en/sql-reference/functions/current_timestamp), [LOCALTIME](https://docs.snowflake.com/en/sql-reference/functions/localtime), [LOCALTIMESTAMP](https://docs.snowflake.com/en/sql-reference/functions/localtimestamp), [reserved words](https://docs.snowflake.com/en/sql-reference/reserved-keywords), [booleans](https://docs.snowflake.com/en/sql-reference/data-types-logical) |
| `sqlite` | `LOCALTIME`, `LOCALTIMESTAMP`, `CURRENT_USER`, `SESSION_USER`, `SYSTEM_USER`, `CURRENT_ROLE`, `CURRENT_CATALOG`, `CURRENT_SCHEMA`, `CURRENT_PATH` | [`literal-value`](https://www.sqlite.org/lang_expr.html), [keywords](https://www.sqlite.org/lang_keywords.html), [booleans](https://www.sqlite.org/datatype3.html) |

Two cases are not clear-cut:

- SQLite reads `TRUE` and `FALSE` as booleans only where the name means nothing else, so a column named `true` wins there. They are literal words here all the same.
- `UNKNOWN` is a value in none of the three, so it stays a column. Postgres documents it only in `IS [NOT] UNKNOWN`; Snowflake ([ternary logic](https://docs.snowflake.com/en/sql-reference/ternary-logic)) and SQLite do not document even that. Both dialects accept `IS UNKNOWN` through `ansi`, as before this ticket.
