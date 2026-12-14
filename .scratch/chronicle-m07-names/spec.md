# M7 Names resolve

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

The first checks a user can run: every table and column a project's queries read is resolved against what the project defines, across files in any order.

## What a user can do when it is done

`chronicle --dialect postgres --project models/` reports unknown tables and columns with a second label at the definition (or "no file defines `orders`").

## Done when

- orders.sql and revenue.sql give the same result whatever order they are listed in
- a model reading a column absent from the catalog gets one error with labels at the use and the definition
- CTE rules pass on single files with no catalog
- `SELECT *` over a relation whose columns no source lists completely (`AtLeast`) is `Unknown` with a reason, never an error (decisions.md D10)
- every core CST construct has a place in the owned AST (D2), and dialect syntax lowers through its hook (D21)

## Notes

Each ticket widens the owned AST, catalog, binder and CLI just enough for its check. Rules that hold throughout: unknown is not wrong for correctness; every result points back to source; R1 to R16. Aligned with the 13 December 2026 grooming (decisions.md D1 to D24): M7-08 (core AST shape) moves first and M7-02 waits for it (D2); M7-10 to M7-15 are new core tickets, M7-15 split from M7-08 so the core shape does not wait for M6-03, numbered provisionally (milestone order is grooming item 10).

Detailed design: `roadmap.md (owned AST, catalog and binder, project analysis sections)`.

## Tickets

- [M7-01 Unknown table, end to end](issues/01-unknown-table-tracer.md)
- [M7-02 Projects across files, in any order](issues/02-project-across-files.md)
- [M7-03 Unknown column, qualifiers and aliases](issues/03-unknown-column-qualifiers-aliases.md)
- [M7-04 CTEs and subqueries](issues/04-ctes-and-subqueries.md)
- [M7-05 Views and CREATE ... AS](issues/05-views-and-ctas.md)
- [M7-06 Certainty core: known, unknown and conflicting facts](issues/06-unknown-is-not-wrong.md)
- [M7-07 Per-file context: search_path and temp tables](issues/07-per-file-context.md)
- [M7-08 Owned AST shape for core SQL, visitors and printing](issues/08-ast-completeness.md)
- [M7-09 Research: what a dbt build leaves in `target/run/`](issues/09-research-dbt-build-output.md)
- [M7-10 Checks mechanism](issues/10-checks-mechanism.md)
- [M7-11 Bind what parsed in a statement with syntax errors](issues/11-partial-binding.md)
- [M7-12 Open catalog object kinds and descriptions](issues/12-catalog-object-kinds.md)
- [M7-13 Constraints as catalog facts with a trust level](issues/13-constraints-with-trust.md)
- [M7-14 Meaning equality of expressions](issues/14-meaning-equality.md)
- [M7-15 Dialect lowering hooks and Extension declarations](issues/15-dialect-lowering-hooks.md)
