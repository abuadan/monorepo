# M8-05 SQL-defined types

Type: task
Status: open
Blocked by: chronicle-m08-types/04, chronicle-m07-names/12

## Goal

Types created in SQL (`CREATE DOMAIN`, `CREATE TYPE ... AS ENUM`, composites, ranges) are catalog objects filled into generic kinds implemented once (decisions.md, 13 December 2026, D6).

## Slice

`CREATE TYPE status AS ENUM ('open', 'closed')` and a column of type `status`: `WHERE status = 'opne'` is an error (not a member), and a column declared with an undeclared type name is `Unknown`.

## Touches

- generic kinds: domain (inherits its base type's capabilities and casts), enum (literal validation is membership; enum to text is an explicit cast by default), composite, range; dialects choose which they support and may add kinds
- `ObjectKey::Type`; `SchemaChange` create, alter and drop for types (removing an enum value is a data-safety concern for rules on top)
- column types in the AST are names the binder resolves; an undeclared name is `Unknown`

## Done when

Tests first (conventions.md).

- one test per kind
- test: removing an enum value is a `SchemaChange` the catalog records

## Out of scope

- data-safety rules about enum changes (on top; grooming item 8)

## Docs

- roadmap.md types
