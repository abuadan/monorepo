# M10 Lineage

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

Column-level lineage from each output column back to its sources, across a whole project, with broken edges explained from migration history.

## What a user can do when it is done

`chronicle --dialect postgres --migrations ... --project models/ --lineage` prints the lineage graph; the catalog and lineage are written to a manifest other tools can query (format researched in 04).

## Done when

- the relational summary is the same for a query written with a CTE, a subquery or a join in `USING` form
- a broken edge names the statement that dropped or renamed the column
- a test-only crate builds `Project(Filter(Scan))` from public API alone

## Notes

Outputs go in a queryable manifest, not JSON or TOML (decisions.md, 6 December 2026). 04 researches the format; 05 writes it.

Detailed design: `roadmap.md (relational summary and lineage sections)`.

## Tickets

- [M10-01 Relational summary per query](issues/01-relational-summary.md)
- [M10-02 Column lineage for a project](issues/02-project-column-lineage.md)
- [M10-03 Broken edges from SchemaChange history](issues/03-broken-edges-from-history.md)
- [M10-04 Research: manifest format for Chronicle's outputs](issues/04-decide-machine-output.md)
- [M10-05 Write lineage and catalog to the manifest](issues/05-lineage-catalog-export.md)
- [M10-06 Planner door check](issues/06-planner-door-check.md)
