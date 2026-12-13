# M13-04 Name unnamed subqueries and columns

Type: task
Status: open
Blocked by: chronicle-m13-lint/01, chronicle-m07-names/04

## Goal

Unnamed subqueries and output columns are keyed by position, so their lineage can only be matched between commits by content (whether lineage is compared between commits is Q6b; fingerprints are built on top, decisions.md D24) ([design.md, identity in the semantic model](../../../rust/crates/chronicle/design.md#identity-in-the-semantic-model)). A lint suggesting names lets a project move to purely name-based keys.

## Slice

`SELECT a + b FROM (SELECT ...) WHERE x IN (SELECT ...)` warns once per unnamed output column and once per subquery without an alias (where the dialect allows one), each with a fix inserting `AS <name>`.

## Done when

Tests first (conventions.md).

- each warning tested by kind and span; the fix re-parses
- named columns, aliased subqueries and `*` produce no warning
- the rule obeys `--allow` / `--deny` (M13-03)

## Out of scope

- choosing names automatically beyond a placeholder the user edits
