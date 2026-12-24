# M20-32 Postgres queries and expressions

Type: task
Status: open
Blocked by: chronicle-m20-base/20, chronicle-m20-base/33

## Goal

Postgres syntax inside queries and expressions parses through hooks at the places 11 built (D90), and the frozen corpus reaches M20's floor (D86). Split from 20 on 23 December 2026; the measurement behind the numbers is in 20's Goal.

## Slice

These parse with `--dialect postgres` (the number of rejected cases that need each, where one was counted):

- `FOR UPDATE` and `FOR SHARE`, with `NO KEY`, `KEY`, `OF`, `SKIP LOCKED` and `NOWAIT` (79)
- a function call in `FROM` (48), with `WITH ORDINALITY` (1)
- `DISTINCT ON` (21)
- `FILTER (WHERE ..)` after an aggregate (21)
- `LATERAL` (19)
- column aliases after a table in `FROM`: `(VALUES (1)) AS x (a)` (13)
- the small ones: `@>` and `<@` (11), array subscripts (10), `OFFSET` before `LIMIT` (10), `COLLATE` (9), `ORDER BY` inside an aggregate (9), `~` and its kin (7), `ILIKE` (6), `^` (6), `(row).*` (5), `timestamp without time zone`, as `pg_dump` writes the type (5), typed literals such as `TIMESTAMPTZ '..'` (4), `AT TIME ZONE` (2), `->`, `->>` and `#>>` where they fail today (2), `a => 1` (2), `t.*` as an argument (2), `&` (1), a word such as `at` as an alias (1)
- `x::type` gets its node shape (Comments)
- `name.*` as an expression: `CREATE TRIGGER .. WHEN (OLD.* IS DISTINCT FROM NEW.*) ..`. No corpus case has it

## Touches

- `chronicle-dialects/src/postgres/`: hooks at the clause, expression, table, infix and postfix places, and table entries where the operator table can say it
- a table entry that is another spelling of a usual operator says so (`a ISNULL` is `a IS NULL`; 33)
- each construct leaves the dialect's list of what is not supported yet in the same change (D93)
- lowering of the dialect's own node kinds is 21: until then each of them is counted as `DialectSyntax`

## Done when

Tests first (conventions.md).

- each listed construct parses through its hook or table entry, tested by kind and span
- at least 95% of the frozen corpus parses, or each cause that remains is listed in this ticket's Answer for 21, with its number of cases
- the rate, overall and per source, is recorded in the Answer, and no accepted-list case regresses

## Out of scope

- lowering of the dialect's own node kinds (21)

## Docs

- design.md "Where the code is today"

## Comments

- 22 December 2026: 15 flattens left-associative chains but leaves `::` casts nested, bounded by the nesting limit (`x::int::text` is two nested `BinaryExpression`s; past 256 casts, `nesting_too_deep`), because the right side of `::` is a type, not an expression (15's Answer; the M20-16/15/08 review panel, J14, ruled). The `x::type` cast hook this ticket adds gives `::` its node shape, chained casts included.
- 23 December 2026 (30's Answer): `FROM user` is read by the hook `UserTable`, which goes when a function is read in a `FROM`, with `FROM current_date` and the other bare calls. Also from 30: `a ISNULL` and `a NOTNULL`; `ONLY` before a table in `FROM`, `DELETE` and `UPDATE`; `position(a = b IN c)`, `a + ANY (b)` and `datetime 'x'` (any type name before a string); and the entries under M20-32 in `chronicle-dialects/tests/lists/postgres_accepted_wrongly.sql`. One is not of Postgres alone: `ORDER BY` and `LIMIT` before a set operator (`SELECT 1 ORDER BY 1 UNION SELECT 2`, `SELECT 1 LIMIT 1 UNION SELECT 2`) are accepted wrongly by `sqlite` as well, so this ticket puts that right in both and empties `sqlite_accepted_wrongly.sql`.
