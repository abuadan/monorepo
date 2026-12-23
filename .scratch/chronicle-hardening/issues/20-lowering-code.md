# Hardening-20 Lowering reads kinds, not text

Type: task
Status: open
Blocked by: none (17 and 29 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/17-owned-ast-statements-and-effects.md`, `chronicle-archive/chronicle-m20-base/issues/29-literal-words.md`)

## Goal

Lowering compares keywords and node kinds, never spelling (D73, D90).

## Touches

- `lower_constraint` (`lower.rs`), `lower/cursor.rs`, `lower/expr.rs` and `lower/query.rs` compare uppercased strings. Compare `Keyword` or node kinds
- `EXISTS (query)` is parsed as a function call and recognised by its text (`lower/expr.rs`); a quoted `"exists"` is handled correctly (checked). Its own node kind, with a view and a contract
- `(dialect, file)` is passed to about 12 functions although `Lowerer` holds both. Methods
- free functions and `Lowerer` methods do the same job (`loc_of` and `loc`, `not_checked`). Keep one
- views accept `ASCENDING` and `DESCENDING`, lowering only `ASC` and `DESC`. Lower through the views
- `unquoted` returns `None` for "not quoted" and for "could not be decoded", and the second keeps the raw text as an unquoted name. A three-way enum
- `lower_name_part` splits a quoted path on `.` and allows empty parts. Report them
- unused `self` in `list_until` and `set_quantifier`, and `match` on a bool in `lower/expr.rs` and `lower/query.rs`

## Parts

1. The two name bugs (`unquoted`, `lower_name_part`), test first; these may go ahead of the blockers
2. `EXISTS`
3. Keywords instead of text, and the tidy-ups

## Done when

- lowering holds no SQL word as a string
- only snapshots with `EXISTS` change, each shown to the user first
