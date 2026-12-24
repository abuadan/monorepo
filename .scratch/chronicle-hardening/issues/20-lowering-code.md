# Hardening-20 Lowering reads kinds, not text

Type: task
Status: resolved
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

## Answer (part 1)

Built on 23 December 2026. Both name bugs were real.

- **A name that cannot be decoded.** Only a dialect's hook can bring one to lowering: `ParserApi::bump_name` takes a quoted name without reading its escapes, and everywhere else the parser reports a bad escape. `U&"\00zz"` then became an unquoted name with that spelling. `read_name` now has three answers (`NameText`), and a name that cannot be decoded is `UnexpectedShape`, kept as not checked.
- **An empty part of a quoted path.** In a dialect that reads `` `a.b` `` as a path, `` `a..b` `` was an unknown table in a query, and `CREATE TABLE` defined it without a word. The binder now reports `BindErrorKind::EmptyNamePart` at the name, and the catalog adds no such table. Lowering still keeps the empty part, as written: it can read the name, and calling the name not checked would turn an error into a note.
- `ObjectKey::relation` returns `RelationNameError`, which has both ways a name can lack a key.

**Left.** No built-in dialect reads a quote as a path, so only a user's own dialect meets the second bug. As with too many parts, the names of statements that are not bound yet are not checked (M22). An empty quoted name that is one part (`""`) is not reported: databases differ, and no dialect declares its rule.

## Answer (part 3)

Built on 24 December 2026. No snapshot changed.

- **Words are types.** `chronicle-ast/src/token.rs` has `KnownToken`: a `Keyword`, a `KnownWord` (the 29 words the AST has a place for that SQL:2023 does not reserve, such as `KEY` and `LIMIT`) or a `Symbol`. The cursor takes these, so a misspelt word does not compile. A word's spelling is written once, where `KnownWord` is declared.
- `ExpectedPart::Word(&str)` is now `ExpectedPart::Token(KnownToken)`, and `OneOf` holds `KnownToken`s. The messages are the same.
- **Operators and joins** are read as the parser's `Form` and matched by `Part`. Whether two operators share a level compares the declared form itself, no longer its text.
- **Sort direction.** This was a real gap: the views read `ASCENDING` and `DESCENDING`, and lowering kept the whole query as not checked. Both now read `SortDirection::written`. No built-in dialect spells the words out, so only a user's own dialect meets it.
- **Tidy-ups.** The name functions are methods of `Lowerer`, `loc_of` is gone, and functions that never used `self` are free functions or methods of `Cursor`. No `match` on a bool is left in lowering.
- A set operator that is a symbol, which only a hook could build, is now `UnexpectedShape` and no longer a dialect's operator.

## Answer (part 2)

Built on 24 December 2026.

- **`ExistsExpr`** is a node kind with a view and a contract: one query. All four dialects build it, each with a hook of its own over one shared function, and lowering reads the kind. The name comparison is gone.
- **The tree** is `ExistsExpr(EXISTS ( Query ))`, where it was `CallExpr(Path(NameRef(EXISTS)) ArgList(( Query )))`. One expected tree changed, in `chronicle-dialects/tests/sqlite.rs`.
- **`ansi` is stricter.** It read `EXISTS` as any call. It now takes a query and nothing else, as the standard says and the other three dialects already did: `EXISTS (1)`, `EXISTS ()` and `EXISTS (SELECT 1) OVER w` are errors. `"exists"(...)` is still a function.
- In Postgres, `QueryCall` is `ARRAY(query)` alone, still a `CallExpr`.
- A user's dialect that extends `ansi` inherits the hook. One that extends nothing registers `ansi::Exists`; without it, `EXISTS (SELECT 1)` is an ordinary call there.
