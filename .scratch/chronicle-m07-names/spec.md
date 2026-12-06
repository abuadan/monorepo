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
- `SELECT *` over incomplete metadata is `Partial`, never an error
- every core CST construct lowers to the owned AST

## Notes

Each ticket widens the owned AST, catalog, binder and CLI just enough for its check. Rules that hold throughout: unknown is not wrong; every result points back to source; R1 to R14.

Detailed design: `roadmap.md (owned AST, catalog and binder, project analysis sections)`.

## Tickets

- [M7-01 Unknown table, end to end](issues/01-unknown-table-tracer.md)
- [M7-02 Projects across files, in any order](issues/02-project-across-files.md)
- [M7-03 Unknown column, qualifiers and aliases](issues/03-unknown-column-qualifiers-aliases.md)
- [M7-04 CTEs and subqueries](issues/04-ctes-and-subqueries.md)
- [M7-05 Views and CREATE ... AS](issues/05-views-and-ctas.md)
- [M7-06 Complete, Partial or Unresolved results](issues/06-unknown-is-not-wrong.md)
- [M7-07 Per-file context: search_path and temp tables](issues/07-per-file-context.md)
- [M7-08 Owned AST completeness, visitors and printing](issues/08-ast-completeness.md)
- [M7-09 Research: what a dbt build leaves in `target/run/`](issues/09-research-dbt-build-output.md)
