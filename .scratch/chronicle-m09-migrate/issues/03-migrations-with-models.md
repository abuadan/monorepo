# M9-03 Migrations combined with models

Type: task
Status: open
Blocked by: chronicle-m09-migrate/01, chronicle-m07-names/02, chronicle-m07-names/09

## Goal

The catalog compares replayed migrations and project definitions. A model's broken reference should tell the whole story, and schema changes belong in migrations.

## Slice

A model selecting `orders.amount` gets one error with labels at the select, the create and the drop; a project file with `ALTER TABLE orders ...` gets "schema change in a project file: move it into the migrations set".

## Touches

- catalog sources side by side: replayed migrations and project definitions
- the project-file schema-change finding and its exemption for objects the same file defines (**Open, grooming item 8:** whether this is a core correctness rule or a habits rule on top, and how it relates to data-safety rules)
- sources compared per environment as D10 facts; a disagreement is `Conflicting`
- project files exclude the `--migrations` path, so `--project .` does not read migrations twice

## Done when

Tests first (conventions.md).

- test: three-label dropped-column error
- test: a renamed column names its new name as the fix
- test: `ALTER TABLE orders` in a project file gets the finding and is not applied
- test: `DROP TABLE IF EXISTS s; CREATE TABLE s ...` gets no finding
- test: `--project .` with migrations under `db/migrations/` reads each migration once

## Out of scope

- snapshot drift (M11)

## Docs

- roadmap.md
