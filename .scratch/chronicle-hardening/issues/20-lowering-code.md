# Hardening-20 Lowering reads kinds, not text

Type: task
Status: in progress (part 1 of 3 done)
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

## Answer (part 1; parts 2 and 3 are open)

Built on 23 December 2026. Both name bugs were real.

- **A name that cannot be decoded.** Only a dialect's hook can bring one to lowering: `ParserApi::bump_name` takes a quoted name without reading its escapes, and everywhere else the parser reports a bad escape. `U&"\00zz"` then became an unquoted name with that spelling. `read_name` now has three answers (`NameText`), and a name that cannot be decoded is `UnexpectedShape`, kept as not checked.
- **An empty part of a quoted path.** In a dialect that reads `` `a.b` `` as a path, `` `a..b` `` was an unknown table in a query, and `CREATE TABLE` defined it without a word. The binder now reports `BindErrorKind::EmptyNamePart` at the name, and the catalog adds no such table. Lowering still keeps the empty part, as written: it can read the name, and calling the name not checked would turn an error into a note.
- `ObjectKey::relation` returns `RelationNameError`, which has both ways a name can lack a key.

**Left.** No built-in dialect reads a quote as a path, so only a user's own dialect meets the second bug. As with too many parts, the names of statements that are not bound yet are not checked (M22). An empty quoted name that is one part (`""`) is not reported: databases differ, and no dialect declares its rule.
