# M21-03 Layered resolution context; no default schemas

Type: task
Status: open
Blocked by: chronicle-m21-project/02

## Goal

Every name is qualified from a stated context, never from a dialect default or the session (D46, D48, D50). Every resolved key is fully qualified.

## Slice

The engine's context in the environment says `search_path = ["analytics"]`; the rule for `models/finance/**` says `["finance", "shared"]`; one file's header says `search_path=staging`. An unqualified `orders` resolves through the most specific layer, and `SELECT * FROM orders` in a file whose layers state no schema gives `Unknown(NoSource)` with the fix "state the search path".

## Touches

- layers, most specific wins: the environment's engine context, then the folder rule, then the file header; statements inside the file (`SET search_path`, `USE`) are the last layer and come in M22-04
- every stored `ObjectKey` fully qualified; no level left to the session
- removed: `default_schema` on dialects and in resolution (`chronicle-catalog/src/key.rs`, `chronicle-binder/src/bind.rs`), `Qualifier::SessionDefault`, the `Unknown(SessionCatalog)`/`Unknown(SessionSchema)` results and the "was read as" note (R14)
- dialects declare the schemas an engine always searches as resolution rules (Postgres `pg_catalog`, the session's temporary schema); `public`, Snowflake `PUBLIC` and SQLite `main` are used only when a context lists them or a name is qualified with them (D50)
- each resolved name records which layer filled each level, for "explain" (D10 item 31); the text output shows it in a note when a name is unknown

## Done when

Tests first (conventions.md).

- the slice resolves through each layer in turn, and removing a layer moves resolution to the next one out
- with no layer stating a schema, `orders` is `Unknown(NoSource)` with "state the search path", never resolved to `public.orders`
- `public.orders` written in full resolves when a file creates `public.orders`
- a built-in function in `pg_catalog` would resolve with no context listing it (tested with a dialect-declared always-searched schema)
- `grep -rn default_schema rust/crates` finds nothing

## Out of scope

- `SET search_path` and `USE` inside a file (M22-04)

## Docs

- design.md identity (remove the note about `SessionDefault`), roadmap.md (Where we are), README.md (Today: the "read as `public`" note), `chronicle-catalog` and `chronicle-dialect` `//!` docs
