# M7-12 Open catalog object kinds and descriptions

Type: task
Status: open
Blocked by: chronicle-m07-names/03, chronicle-m07-names/06

## Goal

The catalog holds more than relations, and dialects can add kinds of their own (decisions.md, 13 December 2026, D11). Descriptions are catalog facts (D17).

## Slice

A Postgres file with `CREATE SEQUENCE`, `CREATE INDEX`, `CREATE FUNCTION` and `COMMENT ON COLUMN orders.id IS '...'` puts each in the catalog; `COMMENT ON COLUMN orderz.id` reports an unknown table; a test dialect adds its own kind.

## Touches

- core kinds: schema, relation (table, view, materialised view, external, temporary), column (ordinal, type name, nullability, default, generated or identity, collation), type, constraint, function and operator (signature, volatility, null behaviour, and for table functions output columns and row behaviour, D23 item 3), sequence, index
- a way for a dialect to add a kind and to bind a core kind to its own spelling (a BigQuery dataset is a schema)
- `ObjectKey` and `SchemaChange` create, alter, drop and rename for every kind; certainty per property (M7-06)
- descriptions from `COMMENT ON`, inline `COMMENT '...'` and `OPTIONS(description = ...)`, per dialect; error messages never quote them
- access statements (`GRANT`, `REVOKE`, `ALTER ... OWNER TO`, `CREATE POLICY`) bind the names they mention and store nothing (D15)

## Done when

Tests first (conventions.md).

- test per core kind: created, found by key, dropped
- test: a description is stored and a statement naming an unknown object is an error
- test: `GRANT SELECT ON orderz TO analyst` is an unknown table; the role is never looked up

## Out of scope

- statistics (a crate on top, D16)
- SQL-defined types (M8-05)

## Docs

- roadmap.md catalog and binder
