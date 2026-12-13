# M10 Lineage

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

Column-level lineage from each output column back to its sources, across a whole project, with broken edges explained from migration history.

## What a user can do when it is done

`chronicle --dialect postgres --migrations ... --project models/ --lineage` prints the lineage graph; the catalog and lineage are written to a manifest other tools can query (format researched in 04).

## Done when

- lineage through views and CTE chains across files, built from the semantic model's column derivation (decisions.md D21)
- a broken edge names the statement that dropped or renamed the column
- the relational IR track: a consumer written against the IR works unchanged on an unseen test dialect (D18); a single-use CTE and the same subquery give the same IR; `USING` gives one merged column and `ON` two
- a test-only crate builds `Project(Filter(Scan))` from public API alone

## Notes

Lineage (02, 03) and the relational IR (01, 06) are separate tracks on top of the semantic model (D21); lineage does not wait for the IR.

**Open (Q6b, grooming item 5):** whether lineage is stored and compared between commits, or rebuilt from sources by the same Chronicle build, which would leave the manifest (04, 05) as an export only. Until then the 6 December rule stands: outputs go in a queryable manifest, not JSON or TOML.

Detailed design: `roadmap.md (relational IR and lineage sections)`.

## Tickets

- [M10-01 Relational IR per statement](issues/01-relational-summary.md)
- [M10-02 Column lineage for a project](issues/02-project-column-lineage.md)
- [M10-03 Broken edges from SchemaChange history](issues/03-broken-edges-from-history.md)
- [M10-04 Research: manifest format for Chronicle's outputs](issues/04-research-manifest-format.md)
- [M10-05 Write lineage and catalog to the manifest](issues/05-write-manifest.md)
- [M10-06 Planner door check](issues/06-planner-door-check.md)
