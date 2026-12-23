# Hardening-12 The binder and catalog say when they do not know

Type: task
Status: resolved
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

## Answer

Built on 23 December 2026.

- **Suggestions** are built from canonical names and their text (`Part` in `suggest.rs`), so no `Ident` or span is made up. `ObjectKey::of_names` keys a list of canonical names, and `ObjectKey::relation` folds and calls it.
- **No assumed quote.** In a dialect that declares no identifier quote, a table whose name needs one is noted, not suggested (D77).
- **`BindError::same_name`** returns `None` for an error that is not about an unknown table. It stays on `BindError`, as `suggestion` and `default_schema_note` do, so `BindErrorKind` stays plain.
- **Ids do not saturate.** Instead of a limit error, `RelationId` holds the `usize` it indexes with, so there is no limit to report. The model's brand is a `u64`, because a `u32` one could wrap round to a brand in use.
- **`Model::lookup`** reads a map from key to ids. Behaviour is unchanged, so no new test failed first.
- **Clause names.** `added_constructs` names a clause by the words it begins with, whether a rule or a hook parses it, so Snowflake's is `QUALIFY` and no longer `qualify`. The binder shows that name as it is; it used to turn `MATCH_RECOGNIZE` into `MATCH RECOGNIZE`. The binder's message about `QUALIFY` is unchanged.
- **Names with too many parts.** A table reference was reported already. `CREATE TABLE a.b.c.d.e` was not: the catalog skipped it and left it to the binder, which did not look. It is now `BindErrorKind::TooManyNameParts`, at the name.

**Left.** The names of statements that are not bound yet (`INSERT INTO a.b.c.d.e`, `CREATE VIEW`, and the others) are not checked; each is reported as not checked as a whole, until M22 binds it.
