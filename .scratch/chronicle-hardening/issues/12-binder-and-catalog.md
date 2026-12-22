# Hardening-12 The binder and catalog say when they do not know

Type: task
Status: open
Blocked by: none

## Goal

No made-up spans, quotes, names or ids (D10; conventions.md, "Fallbacks").

## Touches

- `no_loc` (`chronicle-binder/src/suggest.rs`) makes spans in `FileId(0)`. Build suggestions as text, not as `Ident`s with false places
- `writing_quote` (same file) assumes double quotes when the dialect declares none. No quoted suggestion; D77 says to note the name instead
- `BindError::same_name` returns an empty list when it does not apply. Move it to the variant that has the data
- `index_u32` (`model.rs`) saturates at `u32::MAX`. A typed limit error
- `Model::lookup` scans a list beside a map. Use the map
- `dialect_message` (`not_checked.rs`) rebuilds a clause's name with `replace('_', " ").to_uppercase()`. The dialect gives the display name
- reproduced: Postgres accepts `a.b.c.d.e` as a table name. Report names with too many parts

## Done when

Tests first (conventions.md).

## Out of scope

- the empty `Name` in `ObjectKey::relation` (`chronicle-catalog/src/key.rs`), solved by 19's non-empty name
- the default schemas in `NameRules` (`chronicle-m21-project/03`)
