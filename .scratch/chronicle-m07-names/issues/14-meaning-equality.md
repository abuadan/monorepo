# M7-14 Meaning equality of expressions

Type: task
Status: open
Blocked by: chronicle-m07-names/04, chronicle-m07-names/06

## Goal

Correctness checks such as `GROUP BY` need to know when two expressions mean the same thing after binding (decisions.md, 13 December 2026, D24).

## Slice

`SELECT t.a + b FROM t GROUP BY a + b` finds the two expressions equal when `a` resolves to `t.a`; `SELECT b + a ... GROUP BY a + b` does not.

## Touches

- meaning equality and a matching hash on the semantic model: resolved ids, dialect-folded names, operator identity, resolved function signatures (M8), arguments by resolved parameter, literals by type and value, explicit collation as part of the expression
- no commutativity, no rewriting; equality is structural, not value (`random()` equals `random()`)
- the result is a certainty: equal, different, or `Unknown` with a reason when an operand is unbound or tainted
- defined within one engine only

## Done when

Tests first (conventions.md).

- tests for each rule above
- test: an unbound operand gives `Unknown`, and a check using it reports nothing

## Out of scope

- the `GROUP BY` check and its dialect policies (M8-03)
- fingerprints for comparisons and duplicates (on top)

## Docs

- design.md meaning
