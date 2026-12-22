# M22-07 Views and `CREATE ... AS`

Type: task
Status: open
Blocked by: chronicle-m22-binding/03, chronicle-m22-binding/06, chronicle-m22-binding/08

## Goal

Models define views and `CREATE TABLE ... AS`; their columns come from binding their query, so downstream models are checked against them (D13).

## Slice

`revenue.sql` reads `v_orders.total` where `v_orders` is a view in another file; renaming the column in the view breaks `revenue.sql` with labels at both.

## Touches

- a relation's columns derived from its bound query, aliases included
- a view read by another view is bound on demand, whatever the file order; a view cycle is one error naming the cycle
- views are a core building block with dialect policies (D13): a re-resolution policy and a drop policy. This ticket implements Postgres's (follow identity: a view keeps pointing at the objects it was created against, renames included, and its `*` was expanded at creation; refuse a drop that breaks a view unless `CASCADE`); other engines' come with their dialects, each with a corpus case
- a view is lowered with its query (M20-17) but is not a definition yet, so reading a view gives a false "no table named"; that goes
- a statement's query binds against the catalog as it stood before that statement: `CREATE TABLE t AS SELECT * FROM t` with no earlier `t` is an unknown table, not a read of itself (today it resolves to itself, pinned by `a_ctas_reading_its_own_name_resolves_to_itself` in `chronicle-binder/src/tests.rs`; carried from the deleted M7-02)

## Done when

Tests first (conventions.md).

- view columns derived, including aliases and `*` (expanded by 08); when a view's `*` is re-expanded follows the dialect's re-resolution policy (D13), which this ticket owns
- views read in either file order
- a view cycle is one error naming the cycle
- a `CREATE ... AS` that reads its own name, with no earlier definition, is an unknown table
- in one file, `DROP TABLE t` while a view reads `t` follows Postgres's drop policy

## Out of scope

- materialised view freshness (M24)

## Docs

- design.md catalog (views), if the policies differ
