# M7-13 Constraints as catalog facts with a trust level

Type: task
Status: open
Blocked by: chronicle-m07-names/08, chronicle-m07-names/12

## Goal

Constraints are facts consumers can rely on to the degree they choose (decisions.md, 13 December 2026, D7). Today column-level `PRIMARY KEY`, `UNIQUE` and `NOT NULL` are dropped during lowering, although decisions.md (12 December) says they are kept.

## Slice

`CREATE TABLE orders (id int PRIMARY KEY, customer_id int REFERENCES customers)` gives a primary key with trust `Enforced` and a foreign key bound to `customers`; Snowflake's `PRIMARY KEY` gets trust `Declared`, and `RELY` raises it to `Relied`.

## Touches

- kind (primary key, unique, foreign key with bound targets, check, not null), columns, trust `Enforced | Declared | Relied | NotValidated | Unknown`
- each dialect declares the default trust per kind; syntax changes it (`NOT ENFORCED`, `RELY`, `NOT VALID`)
- nullability is a column property, from `NOT NULL`, primary keys and domains
- `CHECK` expressions stored with their columns; typing them is M8-02; evaluating them against literal `INSERT` values is chronicle-later
- adding or dropping a constraint is a `SchemaChange`

## Done when

Tests first (conventions.md).

- test: column-level and table-level constraints both recorded, with the dialect's default trust
- test: `RELY` and `NOT ENFORCED` change trust
- test: a foreign key to an unknown table is an unknown-table error

## Out of scope

- the "relying on an unenforced key" check (a habits rule on top, M13)

## Docs

- roadmap.md owned AST and catalog
