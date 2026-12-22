# M22-02 Binding reads only semantic models

Type: task
Status: open
Blocked by: chronicle-m21-project/03 (06, 10 and 17 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/06-owned-ast-shape.md`, `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`, `chronicle-archive/chronicle-m20-base/issues/17-owned-ast-statements-and-effects.md`)

## Goal

Binding reads only semantic models; there is no catalog lookup interface under binding (D29, D30). Today the binder depends on `chronicle-catalog` and asks a `Catalog`; that direction is reversed so the catalog can build on semantic models.

## Slice

The M7-01 behaviour is unchanged for a user (`CREATE TABLE orders (...); SELECT * FROM order_lines;` reports `order_lines` unknown), but definitions come from the semantic model of the statements that define them, and `chronicle-binder` no longer depends on `chronicle-catalog`.

## Touches

- `chronicle-binder`: definitions collected from bound DDL into the model (relations first; columns come in 05); references resolved against definitions, never against a store
- an unresolved name is never dropped: it stays in the model with its span, expected kind (table, column, function, type) and `Unknown(reason)` (D29); 09 gives the reason its full type
- `ObjectKey`, `SchemaChange` and key construction move to where both crates can use them without the binder depending on the catalog; which crate owns them is decided in design.md's crate map first (D27)
- `chronicle-catalog` depends on `chronicle-binder` (dashed arrow in design.md today)
- "did you mean" help keeps working over the model's definitions (D77)

## Done when

Tests first (conventions.md).

- the existing binder and CLI tests pass with no change to their expected output
- `cargo tree -p chronicle-binder` shows no `chronicle-catalog`
- an unknown table is in the model with its span, expected kind and reason, and the binder's API returns it

## Out of scope

- cross-file binding (03); certainty states beyond what today's tests need (09)

## Docs

- design.md crate map and dependency diagram (remove the "today; reversed by D29" arrow), roadmap.md (Where we are), `chronicle-binder` and `chronicle-catalog` `//!` docs
