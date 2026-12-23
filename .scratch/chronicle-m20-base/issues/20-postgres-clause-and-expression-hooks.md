# M20-20 Postgres clauses, expressions and `ALTER TABLE` forms

Type: task
Status: open
Blocked by: chronicle-m20-base/03 (18 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/18-frozen-postgres-corpus.md`)

## Goal

Postgres syntax inside the core statements parses through hooks at the places 11 built (D90). Split from 07 on 14 December 2026.

## Slice

`x::type`, `DISTINCT ON`, `ILIKE`, `RETURNING *` (`RETURNING` with expressions already parses), `ON CONFLICT`, array subscripts, and `ALTER TABLE ONLY ... ADD CONSTRAINT` and `... OWNER TO` parse with `--dialect postgres`.

Also, found by 19:

- `INSERT`, `UPDATE` and `DELETE` inside `WITH` (67 frozen cases hold one; decided by the user on 19's plan)
- `name.*` as an expression: `CREATE TRIGGER .. WHEN (OLD.* IS DISTINCT FROM NEW.*) ..`. No corpus case has it
- column aliases after a table in `FROM`: `(VALUES (1)) AS x (a)`
- `timestamp without time zone`, as `pg_dump` writes the type
- `COLLATE` and `&` inside an expression, which with array subscripts are all that stops six `CREATE INDEX` cases

## Touches

- `chronicle-dialects/src/postgres/` (a folder since 19, one module per kind of construct; its words are in `words.rs`): hooks at the clause, expression, infix and postfix places, and table entries where the operator table can say it; the exact list comes from the frozen corpus (18) and 03's Answer
- `INSERT`, `ALTER TABLE`, `CREATE TABLE` and `SELECT` are Postgres's own hooks, over the shared parsing functions and the same core kinds (D74)
- lowering is 21: until then each construct is counted as `DialectSyntax`

## Done when

Tests first (conventions.md).

- each listed construct parses through its hook or table entry, tested by kind and span
- the frozen corpus's parse rate, overall and per source, is recorded in this ticket's Answer, and no accepted-list case regresses

## Out of scope

- statements with new first words (19; its Answer lists what it left out); lowering (21)

## Docs

- design.md "Where the code is today"

## Comments

- 22 December 2026: 15 flattens left-associative chains but leaves `::` casts nested, bounded by the nesting limit (`x::int::text` is two nested `BinaryExpression`s; past 256 casts, `nesting_too_deep`), because the right side of `::` is a type, not an expression (15's Answer; the M20-16/15/08 review panel, J14, ruled). The `x::type` cast hook this ticket adds gives `::` its node shape, chained casts included.
