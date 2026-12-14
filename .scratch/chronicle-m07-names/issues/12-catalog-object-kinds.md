# M7-12 Open catalog object kinds and descriptions

Type: task
Status: open
Blocked by: chronicle-m07-names/03, chronicle-m07-names/06

## Goal

The catalog holds more than relations, and dialects can add kinds of their own (decisions.md, 13 December 2026, D11). Descriptions are catalog facts (D17).

## Slice

An ANSI SQL file with `CREATE SEQUENCE`, `CREATE FUNCTION` and `GRANT SELECT ON orders TO analyst` puts the sequence and function in the catalog and binds `orders` in the `GRANT`; `GRANT SELECT ON orderz TO analyst` reports an unknown table; a test dialect adds its own kind; a description set through the catalog API is stored with its provenance.

## Touches

- core kinds: schema, relation (table, view, materialised view, external, temporary; partitioning and clustering keys as relation properties, D16, whose spellings such as Postgres `PARTITION BY` or BigQuery `CLUSTER BY` are dialect syntax), column (ordinal, type name, nullability, default, generated or identity, collation), type, constraint, function and operator (signature, volatility, null behaviour, and for table functions output columns and row behaviour, D23 item 3), sequence, index
- a way for a dialect to add a kind and to bind a core kind to its own spelling (a BigQuery dataset is a schema)
- `ObjectKey` and `SchemaChange` create, alter, drop and rename for every kind; certainty per property (M7-06)
- two core building blocks (meaning, defined once): **description** of any object (D17; error messages never quote it) and **access statement** (binds the object and column names it mentions, stores nothing about principals or privileges, D15)
- ANSI SQL spellings, in the ANSI grammar: `GRANT` and `REVOKE` (the parser skips them today as statements starting with an unknown word). ANSI SQL has no statement for descriptions
- dialect spellings are not added here: Postgres `COMMENT ON`, `ALTER ... OWNER TO`, `CREATE POLICY` and `ENABLE ROW LEVEL SECURITY` are Postgres syntax hooks in M11-01; Snowflake's inline `COMMENT '...'` and BigQuery's `OPTIONS(description = ...)` come with those dialects (chronicle-later). Each binds its spelling to the building block (D23; ANSI SQL versus dialect syntax: GLOSSARY.md; ownership clarified 14 December 2026)

## Done when

Tests first (conventions.md).

- test per core kind: created, found by key, dropped
- test: a description set through the catalog API is stored with its provenance, and one naming an unknown object is an error (dialect spellings that set descriptions need dialect lowering hooks, M7-15, so the first one is tested in M11-01)
- test: `GRANT SELECT ON orderz TO analyst` is an unknown table; the role is never looked up

## Notes

- `CREATE INDEX` is not ANSI SQL, and no grammar parses it today (checked 14 December 2026). The core `index` kind is filled by dialect spellings (Postgres `CREATE INDEX` as a Postgres syntax hook), so this ticket tests the index kind through the catalog API.

## Out of scope

- statistics (a crate on top, D16)
- SQL-defined types (M8-05)

## Docs

- roadmap.md catalog and binder
