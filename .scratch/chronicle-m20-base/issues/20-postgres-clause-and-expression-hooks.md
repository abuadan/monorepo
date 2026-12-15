# M20-20 Postgres clauses, expressions and `ALTER TABLE` forms

Type: task
Status: open
Blocked by: chronicle-m20-base/03, chronicle-m20-base/18

## Goal

Postgres syntax inside the core statements parses through hooks at the places 11 built (D90). Split from 07 on 14 December 2026.

## Slice

`x::type`, `DISTINCT ON`, `ILIKE`, `RETURNING`, `ON CONFLICT`, array subscripts, and `ALTER TABLE ONLY ... ADD CONSTRAINT` and `... OWNER TO` parse with `--dialect postgres`.

## Touches

- `chronicle-dialects/src/postgres.rs`: hooks at the clause, expression, infix and postfix places, and table entries where the operator table can say it; the exact list comes from the frozen corpus (18) and 03's Answer
- `ALTER TABLE` forms extend the core statement form; each that shares first words with a core form has a dispatch test
- lowering is 21: until then each construct is counted as `DialectSyntax`

## Done when

Tests first (conventions.md).

- each listed construct parses through its hook or table entry, tested by kind and span
- the frozen corpus's parse rate, overall and per source, is recorded in this ticket's Answer, and no accepted-list case regresses

## Out of scope

- statements with new first words (19); lowering (21)

## Docs

- design.md "Where the code is today"
