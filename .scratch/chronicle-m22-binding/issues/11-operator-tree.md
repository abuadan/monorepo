# M22-11 The operator tree

Type: task
Status: open
Blocked by: chronicle-m22-binding/06, chronicle-m22-binding/09

## Goal

The semantic model says what each statement does to rows: a logical operator tree built in the same walk as the side tables (D28). It is what the catalog derives object properties from (M24), and what a third-party planner may start from (D14).

## Slice

`INSERT INTO daily SELECT o.day, sum(o.amount) FROM orders o LEFT JOIN refunds r USING (id) WHERE o.ok GROUP BY o.day` has a tree write → aggregate → filter → join (left, `USING` as one merged column) → scan, scan; each operator references its AST node, and `daily`'s write feeds name their source columns.

## Touches

- operators: scan, filter, project, join, aggregate, window, set operations, sort, limit, values, write and extension; operators reference AST nodes, never copy them
- built in the binding walk, not a second pass; SQL's logical order; no rewriting, no cost
- a single-use CTE and the same subquery give the same tree; each operator records which step produced it, ignored by equality like spans
- derived from it, with D10 certainty: nullability (through outer joins), unique keys, row behaviour, and write feeds; constraints are used at the trust each property needs once M23 adds them
- `Extension` operators from relation-producing declarations, once a dialect declares one (deferred from M20-07)

## Done when

Tests first (conventions.md).

- the slice's tree, with each operator pointing at its AST node
- a column through a `LEFT JOIN` from the right side is nullable; `GROUP BY k` makes `k` a unique key of the output
- a CTE used once and the same text as a subquery give equal trees
- a well-formedness check on a tree handed back (D14) rejects an operator whose input columns do not exist

## Out of scope

- storing derived properties as catalog facts (M24); constraints and trust (M23)

## Docs

- design.md, the structures (operator tree), if the shape differs
